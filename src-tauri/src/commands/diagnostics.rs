use std::io::{Read, Seek, Write};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{ipc::Channel, Manager, State};
use tauri_plugin_updater::UpdaterExt;

use crate::app::state::{AppDb, AppPaths};
use crate::commands::ota::{check_channel, source_config, OtaState, OtaStatus};
use ielts_ota::manifest::MAX_MANIFEST_BYTES;
use ielts_ota::policy::{AppDecision, AppTier};

/// Manifest checks must not hang on a stalled source; installer downloads
/// get longer. A dead mirror fails fast at connect either way.
const CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
const INSTALLER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(900);
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub tauri_version: String,
    pub product_name: String,
    pub host: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupDiagnostics {
    pub boot_id: String,
    pub started_at: String,
    pub app_data: String,
    pub logs_dir: String,
    pub notes: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterStatus {
    pub configured: bool,
    pub update_available: bool,
    pub installed: bool,
    pub requires_restart: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub body: Option<String>,
    pub stage: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterProgressEvent {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub content_length: Option<u64>,
    pub message: String,
}

#[derive(Default)]
pub struct UpdaterRuntimeState {
    pending: tokio::sync::Mutex<Option<PreparedUpdate>>,
}

impl UpdaterRuntimeState {
    pub(super) async fn check_and_reconcile(
        &self, app: &tauri::AppHandle, paths: &AppPaths, ota: &OtaState,
    ) -> Result<OtaStatus, String> {
        // A policy refresh and the operation it gates share this lock. In
        // particular, a check cannot finish while a package is being staged.
        let mut pending = self.pending.lock().await;
        refresh_policy(app, paths, ota, &mut pending).await
    }
}

struct PreparedUpdate {
    update: tauri_plugin_updater::Update,
    updater_sha256: String,
    // An anonymous OS temporary file releases the installer buffer while the
    // user works and is removed even when the process exits on Windows.
    file: std::fs::File,
}

impl PreparedUpdate {
    fn target(&self) -> (&str, &str, &str) {
        (&self.update.version, &self.update.signature, &self.updater_sha256)
    }

    fn install(&mut self) -> Result<(), String> {
        self.file.rewind().map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        self.file.read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        self.update.install(bytes).map_err(|error| {
            format!("无法启动更新安装，已保留安装包。请稍后重试安装。{error}")
        })
    }
}

fn updater_config_is_ready(value: Option<&serde_json::Value>) -> bool {
    let Some(config) = value.and_then(serde_json::Value::as_object) else {
        return false;
    };
    let endpoints_ready = config
        .get("endpoints")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|items| {
            !items.is_empty()
                && items.iter().all(|item| {
                    item.as_str()
                        .is_some_and(|endpoint| endpoint.starts_with("https://"))
                })
        });
    let pubkey_ready = config
        .get("pubkey")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|key| !key.trim().is_empty());
    endpoints_ready && pubkey_ready
}

fn updater_is_configured(app: &tauri::AppHandle) -> bool {
    updater_config_is_ready(app.config().plugins.0.get("updater"))
}

fn updater_status(
    app: &tauri::AppHandle,
    configured: bool,
    update_available: bool,
    installed: bool,
    latest_version: Option<String>,
    body: Option<String>,
    stage: &str,
    message: impl Into<String>,
) -> UpdaterStatus {
    UpdaterStatus {
        configured,
        update_available,
        installed,
        requires_restart: installed,
        current_version: app.package_info().version.to_string(),
        latest_version,
        body,
        stage: stage.into(),
        message: message.into(),
    }
}

fn send_update_event(
    channel: &Channel<UpdaterProgressEvent>,
    stage: &str,
    downloaded_bytes: u64,
    content_length: Option<u64>,
    message: &str,
) {
    let _ = channel.send(UpdaterProgressEvent {
        stage: stage.into(),
        downloaded_bytes,
        content_length,
        message: message.into(),
    });
}

