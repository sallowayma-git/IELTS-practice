//! Jiufen papers in the shared suite, alone or mixed with local ones. The source
//! supplies the paper and the grade; drafts, timing, flags, bookkeeping, history
//! and review belong to the suite.

use ielts_db::modes::remote_suite::{self, RemoteSuitePart, RemoteSuiteProvider};
use ielts_db::{ReadingSuiteSession, SuiteAssetSeed};
use ielts_domain::domain::SuiteStatus;

use super::*;

/// How many units one part may try before random composition gives up.
const PULL_ATTEMPTS: usize = 3;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareCommand {
    activity: String,
    selection_mode: String,
    /// Custom only, one per part.
    #[serde(default)]
    selections: Vec<Selection>,
    legacy_suite_id: Option<String>,
}

/// One chosen paper. A Jiufen `assetId` is the site's unit id, a local one the asset id.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Selection {
    provider: String,
    asset_id: String,
    part: String,
}

struct Prepared {
    sequence: Vec<SuiteAssetSeed>,
    repeated_categories: Vec<String>,
}

pub(crate) async fn prepare(
    account: &Account,
    db: &AppDb,
    cmd: PrepareCommand,
    mut preview: ielts_db::PrepareSuiteCommand,
) -> Result<ielts_db::PreparedSuite, String> {
    let activity = activity(&cmd.activity)?;
    if !preview.sequence.is_empty() {
        return Err("不能同时指定两组题目".into());
    }
    if cmd.legacy_suite_id.is_some() && (activity != Activity::Reading || cmd.selection_mode != "custom") {
        return Err("旧套题只能按原阅读题目重做".into());
    }
    let count: u8 = if activity == Activity::Listening { 4 } else { 3 };
    let prepared = match cmd.selection_mode.as_str() {
        "custom" if cmd.selections.len() == usize::from(count) => {
            compose_custom(account, db, &cmd, count).await?
        }
        "custom" => return Err(format!("自选组卷需要正好 {count} 篇")),
        "random" if cmd.selections.is_empty() => compose_random(account, db, &cmd, count).await?,
        "random" => return Err("随机组卷不接受指定题目".into()),
        _ => return Err("不支持的组卷方式".into()),
    };
    preview.sequence = prepared.sequence;
    let mut checked = db.with_conn(|conn| ielts_db::prepare_suite(conn, &preview))
        .map_err(|e| e.to_string())?;
    checked.repeated_categories = prepared.repeated_categories;
    Ok(checked)
}

/// What composing with Jiufen papers needs; an all-local suite never asks for it.
struct Source {
    owner: String,
    catalog: super::super::catalog::Catalog,
}

impl Source {
    async fn open(account: &Account, db: &AppDb) -> Result<Self, String> {
        let owner = library_owner_scope(account, db)?;
        ensure_suite_session(db, &mut *account.0.lock().await, &owner)?;
        // The cached catalog: no request, and it re-arms the units this session may open.
        let catalog = super::super::catalog::library(account, db, false).await?;
        Ok(Self { owner, catalog })
    }
}

fn seed_of(asset: PracticeAssetV2, part: u8) -> SuiteAssetSeed {
    SuiteAssetSeed {
        asset_id: asset.id,
        title: Some(asset.title),
        category: Some(format!("P{part}")),
    }
}

fn local_asset(
    db: &AppDb,
    asset_id: &str,
    activity: Activity,
) -> Result<PracticeAssetV2, String> {
    let asset = db
        .with_conn(|conn| ielts_db::get_practice_asset(conn, asset_id))
        .map_err(|e| e.to_string())?;
    let sourced = asset
        .metadata
        .as_ref()
        .is_some_and(|meta| meta.get("remoteProvider").is_some());
    if sourced || asset.activity != activity {
        return Err(format!("{asset_id} 不是可用于本次组卷的本地题目"));
    }
    Ok(asset)
}

