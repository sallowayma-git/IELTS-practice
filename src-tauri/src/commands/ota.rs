//! Tiered OTA glue: the signed channel manifest, live content packs, and
//! the mirror-aware source list the app updater also uses.
//!
//! Pure logic (manifest, policy, sources, pack store) lives in `ielts-ota`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use async_trait::async_trait;
use ielts_db::ReadingPackImport;
use ielts_ota::fetch::{download_verified, fetch_manifest, Progress, Transport, VerifiedManifest};
use ielts_ota::manifest::{parse_version, ContentPack, OtaManifest};
use ielts_ota::pack::{ContentStore, PackOrigin, StagedPack};
pub use ielts_ota::pack::WRITING_CATALOG_FILE;
use ielts_ota::policy::{
    decide_app, decide_content, AppDecision, AppTier, ContentDecision, ContentState,
};
use ielts_ota::publication_store::{PublicationError, PublicationStore};
use ielts_ota::sources::{Candidate, SourceConfig};
use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::{ipc::Channel, AppHandle, Manager, State};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::app::state::{AppDb, AppPaths};

const OTA_CHANNEL: &str = "ielts-evo-ota-stable";
const BUNDLED_SOURCES: &str = include_str!("../../ota/sources.json");
const PROBE_TIMEOUT: Duration = Duration::from_secs(12);
const DOWNLOAD_BUDGET: Duration = Duration::from_secs(600);
const READ_IDLE_TIMEOUT: Duration = Duration::from_secs(8);
const ACTIVATION_ACK_TIMEOUT: Duration = Duration::from_secs(10);
const DESKTOP_RELEASES: &str = "https://github.com/sallowayma-git/IELTS-practice/releases";

/// Content slots the app knows how to load: (pack id, bundled resource dir).
const CONTENT_SLOTS: [(&str, &str); 2] =
    [("reading", "reading"), ("writing-topics", "writing-topics")];

// ---------------------------------------------------------------- state

#[derive(Default)]
pub struct OtaState {
    last_check: Mutex<Option<VerifiedManifest>>,
    /// The command owns the only long-lived strong reference. Dropping it
    /// releases this slot even if the command exits during a download.
    installing: Mutex<Weak<ContentTransfer>>,
}

impl OtaState {
    pub(super) fn remember(
        &self,
        store: &PublicationStore,
        pubkey: &str,
        check: VerifiedManifest,
    ) -> Result<(), String> {
        let mut slot = self.last_check.lock().map_err(|error| error.to_string())?;
        if let Some(previous) = slot.as_ref().filter(|_| check.manifest.publication.is_none()) {
            let order = check.manifest.compare_revision(&previous.manifest);
            if order.is_lt() {
                return Err("更新源暂时只返回了旧版签名策略，请稍后重试。".into());
            }
            if order.is_eq() && check.manifest != previous.manifest {
                return Err("更新源返回了相互冲突的签名策略，请稍后重试。".into());
            }
        }
        store.accept(&check, pubkey).map_err(|error| match error {
            PublicationError::Rollback => "更新源暂时只返回了旧版签名策略，请稍后重试。".into(),
            PublicationError::Conflict => "更新源返回了相互冲突的签名策略，请稍后重试。".into(),
            error => format!("无法验证或保存本机更新策略，请稍后重试。{error}"),
        })?;
        *slot = Some(check);
        Ok(())
    }

    fn cached(&self) -> Option<VerifiedManifest> {
        self.last_check.lock().ok().and_then(|slot| slot.clone())
    }

    fn begin_content(&self) -> Result<Arc<ContentTransfer>, String> {
        let mut current = self.installing.lock().map_err(|error| error.to_string())?;
        if current.upgrade().is_some() {
            return Err("题库更新正在进行中。".into());
        }
        let transfer = Arc::new(ContentTransfer {
            id: uuid::Uuid::new_v4().to_string(),
            phase: watch::channel(ContentPhase::Downloading).0,
        });
        *current = Arc::downgrade(&transfer);
        Ok(transfer)
    }

    fn control_content(&self, id: &str, action: ContentAction) -> Result<bool, String> {
        let current = self.installing.lock().map_err(|error| error.to_string())?;
        let Some(transfer) = current.upgrade().filter(|transfer| transfer.id == id) else {
            return Ok(false);
        };
        Ok(transfer.advance(match action {
            ContentAction::Cancel => ContentPhase::Cancelled,
            ContentAction::Install => ContentPhase::Installing,
        }))
    }

    /// Fastest sources first, as measured by the last manifest probe.
    pub fn source_order(&self) -> Vec<String> {
        self.cached()
            .map(|check| check.source_order)
            .unwrap_or_default()
    }
}

// ---------------------------------------------------------------- config

fn ota_root(paths: &AppPaths) -> PathBuf {
    paths.app_data.join("ota")
}

fn content_store(paths: &AppPaths) -> ContentStore {
    ContentStore::new(ota_root(paths).join("content"))
}