/// Updater manifest endpoints: the OTA channel on every source (fastest
/// probe first), then the endpoints baked into the release config.
fn updater_endpoints(app: &tauri::AppHandle, paths: &AppPaths, ota: &OtaState) -> Vec<tauri::Url> {
    let config = source_config(paths);
    let configured = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|updater| updater.get("endpoints"))
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut endpoints: Vec<tauri::Url> = Vec::new();
    let channel = config
        .channel_candidates(&config.updater_file, &ota.source_order())
        .into_iter()
        .map(|candidate| candidate.url);
    let baked = configured.iter().filter_map(|value| value.as_str().map(str::to_owned));
    for url in channel.chain(baked) {
        if let Ok(url) = tauri::Url::parse(&url) {
            if !endpoints.contains(&url) {
                endpoints.push(url);
            }
        }
    }
    endpoints
}

async fn check_installer_endpoint(
    builder: tauri_plugin_updater::UpdaterBuilder,
    endpoint: tauri::Url,
    updater_sha256: &str,
) -> Result<Option<tauri_plugin_updater::Update>, String> {
    builder
        .endpoints(vec![endpoint])
        .map_err(|error| error.to_string())?
        .timeout(CHECK_TIMEOUT)
        .configure_client(|client| client.connect_timeout(CONNECT_TIMEOUT))
        .build()
        .map_err(|error| error.to_string())?
        .check_with_response_verifier(MAX_MANIFEST_BYTES as usize, |bytes| {
            if hex::encode(Sha256::digest(bytes)) != updater_sha256 {
                return Err(tauri_plugin_updater::Error::Network(
                    "Updater manifest SHA-256 differs from signed OTA policy".into(),
                ));
            }
            Ok(())
        })
        .await
        .map_err(|error| error.to_string())
}

async fn matching_installer(
    app: &tauri::AppHandle,
    paths: &AppPaths,
    ota: &OtaState,
    policy: &AppDecision,
    status: &OtaStatus,
) -> Result<(tauri_plugin_updater::Update, String), String> {
    let updater_sha256 = status
        .updater_sha256
        .as_deref()
        .ok_or("签名更新策略未授权当前版本进行应用内更新。")?;
    let update = select_installer(
        updater_endpoints(app, paths, ota),
        |url| check_installer_endpoint(app.updater_builder(), url, updater_sha256),
        |update| (&update.version, &update.signature),
        policy,
        &status.installer_signatures,
    )
    .await?;
    Ok((update, updater_sha256.to_owned()))
}

async fn select_installer<T, F>(
    endpoints: Vec<tauri::Url>,
    mut check: impl FnMut(tauri::Url) -> F,
    target: impl Fn(&T) -> (&str, &str),
    policy: &AppDecision,
    signatures: &[String],
) -> Result<T, String>
where
    F: std::future::Future<Output = Result<Option<T>, String>>,
{
    if policy.tier != AppTier::Ota || signatures.is_empty() {
        return Err("签名更新策略未授权当前版本进行应用内更新。".into());
    }
    // Tauri stops at the first successful manifest, including a stale 204
    // or an older version. Check each endpoint against the signed policy.
    for endpoint in endpoints {
        let host = endpoint.host_str().unwrap_or_default().to_owned();
        match check(endpoint).await {
            Ok(Some(update)) => {
                let (version, signature) = target(&update);
                if require_install_target(policy, signatures, version, signature).is_ok() {
                    return Ok(update);
                }
                tracing::warn!(%host, %version, "installer manifest mismatches signed OTA policy");
            }
            Ok(None) => tracing::warn!(%host, "installer endpoint has no update matching OTA policy"),
            Err(error) => tracing::warn!(%host, %error, "installer endpoint unavailable"),
        }
    }
    Err(format!("各更新源暂时未提供与签名策略匹配的 {} 安装包，请稍后重试。", policy.latest_version))
}