async fn compose_custom(
    account: &Account,
    db: &AppDb,
    cmd: &PrepareCommand,
    count: u8,
) -> Result<Prepared, String> {
    let activity = activity(&cmd.activity)?;
    let original = if let Some(id) = cmd.legacy_suite_id.as_deref() {
        let owner = library_owner_scope(account, db)?;
        let suite = db.with_conn(|conn| remote_suite::get(conn, &owner, id))
            .map_err(|e| e.to_string())?;
        if suite.summary.completed_at.is_none() || suite.parts.len() != usize::from(count) {
            return Err("完成整套后才能重做".into());
        }
        Some(suite)
    } else {
        None
    };
    let mut source: Option<Source> = None;
    let mut sequence = vec![];
    for part in 1..=count {
        let category = format!("P{part}");
        let selection = cmd
            .selections
            .iter()
            .find(|selection| selection.part == category)
            .ok_or_else(|| format!("请选择 {category} 题目"))?;
        let asset = match selection.provider.as_str() {
            "local" => local_asset(db, &selection.asset_id, activity)?,
            "jiufen" => {
                if source.is_none() {
                    source = Some(Source::open(account, db).await?);
                }
                let source = source.as_ref().ok_or("请先登录九分学长")?;
                let unit = selection.asset_id.as_str();
                if !source.catalog.single_part_units(&cmd.activity, &category).contains(&unit) {
                    return Err(format!("第 {part} 篇不是可用的单篇 {category} 题目"));
                }
                let mut session = account.0.lock().await;
                ensure_suite_session(db, &mut session, &source.owner)?;
                fetch_open_unit(db, &mut session, unit, &cmd.activity, Some(part)).await?.asset
            }
            _ => return Err("不支持该组卷题源".into()),
        };
        if let Some(old) = &original {
            let slot = &old.parts[usize::from(part - 1)];
            verify_original(slot, selection, part, &asset, source.as_ref())?;
        }
        sequence.push(seed_of(asset, part));
    }
    Ok(Prepared { sequence, repeated_categories: vec![] })
}

fn verify_original(
    slot: &RemoteSuitePart,
    selection: &Selection,
    part: u8,
    asset: &PracticeAssetV2,
    source: Option<&Source>,
) -> Result<(), String> {
    let snapshot = slot.snapshot.as_ref().ok_or("缺少旧套题原题，无法同版重做")?;
    let same = match slot.selection.provider {
        RemoteSuiteProvider::Local => selection.provider == "local"
            && snapshot.asset_id == asset.id
            && snapshot.fingerprint == asset.fingerprint
            && ielts_db::fingerprint_payload(&snapshot.payload) == asset.fingerprint,
        RemoteSuiteProvider::Jiufen => selection.provider == "jiufen"
            && asset.metadata.as_ref().is_some_and(|meta| {
                meta["jiufenOwner"] == source.map(|s| s.owner.as_str()).unwrap_or_default()
                    && meta["stableSourceFingerprint"] == remote::suite_source_fingerprint(snapshot.payload.clone())
            }),
    };
    if !same || slot.result.is_none() || slot.selection.part != part || slot.selection.unit_id != selection.asset_id {
        return Err(format!("P{part} 原题版本已变化，无法同版重做，请重新组卷"));
    }
    Ok(())
}

