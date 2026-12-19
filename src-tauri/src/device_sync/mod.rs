//! Paired desktops, one background worker per process. Only the small final
//! insert takes the application's connection. No network or UI waits under it.
mod discovery;
mod members;
mod names;
use members::{Member, Options, Scope, Signed};
mod protocol;
mod scheduler;
mod wire;

#[cfg(test)]
#[path = "../../../developer/tests/rust/device_sync.rs"]
mod tests;

use crate::app::state::{AppDb, AppPaths};
use discovery::{addr, addresses, Discovery};
use ielts_db::{
    device_sync as db,
    sqlite::{open_connection, DbError, DbOpenOptions},
};
use ielts_domain::CommandResponse;
use protocol::Preview;
use scheduler::Schedule;
use rusqlite::{Connection, OptionalExtension};
use db::Counts;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use wire::{exchange, Identity};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Default, Serialize, Clone)]
struct PeerProgress {
    address: Option<Ipv4Addr>,
    phase: &'static str,
    sent: usize,
    received: usize,
    changed: Option<i64>,
    unconfirmed: usize,
    waiting: usize,
    invalid: usize,
}

#[derive(Default, Serialize, Clone)]
pub struct Status {
    phase: &'static str,
    #[serde(rename = "localId")]
    local_id: String,
    names: names::Names,
    addresses: Vec<Ipv4Addr>,
    found: Vec<Ipv4Addr>,
    code: String,
    token: String,
    preview: Preview,
    last: Option<i64>,
    paired: bool,
    members: Vec<Member>,
    peers: BTreeMap<String, PeerProgress>,
    options: Options,
    review: Option<serde_json::Value>,
    /// What waits for the learner; recomputed after a round, a decision and a prune.
    counts: db::Counts,
    /// The words of a copy that can only be copied, never reopened.
    text: Option<String>,
    stale: bool,
    failed: bool,
}
impl Status {
    fn summarize(&mut self) {
        if !self.paired || self.phase == "stopping" {
            return;
        }
        let online = self.peers.values().filter(|m| m.phase != "offline").count();
        self.preview.unconfirmed = self.peers.values().map(|m| m.unconfirmed).sum();
        self.preview.waiting = self.peers.values().map(|m| m.waiting).sum();
        self.preview.invalid = self.peers.values().map(|m| m.invalid).sum();
        self.phase = if online == 0 {
            "offline"
        } else if self.preview.invalid > 0 {
            "invalid"
        } else if self.preview.waiting > 0 {
            "pending"
        } else if self.preview.unconfirmed > 0 {
            "unconfirmed"
        } else if self.peers.values().any(|m| m.phase == "catchingUp") {
            "catchingUp"
        } else if online < self.members.len() {
            "partial"
        } else {
            "done"
        };
    }
    fn offline(&mut self, id: &str) {
        self.peers.entry(id.to_owned()).or_default().phase = "offline";
        self.summarize();
    }
    fn expire_contacts(&mut self, now: i64) {
        for m in &self.members {
            if m.last.is_some_and(|last| now.saturating_sub(last) > 12_000) {
                self.peers.entry(m.id.clone()).or_default().phase = "offline";
            }
        }
        self.summarize();
    }
}
#[derive(Default)]
struct Control {
    view: Status,
    // None while loading, after a load failure or while saving a change.
    // The default UI value alone never authorizes an automatic report.
    applied_secondary: Option<bool>,
    start: bool,
    add: bool,
    cancel: bool,
    revoke: Option<String>,
    options: Option<Options>,
    stop: bool,
    now: bool,
    prune: bool,
    join: Option<Ipv4Addr>,
    confirmed: String,
    approved: String,
    socket: Option<TcpStream>,
}
impl Control {
    fn reset(&mut self) {
        let names = std::mem::take(&mut self.view.names);
        *self = Self::default();
        self.view.names = names;
    }

    fn cancel_invitation(&mut self) {
        if self.view.paired || !matches!(self.view.phase,
            "pair" | "connecting" | "verify" | "waiting" | "preview" | "awaitingApproval" | "backupFailed")
        {
            return;
        }
        self.cancel = true;
        self.join = None;
        self.confirmed.clear();
        self.approved.clear();
        self.view.phase = "cancelling";
        if let Some(s) = self.socket.take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }

    fn reset_invitation(&mut self) {
        self.cancel = false;
        self.join = None;
        self.confirmed.clear();
        self.approved.clear();
        self.view.code.clear();
        self.view.token.clear();
        self.view.preview = Preview::default();
    }
}
#[derive(Default, Clone)]
pub struct SyncService(Arc<Mutex<Control>>, Arc<tokio::sync::Notify>);
impl SyncService {
    fn state(&self) -> std::sync::MutexGuard<'_, Control> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
    fn phase(&self, p: &'static str) {
        let mut state = self.state();
        state.view.phase = p;
        if matches!(p, "reset" | "unavailable") {
            state.applied_secondary = None;
        }
    }