/// Installer URLs to try: the fastest source first, GitHub and proxies after.
fn installer_candidates(paths: &AppPaths, ota: &OtaState, canonical: &tauri::Url) -> Vec<tauri::Url> {
    let canonical_text = canonical.to_string();
    let Some(file) = ielts_ota::sources::url_file_name(&canonical_text) else {
        return vec![canonical.clone()];
    };
    let mut urls: Vec<tauri::Url> = source_config(paths)
        .candidates(file, &canonical_text, &ota.source_order())
        .into_iter()
        .filter_map(|candidate| tauri::Url::parse(&candidate.url).ok())
        .collect();
    if !urls.contains(canonical) {
        urls.push(canonical.clone());
    }
    urls
}

#[tauri::command]
pub async fn check_for_updates(
    app: tauri::AppHandle,
    paths: State<'_, AppPaths>,
    ota: State<'_, OtaState>,
    runtime: State<'_, UpdaterRuntimeState>,
) -> Result<UpdaterStatus, String> {
    let configured = updater_is_configured(&app);
    if !configured {
        return Ok(updater_status(
            &app,
            false,
            false,
            false,
            None,
            None,
            "unconfigured",
            "此构建未配置签名更新通道。",
        ));
    }

    let mut pending = runtime.pending.lock().await;
    let status = refresh_policy(&app, &paths, &ota, &mut pending).await?;
    let policy = status.app.as_ref().ok_or("无法验证更新策略，请重新检查更新。")?;
    if let Some(prepared) = pending.as_ref() {
        return Ok(prepared_status(&app, &prepared.update));
    }
    match policy.tier {
        AppTier::Ota => {
            let (update, _) = matching_installer(&app, &paths, &ota, policy, &status).await?;
            Ok(updater_status(
                &app,
                true,
                true,
                false,
                Some(update.version),
                status.notes,
                "available",
                "发现已签名的新版本。",
            ))
        }
        AppTier::Reinstall => Ok(updater_status(
            &app,
            true,
            false,
            false,
            Some(policy.latest_version.clone()),
            status.notes,
            "reinstall",
            status.message,
        )),
        AppTier::UpToDate => Ok(updater_status(
            &app,
            true,
            false,
            false,
            None,
            None,
            "upToDate",
            "当前已是最新版本。",
        )),
    }
}

fn require_install_target(
    policy: &AppDecision,
    signatures: &[String],
    installer_version: &str,
    installer_signature: &str,
) -> Result<(), String> {
    if policy.tier != AppTier::Ota
        || installer_version != policy.latest_version.as_str()
        || installer_signature.trim().is_empty()
        || !signatures.iter().any(|signed| signed.trim() == installer_signature.trim())
    {
        return Err("安装包与已验证的更新策略不一致，请重新检查更新。".into());
    }
    Ok(())
}

fn reconcile_prepared<T>(
    pending: &mut Option<T>,
    refreshed: Result<OtaStatus, String>,
    target: impl FnOnce(&T) -> (&str, &str, &str),
) -> Result<OtaStatus, String> {
    // A failed or stale refresh cannot authorize installation or retire bytes.
    let mut status = refreshed?;
    let Some(prepared) = pending.as_ref() else {
        return Ok(status);
    };
    let (version, signature, updater_sha256) = target(prepared);
    let authorized = status.app.as_ref().is_some_and(|policy| {
        status.updater_sha256.as_deref() == Some(updater_sha256)
            && require_install_target(policy, &status.installer_signatures, version, signature).is_ok()
    });
    if authorized {
        status.prepared_version = Some(version.to_owned());
    } else {
        // Dropping the staged update also closes its anonymous installer file.
        *pending = None;
    }
    Ok(status)
}

async fn refresh_policy(
    app: &tauri::AppHandle,
    paths: &AppPaths,
    ota: &OtaState,
    pending: &mut Option<PreparedUpdate>,
) -> Result<OtaStatus, String> {
    let refreshed = check_channel(app, paths, ota).await;
    reconcile_prepared(pending, refreshed, PreparedUpdate::target)
}

