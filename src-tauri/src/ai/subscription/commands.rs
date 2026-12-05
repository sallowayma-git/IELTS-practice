//! IPC for user-approved subscription sign-in and account management.

use ielts_domain::{dto::CommandResponse, ErrorEnvelope};
use serde::Serialize;
use tauri::{AppHandle, State};

use super::codex::open_login_url;
use super::{
    failure, AccountInfo, AccountRef, LoginMethod, LoginState, LoginTicket, ModelInfo,
    PluginManifest, Result, SubscriptionRegistry,
};
use crate::app::state::{AppDb, AppVault};
use crate::commands::ai::{test_runtime, AiProviderTestResult};

type Response<T> = std::result::Result<CommandResponse<T>, ErrorEnvelope>;

#[derive(Serialize)]
pub(crate) struct PluginCard {
    #[serde(flatten)]
    manifest: PluginManifest,
    risk_confirmed: bool,
}

#[derive(Serialize)]
pub(crate) struct AccountCard {
    #[serde(flatten)]
    account: AccountInfo,
    quota_exhausted: bool,
    resets_at: Option<i64>,
}

#[tauri::command]
pub(crate) fn ai_sub_list_plugins(
    db: State<'_, AppDb>,
) -> Result<CommandResponse<Vec<PluginCard>>> {
    let cards: Result<Vec<_>> = db
        .subscriptions
        .manifests()
        .into_iter()
        .map(|manifest| {
            let risk_confirmed = risk_confirmed(&db.subscriptions, manifest.id)?;
            Ok(PluginCard {
                manifest,
                risk_confirmed,
            })
        })
        .collect();
    cards.map(CommandResponse::success)
}

#[tauri::command]
pub(crate) async fn ai_sub_begin_login(
    app: AppHandle,
    db: State<'_, AppDb>,
    plugin_id: String,
    method: LoginMethod,
    risk_confirmed: Option<bool>,
) -> Response<LoginTicket> {
    let registry = &db.subscriptions;
    let plugin = registry.plugin(&plugin_id)?;
    check_consent(registry, plugin.manifest(), risk_confirmed.unwrap_or(false))?;
    let ticket = plugin.begin_login(method).await?;
    if matches!(method, LoginMethod::Browser) {
        if let Err(error) = open_login_url(&app, &ticket.url) {
            plugin.cancel_login(&ticket.id).await;
            return Err(error);
        }
    }
    registry.register_ticket(ticket.clone(), plugin)?;
    Ok(CommandResponse::success(ticket))
}

#[tauri::command]
pub(crate) async fn ai_sub_login_status(
    app: AppHandle,
    db: State<'_, AppDb>,
    ticket: String,
    open_verification: Option<bool>,
) -> Response<LoginState> {
    let registered = db.subscriptions.ticket(&ticket)?;
    let state = registered.plugin.poll_login(&ticket).await?;
    if open_verification.unwrap_or(false)
        && matches!(state, LoginState::Waiting)
        && registered.ticket.user_code.is_some()
    {
        open_login_url(&app, &registered.ticket.url)?;
    }
    Ok(CommandResponse::success(state))
}

#[tauri::command]
pub(crate) async fn ai_sub_submit_callback(
    db: State<'_, AppDb>,
    ticket: String,
    url: String,
) -> Response<()> {
    let registered = db.subscriptions.ticket(&ticket)?;
    registered.plugin.submit_callback(&ticket, &url).await?;
    Ok(CommandResponse::success(()))
}

#[tauri::command]
pub(crate) async fn ai_sub_cancel_login(db: State<'_, AppDb>, ticket: String) -> Response<()> {
    if let Ok(registered) = db.subscriptions.ticket(&ticket) {
        registered.plugin.cancel_login(&ticket).await;
    }
    Ok(CommandResponse::success(()))
}

#[tauri::command]
pub(crate) fn ai_sub_list_accounts(db: State<'_, AppDb>) -> Response<Vec<AccountCard>> {
    let store = &db.subscriptions.store;
    let accounts = store
        .accounts()?
        .into_iter()
        .map(|account| {
            let quota = store.quota_status(&account.id);
            AccountCard {
                account,
                quota_exhausted: quota.is_some(),
                resets_at: quota.flatten(),
            }
        })
        .collect();
    Ok(CommandResponse::success(accounts))
}

#[tauri::command]
pub(crate) async fn ai_sub_remove_account(
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
    account_id: String,
) -> Response<bool> {
    let removed = db.subscriptions.remove_account(&account_id).await?;
    crate::ai::list_ai_configs_with_vault(&db, &vault).map_err(|_| {
        failure(
            "ai.subscription.account_unavailable",
            "无法重新读取 AI 配置",
        )
    })?;
    Ok(CommandResponse::success(removed))
}

#[tauri::command]
pub(crate) async fn ai_sub_list_models(
    db: State<'_, AppDb>,
    account_id: String,
    refresh: Option<bool>,
) -> Response<Vec<ModelInfo>> {
    let account = db
        .subscriptions
        .store
        .account(&account_id)?
        .ok_or_else(account_missing)?;
    let plugin = db.subscriptions.plugin(&account.plugin_id)?;
    let models = plugin
        .list_models(&AccountRef { id: account.id }, refresh.unwrap_or(false))
        .await?;
    Ok(CommandResponse::success(models))
}

#[tauri::command]
pub(crate) async fn ai_sub_test(
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
    account_id: String,
) -> Response<AiProviderTestResult> {
    let account = db
        .subscriptions
        .store
        .account(&account_id)?
        .ok_or_else(account_missing)?;
    let runtime = crate::ai::load_runtime_for_config(&db, &vault, &account.id)
        .map_err(|_| account_missing())?;
    Ok(test_runtime(runtime).await)
}

fn risk_confirmed(registry: &SubscriptionRegistry, plugin: &str) -> Result<bool> {
    Ok(registry
        .store
        .read_setting(&format!("risk:{plugin}"))?
        .unwrap_or(false))
}

fn check_consent(
    registry: &SubscriptionRegistry,
    manifest: &PluginManifest,
    confirmed: bool,
) -> Result<()> {
    if !manifest.experimental || risk_confirmed(registry, manifest.id)? {
        return Ok(());
    }
    if !confirmed {
        return Err(failure(
            "ai.subscription.login_failed",
            "请先确认实验性登录的风险",
        ));
    }
    registry
        .store
        .write_setting(&format!("risk:{}", manifest.id), &true)
}

fn account_missing() -> ErrorEnvelope {
    failure(
        "ai.subscription.needs_relogin",
        "订阅账号不可用，请重新登录",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experimental_plugin_needs_explicit_consent_before_its_first_login() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let manifest = &db.subscriptions.manifests()[0];
        assert!(check_consent(&db.subscriptions, manifest, false).is_err());
        assert!(check_consent(&db.subscriptions, manifest, true).is_ok());
        assert!(check_consent(&db.subscriptions, manifest, false).is_ok());
    }
}