    pub(crate) fn weekly_allowed(&self) -> bool {
        let state = self.state();
        !state.stop && state.applied_secondary == Some(false) && !state.view.options.secondary
    }

    pub(crate) async fn weekly_resumed(&self) {
        self.1.notified().await;
    }

    fn loaded_options(&self, options: Option<&Options>) {
        let mut state = self.state();
        state.view.options = options.cloned().unwrap_or_default();
        state.view.phase = if options.is_some() { "offline" } else { "off" };
        state.applied_secondary = Some(state.view.options.secondary);
        if !state.view.options.secondary {
            self.1.notify_one();
        }
    }

    fn persisted_options(&self, options: &Options) {
        let mut state = self.state();
        if state.view.options.secondary != options.secondary {
            return;
        }
        let previous = state.applied_secondary.replace(options.secondary);
        if !options.secondary && previous != Some(false) {
            self.1.notify_one();
        }
    }
    /// Bound what sync keeps soon, for example after a backup was restored.
    pub fn prune_soon(&self) {
        self.state().prune = true
    }
    fn active(&self) -> Result<()> {
        if self.state().stop {
            return Err("cancelled".into());
        }
        Ok(())
    }
}
#[tauri::command]
pub async fn device_sync(
    app: AppHandle,
    action: String,
    value: Option<String>,
) -> CommandResponse<Status> {
    let service = app.state::<SyncService>();
    let value = value.unwrap_or_default();
    if matches!(action.as_str(), "review" | "text" | "resolve" | "restore") {
        return review_or_decide(&app, &service, action, value).await;
    }
    if matches!(action.as_str(), "rename" | "shuffle") {
        let dir = app.state::<AppPaths>().app_data.clone();
        let sync = service.inner().clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            let mut state = sync.state();
            if state.view.names.local.is_empty() {
                return false;
            }
            state.view.names.rename(&dir, (action == "rename").then_some(value.as_str())).is_ok()
        }).await;
        let mut view = service.state().view.clone();
        view.failed = !matches!(result, Ok(true));
        return CommandResponse::success(view);
    }
    let mut state = service.state();
    match action.as_str() {
        "start" if matches!(state.view.phase, "off" | "expired") => {
            state.reset();
            state.start = true;
            state.view.phase = "starting";
        }
        "join" if state.view.phase == "pair" => {
            state.join = value.parse::<Ipv4Addr>().ok().filter(Ipv4Addr::is_private);
        }
        "trust"
            if state.view.phase == "verify" && !value.is_empty() && value == state.view.code =>
        {
            state.confirmed = value;
            state.view.phase = "waiting";
        }
        "merge"
            if state.view.phase == "preview" && !value.is_empty() && value == state.view.token =>
        {
            state.approved = value;
            state.view.phase = "awaitingApproval";
        }
        "cancel" => state.cancel_invitation(),
        "add" if state.view.paired && state.view.members.len() < members::MAX_MEMBERS => state.add = true,
        "options" if state.view.paired => {
            if let Ok((name, enabled)) = serde_json::from_str::<(String, bool)>(&value) {
                match name.as_str() {
                    "ai" => state.view.options.ai = enabled,
                    "files" => state.view.options.files = enabled,
                    "secondary" => {
                        state.view.options.secondary = enabled;
                        state.applied_secondary = None;
                    }
                    _ => return CommandResponse::success(state.view.clone()),
                }
                state.options = Some(state.view.options.clone());
                if !enabled && name != "secondary" {
                    if let Some(socket) = state.socket.take() {
                        let _ = socket.shutdown(std::net::Shutdown::Both);
                    }
                }
            }
        }
        "revoke" if state.view.paired && state.view.members.iter().any(|m| m.id == value) => {
            state.revoke = Some(value);
            if let Some(s) = state.socket.take() {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
        }
        "now" => state.now = true,
        "stop" => {
            state.stop = true;
            state.view.phase = "stopping";
            if let Some(s) = state.socket.take() {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
        }
        _ => (),
    }
    CommandResponse::success(state.view.clone())
}

/// Words only a person decides: the review list, reading a copy as text, and
/// what a learner answers in it. Only answers rewrite data.
async fn review_or_decide(
    app: &AppHandle,
    service: &SyncService,
    action: String,
    value: String,
) -> CommandResponse<Status> {
    let mut view = service.state().view.clone();
    let decide = matches!(action.as_str(), "resolve" | "restore");
    if decide && app.state::<crate::lan::Lan>().status().await.running {
        view.failed = true;
        return CommandResponse::success(view);
    }
    let path = app.state::<AppDb>().path.clone();
    let backups = app.state::<AppPaths>().backups.clone();
    let writer = app.state::<AppDb>().shared_connection();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<(Value, Option<String>, Counts, bool)> {
        let read = open_connection(&DbOpenOptions::read_only(path))?;
        let request: Value = serde_json::from_str(&value)?;
        let stale = decide && !decide_in(&read, &writer, &backups, &action, &request)?;
        let text = if action == "text" { Some(text_in(&read, &request)?) } else { None };
        let page = request["page"].as_u64().unwrap_or(0) as u32;
        Ok((db::review_section(&read, page, request["section"].as_str())?, text, db::counts(&read)?, stale))
    })
    .await;
    let Ok(Ok((items, text, counts, stale))) = result else {
        view.failed = true;
        return CommandResponse::success(view);
    };
    view.review = Some(items);
    view.text = text;
    view.counts = counts.clone();
    view.stale = stale;
    if decide && !stale {
        let mut state = service.state();
        state.view.counts = counts;
        state.now = true;
        drop(state);
        crate::app::request_daily_rescan();
        let _ = app.emit("device-sync-applied", ());
    }
    CommandResponse::success(view)
}
/// Deleting here and restoring a version rewrite learning data: they get a
/// verified snapshot of their own, so the pre-sync one is never rotated out.
fn decide_in(
    read: &Connection,
    writer: &Mutex<Connection>,
    backups: &std::path::Path,
    action: &str,
    request: &Value,
) -> Result<bool> {
    let guard = writer.try_lock().map_err(|_| "busy")?;
    let generation = generation_of(&guard)?;
    let restore = action == "restore";
    if restore || request["choice"] == "delete" {
        // Stale reviews cannot rotate out a working recovery point.
        if !db::review_matches(&guard, request, restore)? {
            return Ok(false);
        }
        ielts_db::snapshot_before(read, backups, "sync-decision")?;
    }
    if restore {
        let (key, revision) = copy_of(request);
        db::restore(&guard, &generation, key, revision)?;
    } else {
        db::resolve(&guard, &generation, request)?;
    }
    Ok(true)
}
/// The writing of a copy. Changes nothing, so it needs no snapshot and no round.
fn text_in(read: &Connection, request: &Value) -> Result<String> {
    let (key, revision) = copy_of(request);
    Ok(db::copy_text(read, &generation_of(read)?, key, revision)?)
}
fn generation_of(read: &Connection) -> Result<String> {
    Ok(read.query_row("SELECT generation FROM sync_binding WHERE paired=1", [], |r| r.get(0))?)
}
fn copy_of(request: &Value) -> (&str, &str) {
    (request["key"].as_str().unwrap_or_default(), request["revision"].as_str().unwrap_or_default())
}