#[tauri::command]
pub async fn install_update(
    app: tauri::AppHandle,
    paths: State<'_, AppPaths>,
    ota: State<'_, OtaState>,
    runtime: State<'_, UpdaterRuntimeState>,
    expected_version: Option<String>,
    on_event: Channel<UpdaterProgressEvent>,
) -> Result<UpdaterStatus, String> {
    if !updater_is_configured(&app) {
        return Err("此构建未配置签名更新通道。".into());
    }
    let mut pending = runtime.pending.try_lock().map_err(|_| "另一个更新操作正在进行。")?;
    let status = refresh_policy(&app, &paths, &ota, &mut pending).await?;
    let policy = status.app.as_ref()
        .ok_or("无法验证此版本的更新策略，请重新检查更新。")?;
    if policy.tier == AppTier::Reinstall {
        return Err("这个版本需要重新下载安装，不能在当前版本上直接更新。".into());
    }

    if expected_version.as_ref().is_some_and(|version| version != &policy.latest_version) {
        return Err("可用版本已变更，请重新检查更新。".into());
    }
    if let Some(prepared) = pending.as_ref() {
        return Ok(prepared_status(&app, &prepared.update));
    }
    if policy.tier == AppTier::UpToDate {
        send_update_event(&on_event, "upToDate", 0, None, "当前已是最新版本。");
        return Ok(updater_status(
            &app,
            true,
            false,
            false,
            None,
            None,
            "upToDate",
            "当前已是最新版本。",
        ));
    }

    send_update_event(&on_event, "checking", 0, None, "正在确认最新版本。");
    let (mut update, updater_sha256) = matching_installer(&app, &paths, &ota, policy, &status).await?;
    update.body = status.notes;
    update.signature = update.signature.trim().to_owned();
    update.timeout = Some(INSTALLER_TIMEOUT);
    let downloaded = Arc::new(AtomicU64::new(0));
    let mut errors = Vec::new();
    let mut bytes = None;
    // Same signed bytes from any source: `download` verifies the minisign
    // signature from the updater manifest before returning.
    for url in installer_candidates(&paths, &ota, &update.download_url.clone()) {
        let host = url.host_str().unwrap_or_default().to_string();
        update.download_url = url;
        downloaded.store(0, Ordering::Release);
        send_update_event(&on_event, "downloading", 0, None, &format!("正在从 {host} 下载并验证更新签名。"));
        let chunk_downloaded = Arc::clone(&downloaded);
        let chunk_channel = on_event.clone();
        let result = update
            .download(
                move |chunk_size, content_length| {
                    let total = chunk_downloaded.fetch_add(chunk_size as u64, Ordering::AcqRel)
                        + chunk_size as u64;
                    send_update_event(
                        &chunk_channel,
                        "downloading",
                        total,
                        content_length,
                        "正在下载并验证更新签名。",
                    );
                },
                || {},
            )
            .await;
        match result {
            Ok(data) => {
                bytes = Some(data);
                break;
            }
            Err(error) => errors.push(format!("{host}: {error}")),
        }
    }
    let bytes = bytes.ok_or_else(|| format!("所有下载源都失败了：{}", errors.join("; ")))?;
    let mut file = tempfile::tempfile().map_err(|error| error.to_string())?;
    file.write_all(&bytes).map_err(|error| error.to_string())?;
    let status = prepared_status(&app, &update);
    *pending = Some(PreparedUpdate { update, updater_sha256, file });
    Ok(status)
}

fn prepared_status(app: &tauri::AppHandle, update: &tauri_plugin_updater::Update) -> UpdaterStatus {
    let mut status = updater_status(
        app, true, true, false, Some(update.version.clone()), update.body.clone(),
        "ready", "更新已下载并验证。准备好后可安装并重启。",
    );
    status.requires_restart = true;
    status
}