/// Random composition draws from Jiufen only: unpractised units first, and a few
/// candidates per part in case one cannot be pulled.
async fn compose_random(
    account: &Account,
    db: &AppDb,
    cmd: &PrepareCommand,
    count: u8,
) -> Result<Prepared, String> {
    let activity = activity(&cmd.activity)?;
    let source = Source::open(account, db).await?;
    let done = db
        .with_conn(|conn| ielts_db::practice_library::done_assets(conn, activity, Some(&source.owner)))
        .map_err(|e| e.to_string())?;
    let seed = uuid::Uuid::new_v4();
    let mut prepared = Prepared { sequence: vec![], repeated_categories: vec![] };
    for part in 1..=count {
        let category = format!("P{part}");
        let is_done = |unit: &str| done.contains(&format!("jiufen:{}:{unit}", cmd.activity));
        let mut units = source.catalog.single_part_units(&cmd.activity, &category);
        units.sort_by_cached_key(|unit| (is_done(unit), digest(format!("{seed}{unit}").as_bytes())));
        let mut failure = format!("当前题库缺少可用的单篇 {category} 题目");
        let mut chosen = None;
        for unit in units.into_iter().take(PULL_ATTEMPTS) {
            let mut session = account.0.lock().await;
            ensure_suite_session(db, &mut session, &source.owner)?;
            match fetch_open_unit(db, &mut session, unit, &cmd.activity, Some(part)).await {
                Ok(loaded) => {
                    chosen = Some((unit, loaded.asset));
                    break;
                }
                // An expired login fails every candidate alike.
                Err(error) if session.is_none() => return Err(error),
                Err(error) => failure = error,
            }
        }
        let (unit, asset) = chosen.ok_or(failure)?;
        if is_done(unit) {
            prepared.repeated_categories.push(category);
        }
        prepared.sequence.push(seed_of(asset, part));
    }
    Ok(prepared)
}

pub(crate) fn is_jiufen(asset: &PracticeAssetV2) -> bool {
    asset.metadata.as_ref().is_some_and(|meta| meta["remoteProvider"] == "jiufen")
}

pub(crate) struct CheckedPart {
    loaded: PracticeAssetV2Payload,
    cmd: Submit,
    replay: bool,
}

pub(crate) struct SuiteGrade(Box<Graded>);

impl SuiteGrade {
    pub(crate) fn book(mut self, conn: &rusqlite::Connection, suite_id: &str) -> ielts_db::DbResult<()> {
        self.0.book(conn, Some(suite_id)).map(drop)
    }
}

pub(crate) fn recovered_draft_id(db: &AppDb, attempt_id: &str, asset_id: &str) -> Option<String> {
    let key = scoped_key("receipt-v2", attempt_id).ok()?;
    let receipt = load_setting(db, &key).ok()??;
    if receipt["assetId"] != asset_id {
        return None;
    }
    receipt["recoveredDraftId"].as_str().map(str::to_owned)
}

fn submission_command(db: &AppDb, suite: &ReadingSuiteSession, index: usize) -> Result<Submit, String> {
    let key = format!("source-suite:{}:{index}", suite.session_id);
    let part = db
        .with_conn(|conn| ielts_db::suite_submission_from_draft(conn, suite, index, &key))
        .map_err(|e| e.to_string())?;
    let Value::Object(answers) = part.answers else {
        return Err("套题答案格式无效".into());
    };
    Ok(Submit {
        asset_id: part.asset_id,
        attempt_id: ielts_db::suite_attempt_id(suite.subject(), &suite.session_id, index),
        channel: suite.activity.clone(),
        answers,
        marked_questions: part.marked_questions,
        duration_ms: part.duration_ms,
        question_timeline: part.question_timeline,
        recover_only: false,
    })
}

fn owner_of(asset: &PracticeAssetV2) -> Result<&str, String> {
    asset.metadata.as_ref().and_then(|meta| meta["jiufenOwner"].as_str())
        .ok_or_else(|| "缺少套题账号信息".into())
}

pub(crate) async fn prepare_part(
    account: &Account,
    db: &AppDb,
    suite: &ReadingSuiteSession,
    index: usize,
    asset: PracticeAssetV2,
) -> Result<CheckedPart, String> {
    let cmd = submission_command(db, suite, index)?;
    let mut session = account.0.lock().await;
    ensure_suite_session(db, &mut session, owner_of(&asset)?)?;
    let replay = load_pending(db, &scoped_key("submit-v1", &cmd.attempt_id)?)?.is_some_and(|p| p.replay());
    if !replay && suite.workflow.as_ref().and_then(|w| w.passages.get(index))
        .is_none_or(|part| part.fingerprint != asset.fingerprint) {
        return Err(SUITE_CHANGED_SOURCE.into());
    }
    let loaded = remote::submission_payload(db, &mut session, asset, replay).await?;
    if !replay {
        // A bad answer in a later part must not seal an otherwise editable mock.
        for question in source_questions(&loaded)? {
            official_answer(&question, &cmd)?;
        }
    }
    Ok(CheckedPart { loaded, cmd, replay })
}