#[derive(Serialize, Deserialize)]
struct Config {
    identity: Identity,
    generation: String,
    peer: String,
    target: Option<Ipv4Addr>,
    watermark: i64,
    #[serde(default)]
    members: Vec<Member>,
    #[serde(default)]
    options: Options,
}
fn vault(id: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("IELTS EVO Device Sync", id)?)
}
/// How long a record that failed here is not offered again (`now` clears it).
const RETRY_PAUSE: Duration = Duration::from_secs(600);
const PRUNE_FIRST: Duration = Duration::from_secs(20);
const PRUNE_EVERY: Duration = Duration::from_secs(24 * 3600);
const PRUNE_RETRY: Duration = Duration::from_secs(3600);
const RELEASE_EVERY: Duration = Duration::from_secs(30);

/// An unacknowledged send stays visible even during the receiver's retry
/// pause. A revision changing or disappearing invalidates just that entry.
#[derive(Default)]
struct Deliveries {
    rejected: BTreeMap<String, (String, Instant, bool)>,
    unconfirmed: db::Index,
}
impl Deliveries {
    fn reconcile(&mut self, plan: &protocol::Plan, pause: Duration) {
        self.rejected.retain(|key, (hash, at, _)| {
            at.elapsed() < pause && plan.still_incoming(key, hash)
        });
        self.unconfirmed.retain(|k, h| plan.still_outgoing(k, h));
    }
    fn record(&mut self, key: &str, hash: &str, outcome: Option<db::Outcome>) -> bool {
        if matches!(outcome, Some(db::Outcome::Applied | db::Outcome::Settled)) {
            self.rejected.remove(key);
            true
        } else {
            self.rejected.insert(key.to_owned(), (hash.to_owned(), Instant::now(), outcome.is_some()));
            false
        }
    }
    fn finish(&mut self, plan: &protocol::Plan, report: protocol::Transfer, peer: &mut PeerProgress, now: i64, pause: Duration) {
        // A retry can expire during the transfer itself. Never carry that
        // expired entry into the next round, even if the pause then grows.
        self.rejected.retain(|_, (_, at, _)| at.elapsed() < pause);
        self.unconfirmed.retain(|k, h| !plan.still_outgoing(k, h));
        self.unconfirmed.extend(report.unconfirmed);
        peer.unconfirmed = self.unconfirmed.len();
        peer.waiting = self.rejected.values().filter(|(_, _, missing)| *missing).count();
        peer.invalid = self.rejected.len() - peer.waiting;
        peer.phase = if peer.invalid > 0 {
            "invalid"
        } else if peer.waiting > 0 {
            "pending"
        } else if peer.unconfirmed > 0 {
            "unconfirmed"
        } else if report.changed {
            "catchingUp"
        } else {
            "done"
        };
        if report.received + report.sent > 0 {
            peer.received = report.received;
            peer.sent = report.sent;
            peer.changed = Some(now);
        }
    }
}