#[tauri::command]
pub async fn restart_after_update(
    app: tauri::AppHandle,
    paths: State<'_, AppPaths>,
    db: State<'_, AppDb>,
    ota: State<'_, OtaState>,
    runtime: State<'_, UpdaterRuntimeState>,
) -> Result<Option<OtaStatus>, String> {
    let mut pending = runtime.pending.try_lock().map_err(|_| "另一个更新操作正在进行。")?;
    if pending.is_none() {
        return Err("请先下载并验证更新。".into());
    }
    // Fetch and verify current policy under the same lock as the install.
    // A failed check leaves the staged installer available for a later attempt.
    let status = refresh_policy(&app, &paths, &ota, &mut pending)
        .await
        .map_err(|error| format!("暂时无法重新验证更新策略，已保留安装包。请稍后重试。{error}"))?;
    if status.prepared_version.is_none() {
        return Ok(Some(status));
    }
    // On Windows install starts the installer and exits this process. Other
    // platforms return here and require an explicit application restart.
    apply_prepared(&mut pending, |update| {
        let bundle = app.path().resource_dir().map_err(|error| error.to_string())?.join("reading");
        let retained = paths.app_data.join("ota").join("retained-reading");
        db.with_conn(|conn| ielts_db::preserve_bundled_reading_sessions(conn, &bundle, &retained))
            .map_err(|error| format!("未能保留未完成的阅读练习，已暂停安装。请重试或结束相关练习后安装：{error}"))?;
        update.install()
    })?;
    app.request_restart();
    Ok(None)
}

fn apply_prepared<T>(
    pending: &mut Option<T>,
    install: impl FnOnce(&mut T) -> Result<(), String>,
) -> Result<(), String> {
    install(pending.as_mut().ok_or("请先下载并验证更新。")?)?;
    *pending = None;
    Ok(())
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        name: "ielts-practice".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        tauri_version: tauri::VERSION.into(),
        product_name: "IELTS Practice".into(),
        host: "tauri".into(),
    }
}