/// `<app_data>/ota/sources.json` lets self-hosters add a mirror without a
/// rebuild; a broken override falls back to the bundled list.
pub fn source_config(paths: &AppPaths) -> SourceConfig {
    let override_path = ota_root(paths).join("sources.json");
    if let Ok(raw) = std::fs::read(&override_path) {
        match SourceConfig::parse(&raw) {
            Ok(config) => return config,
            Err(error) => {
                tracing::warn!(%error, path = %override_path.display(), "ignoring invalid OTA source override")
            }
        }
    }
    SourceConfig::parse(BUNDLED_SOURCES.as_bytes()).expect("bundled OTA sources are valid")
}

/// The updater public key is the single trust root for every tier.
pub fn updater_pubkey(app: &AppHandle) -> Option<String> {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|config| config.get("pubkey"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
}

fn app_version(app: &AppHandle) -> Version {
    let raw = app.package_info().version.to_string();
    Version::parse(&raw).unwrap_or_else(|_| Version::new(0, 0, 0))
}

fn bundled_dir(app: &AppHandle, resource: &str) -> Result<PathBuf, String> {
    app.path()
        .resource_dir()
        .map(|dir| dir.join(resource))
        .map_err(|error| error.to_string())
}

// ---------------------------------------------------------------- transport

pub struct HttpTransport {
    client: reqwest::Client,
}

impl HttpTransport {
    pub fn new(timeout: Duration) -> Result<Self, String> {
        Self::with_timeouts(timeout, timeout)
    }

    fn with_timeouts(timeout: Duration, idle: Duration) -> Result<Self, String> {
        let builder = reqwest::Client::builder();
        #[cfg(test)]
        let builder = builder.no_proxy();
        let client = builder
            .user_agent(concat!("IELTS-EVO-OTA/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(idle)
            .timeout(timeout)
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self { client })
    }
}

#[async_trait]
impl Transport for HttpTransport {
    async fn get(
        &self,
        url: &str,
        max_bytes: u64,
        progress: Progress<'_>,
    ) -> Result<Vec<u8>, String> {
        let mut response = self
            .client
            .get(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| error.to_string())?;
        let length = response.content_length();
        if length.is_some_and(|length| length > max_bytes) {
            return Err(format!("response is larger than {max_bytes} bytes"));
        }
        let mut body = Vec::with_capacity(length.unwrap_or(0).min(max_bytes) as usize);
        while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
            if (body.len() + chunk.len()) as u64 > max_bytes {
                return Err(format!("response is larger than {max_bytes} bytes"));
            }
            body.extend_from_slice(&chunk);
            progress(body.len() as u64, length);
        }
        Ok(body)
    }
}

// ---------------------------------------------------------------- check

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaStatus {
    /// False when this build has no updater key (dev builds): fail closed.
    pub configured: bool,
    pub current_version: String,
    pub app: Option<AppDecision>,
    #[serde(skip)]
    pub installer_signatures: Vec<String>,
    #[serde(skip)]
    pub(super) installer_chunks: Vec<ielts_ota::InstallerChunks>,
    #[serde(skip)]
    pub(super) updater_sha256: Option<String>,
    pub prepared_version: Option<String>,
    pub notes: Option<String>,
    pub download_pages: Vec<DownloadPageView>,
    pub content: Vec<ContentDecision>,
    pub source: Option<String>,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadPageView {
    pub index: usize,
    pub label: String,
}

fn installed_versions(app: &AppHandle, paths: &AppPaths) -> Vec<(String, u64)> {
    let store = content_store(paths);
    let version = app_version(app);
    CONTENT_SLOTS
        .iter()
        .filter_map(|(id, resource)| {
            let bundled = bundled_dir(app, resource).ok()?;
            Some((
                id.to_string(),
                store.resolve(id, &bundled, &version).version,
            ))
        })
        .collect()
}

fn status_message(app: &AppDecision, content: &[ContentDecision]) -> String {
    let content_ready = content
        .iter()
        .filter(|item| item.state == ContentState::Available)
        .count();
    match (app.tier, content_ready) {
        (AppTier::Reinstall, _) => format!("新版本 {} 需要重新安装。", app.latest_version),
        (AppTier::Ota, _) => format!("发现新版本 {}。", app.latest_version),
        (AppTier::UpToDate, 0) => "应用和题库都是最新的。".into(),
        (AppTier::UpToDate, n) => format!("有 {n} 个题库更新，无需重启。"),
    }
}

#[tauri::command]
pub async fn ota_check(
    app: AppHandle,
    paths: State<'_, AppPaths>,
    state: State<'_, OtaState>,
    updater: State<'_, super::diagnostics::UpdaterRuntimeState>,
) -> Result<OtaStatus, String> {
    updater.check_and_reconcile(&app, &paths, &state).await
}

/// Refresh the signed policy for the operation that is about to consume it.
pub async fn check_channel(
    app: &AppHandle,
    paths: &AppPaths,
    state: &OtaState,
) -> Result<OtaStatus, String> {
    let current = app_version(app);
    let Some(pubkey) = updater_pubkey(app) else {
        return Ok(OtaStatus {
            configured: false,
            current_version: current.to_string(),
            app: None,
            installer_signatures: Vec::new(),
            installer_chunks: Vec::new(),
            updater_sha256: None,
            prepared_version: None,
            notes: None,
            download_pages: Vec::new(),
            content: Vec::new(),
            source: None,
            message: "此构建未配置签名更新通道。".into(),
        });
    };
    let config = source_config(paths);
    let transport: Arc<dyn Transport> = Arc::new(HttpTransport::new(PROBE_TIMEOUT)?);
    let verified = fetch_manifest(transport, &config, &pubkey, OTA_CHANNEL, PROBE_TIMEOUT)
        .await
        .map_err(|error| format!("所有更新源都不可用：{error}"))?;
    let manifest = &verified.manifest;
    let decision = channel_app_decision(&current, manifest);
    let installed = installed_versions(app, paths);
    let content: Vec<ContentDecision> = manifest
        .content
        .iter()
        .filter_map(|pack| {
            let (_, version) = installed.iter().find(|(id, _)| *id == pack.id)?;
            Some(decide_content(&current, pack, *version))
        })
        .collect();
    let source = verified.source_order.first().map(|id| config.label(id));
    let status = OtaStatus {
        configured: true,
        current_version: current.to_string(),
        message: status_message(&decision, &content),
        notes: manifest.app.notes.clone(),
        download_pages: download_pages(manifest)
            .into_iter()
            .enumerate()
            .map(|(index, (label, _))| DownloadPageView { index, label })
            .collect(),
        app: Some(decision.clone()),
        installer_signatures: manifest.app.installer_signatures.clone(),
        installer_chunks: manifest.app.installer_chunks.clone(),
        updater_sha256: manifest.updater_sha256().map(str::to_owned),
        prepared_version: None,
        content,
        source,
    };
    state.remember(&PublicationStore::new(&ota_root(paths)), &pubkey, verified)?;
    Ok(status)
}

fn channel_app_decision(current: &Version, manifest: &OtaManifest) -> AppDecision {
    let mut decision = decide_app(current, &manifest.app);
    if decision.tier == AppTier::Ota && manifest.updater_sha256().is_none() {
        decision.tier = AppTier::Reinstall;
    }
    decision
}

fn download_pages(manifest: &OtaManifest) -> Vec<(String, String)> {
    let version = parse_version(&manifest.app.version).expect("verified manifest version");
    let release_page = format!(
        "{DESKTOP_RELEASES}/tag/evo-v{}",
        version.to_string().replace('+', "%2B"),
    );
    if manifest.app.download_pages.is_empty() {
        return vec![("GitHub".into(), release_page)];
    }
    let latest_page = format!("{DESKTOP_RELEASES}/latest");
    let tag_pages = format!("{DESKTOP_RELEASES}/tag/");
    manifest
        .app
        .download_pages
        .iter()
        .map(|page| {
            let url = if page.url == latest_page || page.url.starts_with(&tag_pages) {
                &release_page
            } else {
                &page.url
            };
            (page.label.clone(), url.clone())
        })
        .collect()
}

/// Opens only pages derived from the verified manifest.
#[tauri::command]
pub fn ota_open_download_page(
    app: AppHandle,
    state: State<'_, OtaState>,
    index: usize,
    expected_version: String,
) -> Result<(), String> {
    let check = state.cached().ok_or("请先检查更新。")?;
    let version = parse_version(&check.manifest.app.version).map_err(|error| error.to_string())?;
    if version.to_string() != expected_version {
        return Err("更新版本已变化，请重新检查更新。".into());
    }
    let pages = download_pages(&check.manifest);
    let (_, url) = pages.get(index).ok_or("下载页不存在。")?;
    #[allow(deprecated)]
    tauri_plugin_shell::ShellExt::shell(&app)
        .open(url.as_str(), None)
        .map_err(|error| error.to_string())
}

// ---------------------------------------------------------------- content install

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContentAction {
    Cancel,
    Install,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ContentPhase {
    Downloading,
    Ready,
    Installing,
    Cancelled,
}

struct ContentTransfer {
    id: String,
    phase: watch::Sender<ContentPhase>,
}

impl ContentTransfer {
    fn advance(&self, next: ContentPhase) -> bool {
        use ContentPhase::*;
        self.phase.send_if_modified(|current| {
            if !matches!((*current, next),
                (Downloading, Ready | Cancelled) | (Ready, Installing | Cancelled))
            {
                return false;
            }
            *current = next;
            true
        })
    }

    fn cancelled(&self) -> bool {
        *self.phase.borrow() == ContentPhase::Cancelled
    }

    // A close or navigation racing with the last progress event must still
    // cancel. Wait for the UI to acquire its navigation guard before writing.
    async fn wait_for_activation(&self, timeout: Duration) -> Result<bool, String> {
        let mut phase = self.phase.subscribe();
        let decision = tokio::time::timeout(
            timeout,
            phase.wait_for(|stage| *stage != ContentPhase::Ready),
        )
        .await
        .map_err(|_| {
            self.advance(ContentPhase::Cancelled);
            "等待题库切换确认超时，已保留当前题库。"
        })?
        .map_err(|error| error.to_string())?;
        Ok(*decision == ContentPhase::Installing)
    }
}

#[tauri::command]
pub fn ota_content_control(
    state: State<'_, OtaState>,
    transfer_id: String,
    action: ContentAction,
) -> Result<bool, String> {
    state.control_content(&transfer_id, action)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaContentEvent {
    pub transfer_id: String,
    pub id: String,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaContentResult {
    pub id: String,
    pub version: u64,
    pub ok: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reading_blockers: Vec<ielts_db::ReadingPackBlocker>,
}

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
struct ContentInstallError {
    message: String,
    reading_blockers: Vec<ielts_db::ReadingPackBlocker>,
}

impl From<String> for ContentInstallError {
    fn from(message: String) -> Self {
        Self { message, reading_blockers: Vec::new() }
    }
}

struct ContentDownload<'a> {
    transfer: &'a ContentTransfer,
    transport: &'a dyn Transport,
    store: &'a ContentStore,
    deadline: Instant,
    events: &'a Channel<OtaContentEvent>,
}

impl ContentDownload<'_> {
    fn send(&self, pack: &ContentPack, stage: &str, done: u64, message: &str) {
        let sent = self.events.send(OtaContentEvent {
            transfer_id: self.transfer.id.clone(),
            id: pack.id.clone(),
            stage: stage.into(),
            downloaded_bytes: done,
            total_bytes: pack.size,
            message: message.into(),
        });
        if sent.is_err() {
            self.transfer.advance(ContentPhase::Cancelled);
        }
    }

    async fn prepare(&self, pack: &ContentPack, sources: &[Candidate]) -> Result<StagedPack, String> {
        use std::sync::atomic::{AtomicU64, Ordering};

        let mut phase = self.transfer.phase.subscribe();
        // The UI renders whole percentages. Avoid queuing thousands of IPC
        // messages in front of a cancellation or the final ready event.
        let last = AtomicU64::new(u64::MAX);
        let progress = |done: u64, _| {
            let percent = done * 100 / pack.size.max(1);
            if last.swap(percent, Ordering::Relaxed) != percent {
                self.send(pack, "downloading", done, "正在下载题库更新。");
            }
        };
        let (archive, _) = tokio::select! {
            biased;
            _ = phase.wait_for(|stage| *stage == ContentPhase::Cancelled) => {
                return Err("题库下载已取消。".into());
            }
            result = download_verified(
                self.transport, sources, &pack.sha256, pack.size, self.deadline, &progress,
            ) => result.map_err(|error| error.to_string())?,
        };
        self.send(pack, "verifying", pack.size, "正在解包并校验题库。");
        let store = self.store.clone();
        let (id, version) = (pack.id.clone(), pack.version);
        tokio::task::spawn_blocking(move || {
            store.stage(&id, version, &archive, || {
                phase.has_changed().is_err() || *phase.borrow() == ContentPhase::Cancelled
            })
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
    }
}

#[tauri::command]
pub async fn ota_install_content(
    app: AppHandle,
    paths: State<'_, AppPaths>,
    db: State<'_, AppDb>,
    state: State<'_, OtaState>,
    on_event: Channel<OtaContentEvent>,
) -> Result<Vec<OtaContentResult>, String> {
    let transfer = state.begin_content()?;
    let check = state.cached().ok_or("请先检查更新。")?;
    let current = app_version(&app);
    let installed = installed_versions(&app, &paths);
    let config = source_config(&paths);
    let transport = HttpTransport::with_timeouts(DOWNLOAD_BUDGET, READ_IDLE_TIMEOUT)?;
    let store = content_store(&paths);
    let download = ContentDownload {
        transfer: &transfer,
        transport: &transport,
        store: &store,
        deadline: Instant::now() + DOWNLOAD_BUDGET,
        events: &on_event,
    };
    // Stage the entire batch before switching either slot. Cancelling the
    // second download cannot leave the first pack installed.
    let mut prepared = Vec::new();
    for pack in &check.manifest.content {
        let Some((_, version)) = installed.iter().find(|(id, _)| *id == pack.id) else {
            continue;
        };
        if decide_content(&current, pack, *version).state != ContentState::Available {
            continue;
        }
        let candidates = config.channel_candidates(&pack.file, &check.source_order);
        prepared.push((pack, download.prepare(pack, &candidates).await));
        if transfer.cancelled() {
            return Ok(Vec::new());
        }
    }

    if let Some((pack, _)) = prepared.iter().find(|(_, staged)| staged.is_ok()) {
        if !transfer.advance(ContentPhase::Ready) {
            return Ok(Vec::new());
        }
        download.send(pack, "ready", pack.size, "校验通过，正在导入题库。");
        if !transfer.wait_for_activation(ACTIVATION_ACK_TIMEOUT).await? {
            return Ok(Vec::new());
        }
        if !state.cached().is_some_and(|latest| latest.manifest == check.manifest) {
            return Err("更新版本已变化，请重新检查更新。".into());
        }
    }

    let mut results = Vec::new();
    let mut activated = Vec::new();
    for (pack, staged) in prepared {
        let outcome = match staged {
            Ok(staged) => install_pack(&app, &store, &db, pack, staged),
            Err(error) => Err(error.into()),
        };
        let (ok, message, reading_blockers) = match outcome {
            Ok(message) => {
                activated.push(pack);
                (true, message, Vec::new())
            }
            Err(error) => (
                false,
                format!("更新失败，已保留当前题库：{error}"),
                error.reading_blockers,
            ),
        };
        results.push(OtaContentResult {
            id: pack.id.clone(),
            version: pack.version,
            ok,
            message,
            reading_blockers,
        });
    }
    // Unlock navigation before potentially slow file removal. The content
    // command still owns the slot, so a second batch cannot stage files here.
    if let Some(last) = activated.last() {
        download.send(last, "cleanup", last.size, "正在清理旧题库文件。");
        for pack in activated {
            if let Err(error) = prune_content(&store, &db, &pack.id) {
                tracing::warn!(id = %pack.id, %error, "deferred content cleanup to startup");
            }
        }
    }
    Ok(results)
}

/// Install and validate, persist the activation marker, then seed in one
/// database transaction. A marker-write failure cannot leave imported rows;
/// a seed failure restores the previous marker.
fn install_pack(
    app: &AppHandle,
    store: &ContentStore,
    db: &AppDb,
    pack: &ContentPack,
    staged: StagedPack,
) -> Result<String, ContentInstallError> {
    let id = &pack.id;
    let resource = slot_resource(id).ok_or_else(|| format!("未知题库 {id}"))?;
    let bundled = bundled_dir(app, resource)?;
    let previous = store.resolve(id, &bundled, &app_version(app)).dir;
    let dir = staged.publish().map_err(|error| error.to_string())?;
    activate_prepared_pack(store, db, id, pack.version, &pack.sha256, &dir, &previous)
}

fn activate_prepared_pack(
    store: &ContentStore,
    db: &AppDb,
    id: &str,
    version: u64,
    sha256: &str,
    dir: &Path,
    previous: &Path,
) -> Result<String, ContentInstallError> {
    // Validate the history superset before making the new marker durable.
    if id == "reading" {
        require_reading_superset(previous, dir)?;
    }
    let mut reading_blockers = Vec::new();
    let summary = store
        .activate_and_apply(id, version, sha256, dir, || {
            seed_slot(db, id, dir, ReadingPackImport::Live).map_err(|error| {
                let message = error.to_string();
                if let ielts_db::DbError::ReadingPackBlocked(blockers) = error {
                    reading_blockers = blockers;
                }
                ielts_ota::OtaError::Pack(message)
            })
        })
        .map_err(|error| ContentInstallError {
            message: error.to_string(),
            reading_blockers,
        })?;
    tracing::info!(id, version, "content pack activated");
    Ok(summary)
}

fn slot_resource(id: &str) -> Option<&'static str> {
    CONTENT_SLOTS
        .iter()
        .find(|(slot, _)| *slot == id)
        .map(|(_, resource)| *resource)
}

fn seed_slot(
    db: &AppDb,
    id: &str,
    dir: &Path,
    import: ReadingPackImport,
) -> ielts_db::DbResult<String> {
    match id {
        "reading" => {
            let report = db
                .with_conn(|conn| ielts_db::seed_builtin_reading_pack_for_ota(conn, dir, import))?;
            let retained = report.declared - report.imported;
            if retained > 0 {
                tracing::info!(retained, "retained reading payloads for open practice");
            }
            Ok(format!("阅读题库已更新，共 {} 篇。", report.imported))
        }
        "writing-topics" => {
            let report = db
                .with_conn(|conn| {
                    ielts_db::seed_builtin_writing_catalog(conn, &dir.join(WRITING_CATALOG_FILE))
                })?;
            Ok(format!(
                "写作题库已更新：新增 {}，更新 {}。",
                report.created, report.updated
            ))
        }
        other => Err(ielts_db::DbError::Message(format!("未知题库 {other}"))),
    }
}

fn reading_exam_ids(dir: &Path) -> Result<std::collections::BTreeSet<String>, String> {
    let raw = std::fs::read(dir.join("manifest.json")).map_err(|error| error.to_string())?;
    let manifest: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|error| error.to_string())?;
    Ok(manifest["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["examId"].as_str().map(str::to_owned))
        .collect())
}

fn require_reading_superset(previous: &Path, next: &Path) -> Result<(), String> {
    let before = reading_exam_ids(previous)?;
    let after = reading_exam_ids(next)?;
    let missing: Vec<&String> = before.difference(&after).take(5).collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!("新题库缺少已有题目 {missing:?}，拒绝安装。"))
}

/// Read references and prune under the same database lock so an import
/// cannot add a file reference between the query and directory removal.
fn prune_content(store: &ContentStore, db: &AppDb, id: &str) -> Result<(), String> {
    db.with_conn(|conn| {
        let refs = if id == "reading" {
            reading_content_refs(conn)?
        } else {
            Vec::new()
        };
        store.prune_unreferenced(id, &refs)
            .map_err(|error| ielts_db::DbError::Message(error.to_string()))?;
        Ok(())
    }).map_err(|error| error.to_string())
}

fn reading_content_refs(conn: &rusqlite::Connection) -> ielts_db::DbResult<Vec<PathBuf>> {
    let mut query = conn.prepare(
        "SELECT content_ref FROM practice_assets
         WHERE activity = 'reading' AND content_ref IS NOT NULL",
    )?;
    let rows = query.query_map([], |row| row.get::<_, String>(0).map(PathBuf::from))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ---------------------------------------------------------------- startup

/// Seed every content slot from the newest valid pack. A broken download is
/// deactivated and the bundled pack seeded instead; only a broken bundle is
/// fatal, exactly as before OTA existed.
pub fn seed_content_at_startup(
    app: &AppHandle,
    paths: &AppPaths,
    db: &AppDb,
) -> Result<(), String> {
    let store = content_store(paths);
    let version = app_version(app);
    for (id, resource) in CONTENT_SLOTS {
        let bundled = bundled_dir(app, resource)?;
        seed_content_slot(&store, db, id, &bundled, &version)?;
    }
    Ok(())
}

fn seed_content_slot(
    store: &ContentStore,
    db: &AppDb,
    id: &str,
    bundled: &Path,
    version: &Version,
) -> Result<(), String> {
    let resolved = store.resolve(id, bundled, version);
    let seeded = seed_slot(db, id, &resolved.dir, ReadingPackImport::Startup);
    match (seeded, resolved.origin) {
        (Ok(summary), origin) => {
            tracing::info!(
                id,
                version = resolved.version,
                ?origin,
                summary,
                "content pack indexed"
            );
        }
        (Err(error), PackOrigin::Downloaded) => {
            tracing::error!(id, %error, "downloaded content pack failed; using the bundled pack");
            let _ = store.deactivate(id);
            seed_slot(db, id, bundled, ReadingPackImport::Startup).map_err(|error| error.to_string())?;
        }
        (Err(error), PackOrigin::Bundled) => return Err(format!("bundled {id} pack: {error}")),
    }
    // Fallback only re-indexes bundled exams; downloaded-only exams can
    // still be referenced by the library and practice history.
    let _ = prune_content(store, db, id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_channel_still_offers_the_signed_version_for_manual_installation() {
        let manifest: OtaManifest = ielts_ota::manifest::parse_manifest(
            format!(
                r#"{{"schemaVersion":1,"channel":"{OTA_CHANNEL}","app":{{"version":"1.2.0","minSupportedVersion":"1.1.0"}}}}"#
            ).as_bytes(),
        )
        .unwrap();
        let decision = channel_app_decision(&Version::new(1, 0, 0), &manifest);
        assert_eq!(decision.tier, AppTier::Reinstall);
        assert_eq!(decision.latest_version, "1.2.0");
        assert!(decision.forced);
        assert_eq!(
            channel_app_decision(&Version::new(1, 2, 0), &manifest).tier,
            AppTier::UpToDate
        );
        assert!(download_pages(&manifest)[0].1.ends_with("/tag/evo-v1.2.0"));
    }

    #[test]
    fn reinstall_pages_resolve_legacy_latest_links_to_the_verified_version() {
        use ielts_ota::manifest::DownloadPage;
        let mut manifest: OtaManifest = serde_json::from_value(serde_json::json!({
            "schemaVersion": 1,
            "channel": OTA_CHANNEL,
            "app": { "version": "0.2.0+desktop" },
        }))
        .unwrap();
        let expected = ("GitHub".into(), format!("{DESKTOP_RELEASES}/tag/evo-v0.2.0%2Bdesktop"));
        assert_eq!(download_pages(&manifest), vec![expected.clone()]);
        manifest.app.download_pages = vec![
            DownloadPage { label: "GitHub".into(), url: format!("{DESKTOP_RELEASES}/latest") },
            DownloadPage { label: "GitHub".into(), url: format!("{DESKTOP_RELEASES}/tag/v0.2.0") },
            DownloadPage { label: "Mirror".into(), url: "https://example.test/v0.2.0".into() },
        ];
        assert_eq!(download_pages(&manifest), vec![
            expected.clone(),
            expected,
            ("Mirror".into(), "https://example.test/v0.2.0".into()),
        ]);
    }

    fn reading_fixture(dir: &Path, version: u64, ids: &[&str]) {
        reading_fixture_with_answer(dir, version, ids, "TRUE");
    }

    fn reading_fixture_with_answer(dir: &Path, version: u64, ids: &[&str], answer: &str) {
        use sha2::Digest;
        std::fs::create_dir_all(dir).unwrap();
        let entries: Vec<_> = ids.iter().map(|id| {
            let bytes = serde_json::to_vec(&serde_json::json!({
                "examId": id, "questionCount": 1, "questionOrder": ["q1"],
                "questionGroups": [{"kind": "tfng", "questionIds": ["q1"]}],
                "answerKey": {"q1": answer}
            })).unwrap();
            let file = format!("{id}.json");
            std::fs::write(dir.join(&file), &bytes).unwrap();
            serde_json::json!({
                "examId": id, "file": file, "title": id, "category": id,
                "sha256": hex::encode(sha2::Sha256::digest(&bytes))
            })
        }).collect();
        std::fs::write(dir.join("manifest.json"), serde_json::json!({
            "schemaVersion": 1, "packId": "test", "assetCount": entries.len(), "entries": entries
        }).to_string()).unwrap();
        std::fs::write(dir.join("ota-pack.json"), serde_json::json!({
            "id": "reading", "version": version
        }).to_string()).unwrap();
    }

    fn reading_rows(db: &AppDb) -> Vec<(String, String)> {
        db.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, content_ref FROM practice_assets WHERE activity = 'reading' ORDER BY id"
            )?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            let values = rows.collect::<Result<Vec<_>, _>>()?;
            Ok(values)
        }).unwrap()
    }

    #[test]
    fn native_install_preserves_only_resumable_bundled_questions_across_replacement() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let bundle = temp.path().join("reading");
        let retained = temp.path().join("retained");
        reading_fixture(&bundle, 1, &["a", "b"]);
        seed_slot(&db, "reading", &bundle, ReadingPackImport::Startup).unwrap();
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO attempts (id, activity, asset_id, mode, status, started_at,
                 schema_version, created_at, updated_at)
                 VALUES ('draft-a', 'reading', 'a', 'single', 'draft', 't', 2, 't', 't')",
                [],
            )?;
            conn.execute(
                "INSERT INTO attempt_answers (attempt_id, question_id, answer_json)
                 VALUES ('draft-a', 'q1', ?1)",
                [serde_json::json!("TRUE").to_string()],
            )?;
            ielts_db::preserve_bundled_reading_sessions(conn, &bundle, &retained)
        }).unwrap();
        let rows = reading_rows(&db);
        assert!(Path::new(&rows[0].1).starts_with(&retained));
        assert_eq!(Path::new(&rows[1].1), bundle.join("b.json"));
        reading_fixture_with_answer(&bundle, 2, &["a", "b"], "FALSE");
        seed_slot(&db, "reading", &bundle, ReadingPackImport::Startup).unwrap();
        let answer = |id| db.with_conn(|conn| {
            Ok(ielts_db::load_practice_asset_payload(conn, id)?.payload["answerKey"]["q1"].clone())
        }).unwrap();
        assert_eq!(answer("a"), "TRUE");
        assert_eq!(answer("b"), "FALSE");
        db.with_conn(|conn| {
            conn.execute("UPDATE attempts SET status = 'completed' WHERE id = 'draft-a'", [])?;
            Ok(())
        }).unwrap();
        seed_slot(&db, "reading", &bundle, ReadingPackImport::Startup).unwrap();
        assert_eq!(answer("a"), "FALSE");
    }

    #[test]
    fn unreadable_open_bundled_question_does_not_change_database_references() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let bundle = temp.path().join("reading");
        reading_fixture(&bundle, 1, &["a"]);
        seed_slot(&db, "reading", &bundle, ReadingPackImport::Startup).unwrap();
        let before = reading_rows(&db);
        std::fs::write(bundle.join("a.json"), "{}").unwrap();
        let result = db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO attempts (id, activity, asset_id, mode, status, started_at,
                 schema_version, created_at, updated_at)
                 VALUES ('draft-a', 'reading', 'a', 'single', 'draft', 't', 2, 't', 't')", [],
            )?;
            conn.execute(
                "INSERT INTO attempt_answers (attempt_id, question_id, answer_json)
                 VALUES ('draft-a', 'q1', ?1)",
                [serde_json::json!("TRUE").to_string()],
            )?;
            ielts_db::preserve_bundled_reading_sessions(conn, &bundle, &temp.path().join("retained"))
        });
        assert!(result.unwrap_err().to_string().contains("fingerprint mismatch"));
        assert_eq!(reading_rows(&db), before);
    }

    #[test]
    fn activation_write_failure_cannot_insert_new_reading_exams() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let store_root = temp.path().join("content");
        let store = ContentStore::new(&store_root);
        let old = temp.path().join("bundle");
        let next = store_root.join("reading/2");
        reading_fixture(&old, 1, &["a"]);
        reading_fixture(&next, 2, &["a", "b"]);
        seed_slot(&db, "reading", &old, ReadingPackImport::Startup).unwrap();
        let before = reading_rows(&db);
        std::fs::create_dir_all(store_root.join("reading/active.json.tmp")).unwrap();
        assert!(activate_prepared_pack(&store, &db, "reading", 2, "hash", &next, &old).is_err());
        assert_eq!(reading_rows(&db), before);
        assert_eq!(store.active_version("reading"), None);
    }

    #[test]
    fn failed_reading_import_restores_marker_and_all_database_rows() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let store_root = temp.path().join("content");
        let store = ContentStore::new(&store_root);
        let old = store_root.join("reading/1");
        let next = store_root.join("reading/2");
        reading_fixture(&old, 1, &["a"]);
        reading_fixture(&next, 2, &["a", "b"]);
        seed_slot(&db, "reading", &old, ReadingPackImport::Startup).unwrap();
        store.activate("reading", 1, "old").unwrap();
        let before = reading_rows(&db);
        std::fs::write(next.join("b.json"), "corrupted").unwrap();
        assert!(activate_prepared_pack(&store, &db, "reading", 2, "new", &next, &old).is_err());
        assert_eq!(reading_rows(&db), before);
        assert_eq!(store.active_version("reading"), Some(1));
    }

    #[test]
    fn startup_fallback_retains_downloaded_only_reading_payloads() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let store_root = temp.path().join("content");
        let store = ContentStore::new(&store_root);
        let bundled = temp.path().join("bundle");
        let downloaded = store_root.join("reading/2");
        reading_fixture(&bundled, 1, &["a"]);
        reading_fixture_with_answer(&downloaded, 2, &["a", "b"], "FALSE");
        seed_slot(&db, "reading", &downloaded, ReadingPackImport::Startup).unwrap();
        store.activate("reading", 2, "download").unwrap();
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO attempts (id, activity, asset_id, mode, status, started_at,
                 schema_version, created_at, updated_at)
                 VALUES ('history-b', 'reading', 'b', 'single', 'completed', 't', 2, 't', 't')",
                [],
            )?;
            Ok(())
        }).unwrap();
        // A different payload fails validation; b is still valid and referenced.
        std::fs::write(downloaded.join("a.json"), "corrupted").unwrap();
        seed_content_slot(&store, &db, "reading", &bundled, &Version::new(1, 0, 0)).unwrap();
        assert_eq!(store.active_version("reading"), None);
        let rows = reading_rows(&db);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].1, bundled.join("a.json").display().to_string());
        assert_eq!(rows[1].1, downloaded.join("b.json").display().to_string());
        assert!(Path::new(&rows[1].1).is_file());
        let history_ref: String = db.with_conn(|conn| Ok(conn.query_row(
            "SELECT pa.content_ref FROM attempts at JOIN practice_assets pa ON pa.id = at.asset_id
             WHERE at.id = 'history-b'", [], |row| row.get(0),
        )?)).unwrap();
        assert!(Path::new(&history_ref).is_file());
        db.with_conn(|conn| {
            let recovered = ielts_db::load_practice_asset_payload_for_view(conn, "a")?;
            let retained = ielts_db::load_practice_asset_payload_for_view(conn, "b")?;
            assert_eq!(recovered.payload["answerKey"]["q1"], "TRUE");
            assert_eq!(retained.payload["answerKey"]["q1"], "FALSE");
            Ok(())
        }).unwrap();
    }

    #[test]
    fn successful_content_activation_imports_new_exams_and_prunes_unreferenced_files() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let store_root = temp.path().join("content");
        let store = ContentStore::new(&store_root);
        let old = store_root.join("reading/1");
        let next = store_root.join("reading/2");
        reading_fixture(&old, 1, &["a"]);
        reading_fixture(&next, 2, &["a", "b"]);
        seed_slot(&db, "reading", &old, ReadingPackImport::Startup).unwrap();
        store.activate("reading", 1, "old").unwrap();
        activate_prepared_pack(&store, &db, "reading", 2, "new", &next, &old).unwrap();
        assert_eq!(store.active_version("reading"), Some(2));
        assert_eq!(reading_rows(&db).len(), 2);
        assert!(old.exists());
        prune_content(&store, &db, "reading").unwrap();
        assert!(!old.exists());
        assert!(next.join("b.json").is_file());
    }

    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../developer/tests/rust/ota_reading_practice.rs"
    ));

    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../developer/tests/rust/ota_content_download.rs"
    ));

    #[test]
    fn activation_write_failure_cannot_insert_new_writing_topics() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let store_root = temp.path().join("content");
        let store = ContentStore::new(&store_root);
        let old = temp.path().join("bundle");
        let next = store_root.join("writing-topics/2");
        let write = |dir: &Path, ids: &[&str]| {
            std::fs::create_dir_all(dir).unwrap();
            let topics: Vec<_> = ids.iter().map(|id| serde_json::json!({
                "source_id": id, "type": "task2", "prompt": format!("Discuss education: {id}."),
                "category": "education", "difficulty": 2
            })).collect();
            std::fs::write(dir.join(WRITING_CATALOG_FILE), serde_json::json!({
                "topics": topics
            }).to_string()).unwrap();
        };
        write(&old, &["topic-a"]);
        write(&next, &["topic-a", "topic-b"]);
        seed_slot(&db, "writing-topics", &old, ReadingPackImport::Startup).unwrap();
        std::fs::create_dir_all(store_root.join("writing-topics/active.json.tmp")).unwrap();
        assert!(activate_prepared_pack(&store, &db, "writing-topics", 2, "hash", &next, &old).is_err());
        let count: i64 = db.with_conn(|conn| Ok(conn.query_row(
            "SELECT COUNT(*) FROM writing_topics", [], |row| row.get(0)
        )?)).unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn bundled_sources_parse_and_lead_with_github() {
        let config = SourceConfig::parse(BUNDLED_SOURCES.as_bytes()).unwrap();
        assert_eq!(config.sources[0].id, "github");
        assert_eq!(config.manifest_file, "ota.json");
    }

    #[test]
    fn reading_superset_rule() {
        let temp = tempfile::tempdir().unwrap();
        let write = |name: &str, ids: &[&str]| {
            let dir = temp.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let entries: Vec<_> = ids
                .iter()
                .map(|id| serde_json::json!({"examId": id}))
                .collect();
            std::fs::write(
                dir.join("manifest.json"),
                serde_json::json!({"entries": entries}).to_string(),
            )
            .unwrap();
            dir
        };
        let old = write("old", &["a", "b"]);
        assert!(require_reading_superset(&old, &write("grow", &["a", "b", "c"])).is_ok());
        assert!(require_reading_superset(&old, &write("shrink", &["a", "c"])).is_err());
    }

    #[test]
    fn bundled_packs_carry_markers() {
        assert_eq!(WRITING_CATALOG_FILE, "bc-task2-2024-12_2025-01.catalog.json");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for (id, dir) in [
            ("reading", "assets/resource-pack/reading"),
            ("writing-topics", "assets/generated/writing-topics"),
        ] {
            let marker =
                ielts_ota::pack::read_marker(&root.join(dir)).expect("bundled pack marker");
            assert_eq!(marker.id, id);
            assert!(marker.version > 0);
        }
        assert!(root
            .join("assets/generated/writing-topics")
            .join(WRITING_CATALOG_FILE)
            .is_file());
    }
}