struct Worker {
    writer: Arc<Mutex<Connection>>,
    backups: std::path::PathBuf,
    names_dir: std::path::PathBuf,
    notify: Box<dyn Fn() + Send>,
    credentials: fn(&str) -> Result<keyring::Entry>,
    service: SyncService,
    read: Connection,
    deliveries: RefCell<BTreeMap<String, Deliveries>>,
    cache: RefCell<members::Cache>,
    pause: Duration,
    next_prune: Mutex<Instant>,
}
impl Worker {
    fn new(
        writer: Arc<Mutex<Connection>>,
        read: Connection,
        backups: std::path::PathBuf,
        names_dir: std::path::PathBuf,
        notify: Box<dyn Fn() + Send>,
        credentials: fn(&str) -> Result<keyring::Entry>,
        service: SyncService,
    ) -> Self {
        Self {
            writer,
            backups,
            names_dir,
            notify,
            credentials,
            service,
            read,
            deliveries: RefCell::default(),
            cache: RefCell::default(),
            pause: RETRY_PAUSE,
            next_prune: Mutex::new(Instant::now() + PRUNE_FIRST),
        }
    }
    fn forget_failures(&self) {
        for delivery in self.deliveries.borrow_mut().values_mut() {
            delivery.rejected.clear();
        }
    }
    fn recount(&self) {
        if let Ok(counts) = db::counts(&self.read) {
            self.service.state().view.counts = counts;
        }
    }
    /// Finish submissions that waited for the learner, tell open pages if
    /// anything changed (`applied` counts what a round just wrote).
    fn settle_held(&self, generation: &str, mut applied: usize) -> Result<()> {
        let result = match self.writer.try_lock() {
            Ok(guard) => db::release_held_into(&guard, generation, &mut applied),
            Err(std::sync::TryLockError::WouldBlock) => Ok(()),
            Err(std::sync::TryLockError::Poisoned(_)) => Err(DbError::Message("sync writer failed".into())),
        };
        if applied > 0 {
            crate::app::request_daily_rescan();
            (self.notify)();
        }
        self.recount();
        result.map_err(Into::into)
    }
    /// Bound what sync keeps. Never blocks: a busy writer means try again soon.
    fn maintain(&self) {
        let asked = self.service.state().prune;
        let due = *self.next_prune.lock().unwrap_or_else(|p| p.into_inner());
        if !asked && Instant::now() < due {
            return;
        }
        let Ok(guard) = self.writer.try_lock() else { return };
        let done = db::prune(&guard, chrono::Utc::now());
        drop(guard);
        let wait = if done.is_ok() { PRUNE_EVERY } else { PRUNE_RETRY };
        *self.next_prune.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now() + wait;
        self.service.state().prune = false;
        self.recount();
    }
    fn load(&self) -> Result<Option<Config>> {
        let generation: Option<String> = self
            .read
            .query_row("SELECT generation FROM sync_binding", [], |r| r.get(0))
            .optional()?;
        let Some(id) = generation else {
            return Ok(None);
        };
        uuid::Uuid::parse_str(&id)?;
        // A pre-sync snapshot cannot inherit trust established after the snapshot.
        if !self
            .read
            .query_row("SELECT paired FROM sync_binding", [], |r| {
                r.get::<_, bool>(0)
            })?
        {
            return Err("sync.unconfirmed".into());
        }
        let config = Config::from_credential(&(self.credentials)(&id)?.get_secret()?)?;
        if config.generation != id
            || !config.members.iter().any(|m| m.id == config.peer)
            || config.peer.len() != 64
            || !config.peer.bytes().all(|b| b.is_ascii_hexdigit())
            || self.watermark()? < config.watermark
        {
            return Err("sync.reset".into());
        }
        Ok(Some(config))
    }
    fn watermark(&self) -> Result<i64> {
        Ok(self.read.query_row(
            "SELECT coalesce(max(serial),0) FROM sync_changes",
            [],
            |r| r.get(0),
        )?)
    }
    fn bind(&self) -> Result<Config> {
        let cfg = Config {
            identity: Identity::new()?,
            generation: uuid::Uuid::new_v4().to_string(),
            peer: String::new(),
            target: None,
            watermark: 0,
            members: vec![],
            options: Options::default(),
        };
        let guard = self.writer.try_lock().map_err(|_| "busy")?;
        guard.execute(
            "INSERT INTO sync_binding(singleton,generation) VALUES(1,?1)",
            [&cfg.generation],
        )?;
        Ok(cfg)
    }
    fn clear(&self) -> Result<()> {
        let id: Option<String> = self
            .read
            .query_row("SELECT generation FROM sync_binding", [], |r| r.get(0))
            .optional()?;
        {
            let guard = self.writer.try_lock().map_err(|_| "busy")?;
            let tx = guard.unchecked_transaction()?;
            tx.execute_batch(
                "DELETE FROM sync_binding; DELETE FROM sync_changes; DELETE FROM sync_grants;",
            )?;
            tx.commit()?;
        }
        if let Some(id) = id {
            let _ = (self.credentials)(&id)?.delete_credential();
        }
        let mut state = self.service.state();
        if state.view.names.local.is_empty() {
            state.view.names = names::Names::open(&self.names_dir, &[], None);
        } else {
            state.view.names.retain(&self.names_dir, &[]);
        }
        Ok(())
    }
    #[cfg(test)]
    fn receive(&self, cfg: &Config, key: &str, hash: &str, item: &db::Record) -> Result<bool> {
        let outcome = self.apply(cfg, key, hash, item, None)?;
        Ok(matches!(outcome, Some(db::Outcome::Applied | db::Outcome::Settled)))
    }
    /// What became of a record a peer sent; `None` when it was not valid.
    fn apply(
        &self,
        cfg: &Config,
        key: &str,
        hash: &str,
        item: &db::Record,
        origin: Option<(&str, &str)>,
    ) -> Result<Option<db::Outcome>> {
        self.service.active()?;
        self.write(cfg, key, hash, item, origin)
    }
    fn write(
        &self,
        cfg: &Config,
        key: &str,
        hash: &str,
        item: &db::Record,
        origin: Option<(&str, &str)>,
    ) -> Result<Option<db::Outcome>> {
        let Ok(apply) = db::prepare_signed(key, hash, item, origin) else {
            return Ok(None);
        };
        let guard = self.writer.try_lock().map_err(|_| "busy")?;
        match apply(&guard, &cfg.generation) {
            Ok(outcome) => Ok(Some(outcome)),
            Err(DbError::Validation(_)) => Ok(None),
            Err(DbError::Sqlite(rusqlite::Error::SqliteFailure(e, _)))
                if e.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }
    fn round(&self, cfg: &mut Config, catalog: &mut db::Catalog, socket: TcpStream) -> Result<()> {
        let client = cfg.target.is_some();
        let address = match socket.peer_addr()?.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        };
        self.service.state().socket = Some(socket.try_clone()?);
        let paired = self.service.state().view.paired;
        let pin = if !client && paired { "" } else { &cfg.peer };
        let (mut stream, id, version) = cfg.identity.connect(socket, client, pin)?;
        if paired {
            let i = cfg
                .members
                .iter()
                .position(|m| m.id == id)
                .ok_or("unknown member")?;
            cfg.select(i);
        } else if cfg.peer.is_empty() && cfg.members.iter().any(|m| m.id == id) {
            // Existing devices may continue polling during an invitation.
            return Ok(());
        }
        let s = &mut *stream;
        self.service.active()?;
        if cfg.peer.is_empty() {
            let mut ids = [cfg.identity.id(), id.clone()];
            ids.sort();
            let code = db::digest(&ids)?[..12].to_uppercase();
            let trusted = {
                let mut state = self.service.state();
                state.view.code = code.clone();
                if state.confirmed != code {
                    state.view.phase = "verify";
                }
                state.confirmed == code
            };
            if trusted {
                cfg.peer = id;
            }
        }
        let ready = exchange(s, client, &!cfg.peer.is_empty())?;
        if !ready || cfg.peer.is_empty() {
            return Ok(());
        }
        self.service.active()?;
        catalog.refresh(&self.read, &cfg.generation)?;
        self.cache.borrow_mut().refresh(&self.read, catalog)?;
        let scope = Scope::agree(self, cfg, s, client, version)?;
        let mut plan = scope.compare(&mut self.cache.borrow_mut(), &cfg.peer, catalog, s, client)?;
        let mut deliveries = self.deliveries.borrow_mut();
        let delivery = deliveries.entry(cfg.peer.clone()).or_default();
        delivery.reconcile(&plan, self.pause);
        plan.trim(s, client, |key, hash| {
            delivery.rejected.contains_key(key) || db::settled(&self.read, key, hash).unwrap_or(false)
        })?;
        let approved = {
            let mut state = self.service.state();
            if !paired {
                state.view.preview = plan.preview.clone();
                state.view.token = plan.token.clone();
            }
            let ok = paired || state.approved == plan.token;
            if !ok {
                state.view.phase = "preview";
            }
            ok
        };
        if !exchange(s, client, &approved)? || !approved {
            return Ok(());
        }
        if !paired {
            {
                let mut state = self.service.state();
                if state.cancel || state.stop {
                    return Err("cancelled".into());
                }
                state.view.phase = "backup";
            }
            if ielts_db::snapshot_before(&self.read, &self.backups, "sync").is_err() {
                self.service.phase("backupFailed");
                self.service.state().approved.clear();
                return Err("snapshot".into());
            }
            self.service.active()?;
            db::check_binding(&self.read, &cfg.generation)?;
        }
        if exchange(s, client, &plan.token)? != plan.token {
            return Err("changed".into());
        }
        if !paired {
            self.service.active()?;
            cfg.watermark = self.watermark()?;
            cfg.persist(self)?;
        }
        if !exchange(s, client, &true)? {
            return Err("credentials".into());
        }
        self.service.active()?;
        db::check_binding(&self.read, &cfg.generation)?;
        if !paired {
            let guard = self.writer.try_lock().map_err(|_| "busy")?;
            if guard.execute(
                "UPDATE sync_binding SET paired=1 WHERE generation=?1",
                [&cfg.generation],
            )? != 1
            {
                return Err("sync.reset".into());
            }
        }
        if !paired {
            // Shared rows from an earlier backup are also valid merge bases.
            for (key, hash) in &catalog.index {
                if !key.starts_with("v:") || hash == db::REMOVED || !scope.permits(key, hash) || !plan.shared(key) {
                    continue;
                }
                let Some(item) = db::export(&self.read, key)? else {
                    continue;
                };
                if db::digest(&item)? != *hash {
                    continue;
                }
                self.service.active()?;
                if let Ok(guard) = self.writer.try_lock() {
                    db::published(&guard, &cfg.generation, key, &item)?;
                }
            }
        }
        self.service.state().view.paired = true;
        if plan.preview.incoming + plan.preview.outgoing > 0 {
            self.service.phase("syncing");
        }
        let mut applied = 0;
        let transfer = plan.transfer(
            s,
            client,
            |key| {
                self.service.active()?;
                let tx = self.read.unchecked_transaction()?;
                db::check_binding(&tx, &cfg.generation)?;
                let Some(item)=db::export(&tx,key)? else{return Ok(None)};
                let hash=db::digest(&item)?;
                if catalog.index.get(key)!=Some(&hash){return Ok(None)}
                let published:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='head')",[key,&hash],|r|r.get(0))?;
                drop(tx);
                if !published && matches!(item,db::Record::Document{..}){
                    let guard=self.writer.try_lock().map_err(|_|"busy")?;
                    db::published(&guard,&cfg.generation,key,&item)?;
                }
                Ok(Some(scope.envelope(key,item)?))
            },
            |key, hash, item: &Signed| {
                let allowed = scope.permits(key, hash) && scope.accepts(&item.item) && item.verify(cfg, key, hash).is_ok();
                let outcome = if allowed {
                    self.apply(cfg, key, hash, &item.item, Some((&item.signer, &item.proof)))?
                } else {
                    None
                };
                applied += usize::from(outcome == Some(db::Outcome::Applied));
                Ok(delivery.record(key, hash, outcome))
            },
        );
        // Each aggregate is committed independently. A broken connection
        // after the first one must not hide those changes from open pages.
        if plan.preview.incoming > 0 {
            self.settle_held(&cfg.generation, applied)?;
        }
        let report = transfer?;
        // Only exchange names after both approvals, never in discovery or
        // while verifying an invitation. Reuse the final acknowledgement.
        let local = self.service.state().view.names.local.clone();
        let name = wire::finish(s, client, version, local)?;
        let serial = self.watermark()?;
        let now = chrono::Utc::now().timestamp_millis();
        let mut changed_address = false;
        if let Some(m) = cfg.members.iter_mut().find(|m| m.id == cfg.peer) {
            m.last = Some(now);
            // Only a pinned, successful outbound handshake may replace a
            // saved address. Inbound addresses are shown but never dialed.
            if client && address.is_some() && address != m.target {
                changed_address = true;
                m.target = address;
                cfg.target = address;
            }
        }
        if serial != cfg.watermark || changed_address {
            cfg.watermark = serial;
            cfg.persist(self)?;
        }
        let mut state = self.service.state();
        state.view.names.remember(&self.names_dir, &cfg.peer, name.as_deref());
        let peer = state.view.peers.entry(cfg.peer.clone()).or_default();
        peer.address = address;
        delivery.finish(&plan, report, peer, now, self.pause);
        state.view.last = Some(now);
        state.view.members = cfg.members.clone();
        state.view.preview = plan.preview;
        state.view.summarize();
        Ok(())
    }

    fn session(&self, mut cfg: Config) -> Result<()> {
        let mut start = Instant::now();
        let mut schedule = Schedule::default();
        let mut prefer_incoming = true;
        let own = cfg.identity.id();
        let discovery = Discovery::new(&own).ok();
        let mut listeners = Vec::new();
        let mut catalog = db::Catalog::default();
        let mut network = None;
        let mut next_pair = Instant::now();
        let mut released = Instant::now();
        self.deliveries.borrow_mut().clear();
        self.cache.replace(members::Cache::default());
        {
            let mut state = self.service.state();
            state.view.local_id = own.clone();
            state.view.members = cfg.members.clone();
            state.view.options = cfg.options.clone();
            state.view.paired = !cfg.peer.is_empty();
            state.view.phase = if state.view.paired { "offline" } else { "pair" };
        }
        loop {
            thread::sleep(scheduler::TICK);
            self.service.active()?;
            db::check_binding(&self.read, &cfg.generation)?;
            self.maintain();
            if released.elapsed() > RELEASE_EVERY {
                released = Instant::now();
                self.settle_held(&cfg.generation, 0)?;
            }
            let (add, revoke, options) = {
                let mut state = self.service.state();
                (
                    std::mem::take(&mut state.add),
                    state.revoke.take(),
                    state.options.take(),
                )
            };
            if let Some(id) = revoke {
                cfg.members.retain(|m| m.id != id);
                if cfg.members.is_empty() {
                    self.service.state().stop = true;
                    return Ok(());
                }
                cfg.select(0);
                cfg.persist(self)?;
                self.deliveries.borrow_mut().remove(&id);
                let mut state = self.service.state();
                state.view.peers.remove(&id);
                state.view.names.retain(&self.names_dir, &cfg.members);
                state.view.members = cfg.members.clone();
                state.view.summarize();
            }
            if let Some(options) = options {
                cfg.options = options;
                cfg.persist(self)?;
                self.service.persisted_options(&cfg.options);
                schedule.wake(Instant::now(), true);
            }
            if add {
                cfg.peer.clear();
                cfg.target = None;
                let mut state = self.service.state();
                state.reset_invitation();
                state.view.paired = false;
                state.view.phase = "pair";
                start = Instant::now();
                next_pair = start;
                schedule = Schedule::default();
            }
            let (paired, cancel) = {
                let state = self.service.state();
                (state.view.paired, state.cancel)
            };
            if !paired && (cancel || start.elapsed() > Duration::from_secs(300)) {
                if !self.service.state().view.members.is_empty() {
                    // Only the last committed membership may survive a
                    // cancelled or expired invitation, never a preview.
                    cfg = self.load()?.ok_or("missing binding")?;
                    let mut state = self.service.state();
                    state.reset_invitation();
                    state.view.members = cfg.members.clone();
                    state.view.phase = "offline";
                    state.view.paired = true;
                    continue;
                }
                self.clear()?;
                let mut state = self.service.state();
                state.reset_invitation();
                state.view.local_id.clear();
                state.view.addresses.clear();
                state.view.found.clear();
                state.view.phase = if cancel { "off" } else { "expired" };
                return Ok(());
            }
            if network.is_none_or(|t: Instant| t.elapsed() > Duration::from_secs(5)) {
                let ips = addresses();
                listeners.retain(|(ip, _)| ips.contains(ip));
                for ip in ips {
                    if listeners.iter().any(|(a, _)| *a == ip) {
                        continue;
                    }
                    if let Ok(l) = TcpListener::bind(addr(ip)) {
                        l.set_nonblocking(true)?;
                        listeners.push((ip, l))
                    }
                }
                let current = listeners.iter().map(|(ip, _)| *ip).collect::<Vec<_>>();
                let mut state = self.service.state();
                if state.view.addresses != current || network.is_some_and(|t| t.elapsed() > Duration::from_secs(10)) {
                    schedule.wake(Instant::now(), true);
                    state.view.addresses = current;
                }
                network = Some(Instant::now());
            }
            let now = Instant::now();
            if paired {
                schedule.update(&cfg.members, now);
                if schedule.changed(self.watermark()?, now) {
                    self.recount();
                }
            }
            {
                let mut state = self.service.state();
                state.view.expire_contacts(chrono::Utc::now().timestamp_millis());
                if let Some(d) = &discovery {
                    d.poll(&own, |prefix, ip| {
                        schedule.discovered(prefix, ip, now);
                        let found = &mut state.view.found;
                        if !found.contains(&ip) && found.len() < 16 {
                            found.push(ip);
                        }
                    });
                }
                if let Some(ip) = state.join.take() {
                    cfg.target = Some(ip);
                    next_pair = now;
                    state.view.phase = "connecting";
                }
                if std::mem::take(&mut state.now) {
                    next_pair = now;
                    schedule.wake(now, true);
                    self.forget_failures();
                }
            }
            // Alternate ready outbound and inbound connections. Never accept
            // a socket only to throw it away because another peer is due.
            let accept = || listeners.iter().find_map(|(_, l)| l.accept().ok())
                .filter(|(_, ip)| matches!(ip.ip(), std::net::IpAddr::V4(a) if a.is_private()))
                .map(|(socket, _)| socket);
            let mut inbound = if prefer_incoming && (paired || cfg.target.is_none()) { accept() } else { None };
            let outgoing = if paired && inbound.is_none() { schedule.poll(&cfg.members, now) } else { None };
            if !prefer_incoming && outgoing.is_none() && (paired || cfg.target.is_none()) {
                inbound = accept();
            }
            let (dialing, socket) = if let Some(socket) = inbound {
                cfg.target = None;
                (false, Some(socket))
            } else if let Some((i, socket)) = outgoing {
                cfg.select(i);
                (true, socket)
            } else if !paired && now >= next_pair {
                let Some(ip) = cfg.target else { continue };
                (true, TcpStream::connect_timeout(&addr(ip).into(), Duration::from_secs(2)).ok())
            } else {
                continue;
            };
            prefer_incoming = dialing;
            let result = match socket {
                Some(s) => self.round(&mut cfg, &mut catalog, s),
                None => Err("offline".into()),
            };
            let mut state = self.service.state();
            state.socket = None;
            if state.stop || state.cancel {
                continue;
            }
            let busy = result.as_ref().is_err_and(|e| e.to_string() == "busy");
            if dialing && state.view.paired {
                let p = &state.view.preview;
                let follow_up = busy || p.incoming + p.outgoing > 0;
                schedule.finish(&cfg.peer, Instant::now(), result.is_ok() || busy, follow_up);
            } else if dialing {
                next_pair = Instant::now() + Duration::from_secs(1);
            }
            if result.is_ok() || (busy && state.view.paired) {
                continue;
            }
            if !state.view.paired && cfg.peer.is_empty() {
                if dialing {
                    cfg.target = None;
                }
                state.view.phase = "pair";
            } else if state.view.paired && (dialing || state.view.phase == "syncing") {
                state.view.offline(&cfg.peer);
            }
        }
    }

    fn run(&self) {
        let mut pending = self.load();
        match &pending {
            Ok(config) => self.service.loaded_options(config.as_ref().map(|cfg| &cfg.options)),
            Err(_) => self.service.phase("reset"),
        }
        let names = names::Names::for_binding(&self.names_dir, &pending);
        self.service.state().view.names = names;
        self.recount();
        loop {
            thread::sleep(Duration::from_millis(250));
            self.maintain();
            if self.service.state().stop {
                if self.clear().is_err() {
                    continue;
                }
                self.service.state().reset();
                self.service.loaded_options(None);
                pending = Ok(None);
            }
            if std::mem::take(&mut self.service.state().start) {
                pending = self.bind().map(Some);
                if let Ok(Some(cfg)) = &pending {
                    self.service.loaded_options(Some(&cfg.options));
                }
            }
            match std::mem::replace(&mut pending, Ok(None)) {
                Ok(Some(cfg)) => {
                    if self.session(cfg).is_err() {
                        self.service.phase("reset")
                    }
                }
                Err(_) => self.service.phase("reset"),
                Ok(None) => (),
            }
        }
    }
}

pub fn start(app: AppHandle) {
    let service = app.state::<SyncService>().inner().clone();
    let fallback = service.clone();
    let worker = thread::Builder::new()
        .name("device-sync".into())
        .spawn(move || {
            let path = app.state::<AppDb>().path.clone();
            match open_connection(&DbOpenOptions::read_only(path)) {
                Ok(read) => {
                    let writer = app.state::<AppDb>().shared_connection();
                    let paths = app.state::<AppPaths>();
                    let backups = paths.backups.clone();
                    let names_dir = paths.app_data.clone();
                    let notify = Box::new(move || {
                        let _ = app.emit("device-sync-applied", ());
                    });
                    Worker::new(writer, read, backups, names_dir, notify, vault, service).run()
                }
                Err(_) => service.phase("unavailable"),
            }
        });
    if worker.is_err() {
        fallback.phase("unavailable")
    }
}