#[tauri::command]
pub fn get_startup_diagnostics(paths: State<'_, AppPaths>) -> StartupDiagnostics {
    StartupDiagnostics {
        boot_id: uuid::Uuid::new_v4().to_string(),
        started_at: chrono::Utc::now().to_rfc3339(),
        app_data: paths.app_data.display().to_string(),
        logs_dir: paths.logs.display().to_string(),
        notes: vec![
            "Updater is fail-closed; release builds inject a signed endpoint and public key."
                .into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_prepared, reconcile_prepared, require_install_target, updater_config_is_ready,
        AppDecision, AppTier, OtaStatus,
    };
    use ielts_ota::{manifest::AppRelease, policy::decide_app};
    use serde_json::json;

    const FIXTURE_DIGEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn installer_must_match_a_signed_ota_decision() {
        let mut policy = AppDecision {
            tier: AppTier::Ota,
            current_version: "0.1.0".into(),
            latest_version: "0.2.0".into(),
            forced: false,
        };
        let signatures = vec!["signed-package".into()];
        assert!(require_install_target(&policy, &signatures, "0.2.0", "signed-package").is_ok());
        assert!(require_install_target(&policy, &[], "0.2.0", "signed-package").is_err());
        assert!(require_install_target(&policy, &signatures, "0.2.0", "different-package").is_err());
        assert!(require_install_target(&policy, &signatures, "0.3.0", "signed-package").is_err());
        assert!(require_install_target(&policy, &signatures, "0.1.5", "signed-package").is_err());
        policy.tier = AppTier::Reinstall;
        assert!(require_install_target(&policy, &signatures, "0.2.0", "signed-package").is_err());
        policy.tier = AppTier::UpToDate;
        assert!(require_install_target(&policy, &signatures, "0.2.0", "signed-package").is_err());
    }

    #[test]
    fn refreshed_install_policy_retires_the_staged_file() {
        let mut release = AppRelease {
            version: "0.2.0".into(),
            installer_signatures: vec!["signed-package".into()],
            min_ota_version: Some("0.1.0".into()),
            min_supported_version: None,
            notes: None,
            download_pages: Vec::new(),
        };
        let current = semver::Version::new(0, 1, 0);
        let status = |release: &AppRelease| OtaStatus {
            configured: true,
            current_version: current.to_string(),
            app: Some(decide_app(&current, release)),
            installer_signatures: release.installer_signatures.clone(),
            updater_sha256: Some(FIXTURE_DIGEST.into()),
            prepared_version: None,
            notes: None,
            download_pages: Vec::new(),
            content: Vec::new(),
            source: None,
            message: String::new(),
        };
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_owned();
        let mut pending = Some(file);
        let staged_target: fn(&tempfile::NamedTempFile) -> (&str, &str, &str) =
            |_| ("0.2.0", "signed-package", FIXTURE_DIGEST);
        assert_eq!(
            reconcile_prepared(&mut pending, Ok(status(&release)), staged_target)
                .unwrap()
                .prepared_version
                .as_deref(),
            Some("0.2.0"),
        );
        assert!(path.exists());

        release.min_ota_version = Some("0.1.1".into());
        assert!(reconcile_prepared(&mut pending, Ok(status(&release)), staged_target)
            .unwrap()
            .prepared_version
            .is_none());
        assert!(pending.is_none());
        assert!(!path.exists());
    }


    #[test]
    fn applying_requires_a_download_and_preserves_it_for_retry_on_failure() {
        let mut pending = None;
        assert!(apply_prepared(&mut pending, |_| panic!("unexpected install")).is_err());
        pending = Some("1.2.0");
        assert!(apply_prepared(&mut pending, |_| Err("installer failed".into())).is_err());
        assert_eq!(pending, Some("1.2.0"));
        apply_prepared(&mut pending, |_| Ok(())).unwrap();
        assert!(pending.is_none());
    }

    #[test]
    fn updater_config_requires_https_endpoint_and_pubkey() {
        assert!(!updater_config_is_ready(None));
        assert!(!updater_config_is_ready(Some(&json!({
            "endpoints": [],
            "pubkey": ""
        }))));
        assert!(!updater_config_is_ready(Some(&json!({
            "endpoints": ["http://updates.example.test/latest.json"],
            "pubkey": "public-key"
        }))));
        assert!(updater_config_is_ready(Some(&json!({
            "endpoints": ["https://updates.example.test/latest.json"],
            "pubkey": "public-key"
        }))));
    }

    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../developer/tests/rust/ota_app_channel.rs"
    ));
}

#[tauri::command]
pub fn get_performance_budgets() -> ielts_domain::dto::CommandResponse<serde_json::Value> {
    let b = ielts_db::DEFAULT_BUDGETS;
    ielts_domain::dto::CommandResponse::success(serde_json::json!({
        "coldStartInteractiveMs": b.cold_start_interactive_ms,
        "warmStartInteractiveMs": b.warm_start_interactive_ms,
        "libraryFirstPaintMs": b.library_first_paint_ms,
        "answerLocalSaveMs": b.answer_local_save_ms,
        "historyFirstPageMs": b.history_first_page_ms,
        "resultOpenMs": b.result_open_ms,
        "evaluationUiLatencyMs": b.evaluation_ui_latency_ms
    }))
}

#[tauri::command]
pub fn get_query_plan_baselines(
    db: tauri::State<'_, crate::app::state::AppDb>,
) -> ielts_domain::dto::CommandResponse<Vec<ielts_db::QueryPlanBaseline>> {
    match db.with_conn(|conn| ielts_db::collect_query_plan_baselines(conn)) {
        Ok(v) => ielts_domain::dto::CommandResponse::success(v),
        Err(e) => ielts_domain::dto::CommandResponse::failure(ielts_domain::ErrorEnvelope {
            code: "perf.query_plan".into(),
            message: e.to_string(),
            retryable: false,
            context: None,
            cause_id: None,
        }),
    }
}