pub(crate) async fn grade_part(
    account: &Account,
    db: &AppDb,
    suite: &ReadingSuiteSession,
    part: CheckedPart,
) -> Result<Option<SuiteGrade>, String> {
    let CheckedPart { loaded, cmd, replay } = part;
    let mut session = account.0.lock().await;
    ensure_suite_session(db, &mut session, owner_of(&loaded.asset)?)?;
    // A definite rejection during preflight invalidates the replay exemption.
    if replay && !load_pending(db, &scoped_key("submit-v1", &cmd.attempt_id)?)?.is_some_and(|p| p.replay()) {
        return Err("交卷状态已变更，请刷新后重试".into());
    }
    finish_part(db, &mut session, suite, cmd, loaded).await
}

/// Cancellation may only recover the frozen submission. Re-read it under the
/// account lock in case a concurrent POST has just been rejected before write.
pub(crate) async fn recover_part(
    account: &Account,
    db: &AppDb,
    suite: &ReadingSuiteSession,
    index: usize,
) -> Result<Option<SuiteGrade>, String> {
    let mut session = account.0.lock().await;
    let cmd = submission_command(db, suite, index)?;
    if !load_pending(db, &scoped_key("submit-v1", &cmd.attempt_id)?)?.is_some_and(|p| p.replay()) {
        return Ok(None);
    }
    let asset = db.with_conn(|conn| ielts_db::get_practice_asset(conn, &cmd.asset_id))
        .map_err(|e| e.to_string())?;
    ensure_suite_session(db, &mut session, owner_of(&asset)?)?;
    let loaded = remote::submission_payload(db, &mut session, asset, true).await?;
    finish_part(db, &mut session, suite, cmd, loaded).await
}

async fn finish_part(
    db: &AppDb,
    session: &mut Option<super::super::service::Session>,
    suite: &ReadingSuiteSession,
    cmd: Submit,
    loaded: PracticeAssetV2Payload,
) -> Result<Option<SuiteGrade>, String> {
    Ok(match grade(db, session, cmd, Some((suite, loaded))).await? {
        Grade::Booked(_) => None,
        Grade::New(graded) => Some(SuiteGrade(graded)),
    })
}

/// A cached paper can still be reviewed after an edit on the site, but a new
/// attempt must be accepted against the exact version the learner reviewed.
pub(crate) async fn verify_restart(
    account: &Account,
    db: &AppDb,
    suite_id: &str,
) -> Result<(), String> {
    let suite = db.with_conn(|conn| ielts_db::get_suite_session(conn, suite_id))
        .map_err(|e| e.to_string())?;
    if suite.status != SuiteStatus::Completed {
        return Err("完成整套后才能重做".into());
    }
    for entry in &suite.sequence {
        load_current_paper(account, db, &entry.asset_id).await?;
    }
    Ok(())
}

/// Resolve a missing review paper or verify a redo against the same source.
pub(crate) async fn load_current_paper(account: &Account, db: &AppDb, id: &str) -> Result<bool, String> {
    let asset = db.with_conn(|conn| ielts_db::get_practice_asset(conn, id))
        .map_err(|e| e.to_string())?;
    if !is_jiufen(&asset) {
        return Ok(false);
    }
    let mut session = account.0.lock().await;
    ensure_suite_session(db, &mut session, owner_of(&asset)?)?;
    remote::submission_payload(db, &mut session, asset, false).await?;
    Ok(true)
}
