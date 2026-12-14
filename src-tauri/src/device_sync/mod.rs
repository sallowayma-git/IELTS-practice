//! Paired desktops, one background worker per process. Only the small final
//! insert takes the application's connection. No network or UI waits under it.
mod discovery;
mod members;
use members::{Member, Options, Scope, Signed};
mod protocol;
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
use rusqlite::{Connection, OptionalExtension};
use db::Counts;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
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
pub struct Status {
    phase: &'static str,
    addresses: Vec<Ipv4Addr>,
    found: Vec<Ipv4Addr>,
    code: String,
    token: String,
    preview: Preview,
    last: Option<i64>,
    paired: bool,
    members: Vec<Member>,
    options: Options,
    review: Option<serde_json::Value>,
    /// What waits for the learner; recomputed after a round, a decision and a prune.
    counts: db::Counts,
    /// The words of a copy that can only be copied, never reopened.
    text: Option<String>,
    failed: bool,
}
#[derive(Default)]
struct Control {
    view: Status,
    start: bool,
    add: bool,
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
#[derive(Default, Clone)]
pub struct SyncService(Arc<Mutex<Control>>);
impl SyncService {
    fn state(&self) -> std::sync::MutexGuard<'_, Control> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
    fn phase(&self, p: &'static str) {
        self.state().view.phase = p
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
    let mut state = service.state();
    match action.as_str() {
        "start" if matches!(state.view.phase, "off" | "expired") => {
            *state = Control::default();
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
            state.view.phase = "backup";
        }
        "add" if state.view.paired && state.view.members.len() < 4 => state.add = true,
        "options" if state.view.paired => {
            if let Ok((name, enabled)) = serde_json::from_str::<(String, bool)>(&value) {
                match name.as_str() {
                    "ai" => state.view.options.ai = enabled,
                    "files" => state.view.options.files = enabled,
                    "secondary" => state.view.options.secondary = enabled,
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
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<(Value, Option<String>, Counts)> {
        let read = open_connection(&DbOpenOptions::read_only(path))?;
        let request: Value = serde_json::from_str(&value)?;
        if decide {
            decide_in(&read, &writer, &backups, &action, &request)?;
        }
        let text = if action == "text" { Some(text_in(&read, &request)?) } else { None };
        let page = request["page"].as_u64().unwrap_or(0) as u32;
        Ok((db::review(&read, page)?, text, db::counts(&read)?))
    })
    .await;
    let Ok(Ok((items, text, counts))) = result else {
        view.failed = true;
        return CommandResponse::success(view);
    };
    view.review = Some(items);
    view.text = text;
    view.counts = counts.clone();
    if decide {
        let mut state = service.state();
        state.view.counts = counts;
        state.now = true;
        drop(state);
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
) -> Result<()> {
    let generation = generation_of(read)?;
    let rewrites = action == "restore" || request["choice"] == "delete";
    if rewrites {
        ielts_db::snapshot_before(read, backups, "sync-decision")?;
    }
    let guard = writer.try_lock().map_err(|_| "busy")?;
    if action != "restore" {
        db::resolve(&guard, &generation, request)?;
        return Ok(());
    }
    let (key, revision) = copy_of(request);
    Ok(db::restore(&guard, &generation, key, revision)?)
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

/// A failed record: when, and whether it waits for something missing here.
type Failed = (Instant, bool);
struct Worker {
    writer: Arc<Mutex<Connection>>,
    backups: std::path::PathBuf,
    notify: Box<dyn Fn() + Send>,
    credentials: fn(&str) -> Result<keyring::Entry>,
    service: SyncService,
    read: Connection,
    retry: Mutex<BTreeMap<(String, String), Failed>>,
    pause: Duration,
    next_prune: Mutex<Instant>,
}
impl Worker {
    fn new(
        writer: Arc<Mutex<Connection>>,
        read: Connection,
        backups: std::path::PathBuf,
        notify: Box<dyn Fn() + Send>,
        credentials: fn(&str) -> Result<keyring::Entry>,
        service: SyncService,
    ) -> Self {
        Self {
            writer,
            backups,
            notify,
            credentials,
            service,
            read,
            retry: Mutex::default(),
            pause: RETRY_PAUSE,
            next_prune: Mutex::new(Instant::now() + PRUNE_FIRST),
        }
    }
    fn failures(&self) -> std::sync::MutexGuard<'_, BTreeMap<(String, String), Failed>> {
        self.retry.lock().unwrap_or_else(|p| p.into_inner())
    }
    fn paused(&self, key: &str, hash: &str) -> bool {
        let pause = self.pause;
        let failed = self.failures().get(&(key.to_owned(), hash.to_owned())).map(|f| f.0);
        failed.is_some_and(|at| at.elapsed() < pause)
    }
    /// Records still in their pause that wait for something missing here.
    fn waiting(&self) -> usize {
        let pause = self.pause;
        let mut failures = self.failures();
        failures.retain(|_, (at, _)| at.elapsed() < pause);
        failures.values().filter(|(_, missing)| *missing).count()
    }
    /// The learner asked to try again now.
    fn forget_failures(&self) {
        self.failures().clear()
    }
    fn remember(&self, key: &str, hash: &str, outcome: Option<db::Outcome>) {
        let id = (key.to_owned(), hash.to_owned());
        match outcome {
            Some(db::Outcome::Applied | db::Outcome::Settled) => self.failures().remove(&id),
            other => self.failures().insert(id, (Instant::now(), other.is_some())),
        };
    }
    fn recount(&self) {
        if let Ok(counts) = db::counts(&self.read) {
            self.service.state().view.counts = counts;
        }
    }
    /// Finish submissions that waited for the learner, tell open pages if
    /// anything changed (`applied` counts what a round just wrote).
    fn settle_held(&self, generation: &str, applied: usize) {
        let released = match self.writer.try_lock() {
            Ok(guard) => db::release_held(&guard, generation).unwrap_or(0),
            Err(_) => 0,
        };
        if applied + released > 0 {
            (self.notify)();
        }
        self.recount();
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
        let config: Config = serde_json::from_slice(&(self.credentials)(&id)?.get_secret()?)?;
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
        let outcome = self.write(cfg, key, hash, item, origin)?;
        self.remember(key, hash, outcome);
        Ok(outcome)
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
        self.service.state().socket = Some(socket.try_clone()?);
        let paired = self.service.state().view.paired;
        let pin = if !client && paired { "" } else { &cfg.peer };
        let (mut stream, id) = cfg.identity.connect(socket, client, pin)?;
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
        let scope = Scope::agree(self, cfg, s, client)?;
        catalog.refresh(&self.read, &cfg.generation)?;
        let visible = catalog.filtered(|k, h| scope.permits(k, h));
        let mut plan = protocol::compare(s, client, &visible)?;
        plan.trim(s, client, |key, hash| {
            self.paused(key, hash) || db::settled(&self.read, key, hash).unwrap_or(false)
        })?;
        let approved = {
            let mut state = self.service.state();
            state.view.preview = plan.preview.clone();
            state.view.token = plan.token.clone();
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
            self.service.phase("backup");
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
            for (key, hash) in &visible.index {
                if !key.starts_with("v:") || hash == db::REMOVED || !plan.shared(key) {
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
        self.service.phase("syncing");
        let mut applied = 0;
        plan.transfer(
            s,
            client,
            |key| {
                self.service.active()?;
                let tx = self.read.unchecked_transaction()?;
                db::check_binding(&tx, &cfg.generation)?;
                let Some(item)=db::export(&tx,key)? else{return Ok(None)};
                let hash=db::digest(&item)?;
                if visible.index.get(key)!=Some(&hash){return Ok(None)}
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
                    self.remember(key, hash, None);
                    None
                };
                applied += usize::from(outcome == Some(db::Outcome::Applied));
                Ok(matches!(outcome, Some(db::Outcome::Applied | db::Outcome::Settled)))
            },
        )?;
        if !exchange(s, client, &true)? {
            return Err("not committed".into());
        }
        let serial = self.watermark()?;
        if serial != cfg.watermark {
            cfg.watermark = serial;
            cfg.persist(self)?;
        }
        plan.preview.waiting = self.waiting();
        self.settle_held(&cfg.generation, applied);
        let mut state = self.service.state();
        state.view.phase = if plan.preview.waiting > 0 {
            "pending"
        } else {
            "done"
        };
        state.view.last = Some(chrono::Utc::now().timestamp_millis());
        if let Some(m) = cfg.members.iter_mut().find(|m| m.id == cfg.peer) {
            m.last = state.view.last
        }
        state.view.members = cfg.members.clone();
        state.view.preview = plan.preview;
        Ok(())
    }

    fn session(&self, mut cfg: Config) -> Result<()> {
        let mut start = Instant::now();
        let mut cursor = 0usize;
        let own = cfg.identity.id();
        let discovery = Discovery::new(&own).ok();
        let mut listeners = Vec::new();
        let mut catalog = db::Catalog::default();
        let mut network = None;
        let mut next = Instant::now();
        let mut released = Instant::now();
        let mut failures = 0usize;
        {
            let mut state = self.service.state();
            state.view.members = cfg.members.clone();
            state.view.options = cfg.options.clone();
            state.view.paired = !cfg.peer.is_empty();
            state.view.phase = if state.view.paired { "offline" } else { "pair" };
        }
        loop {
            thread::sleep(Duration::from_millis(250));
            self.service.active()?;
            db::check_binding(&self.read, &cfg.generation)?;
            self.maintain();
            if released.elapsed() > RELEASE_EVERY {
                released = Instant::now();
                self.settle_held(&cfg.generation, 0);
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
                self.service.state().view.members = cfg.members.clone();
            }
            if let Some(options) = options {
                cfg.options = options;
                cfg.persist(self)?;
                next = Instant::now();
            }
            if add {
                cfg.peer.clear();
                cfg.target = None;
                let mut state = self.service.state();
                state.confirmed.clear();
                state.approved.clear();
                state.view.paired = false;
                state.view.phase = "pair";
                state.view.code.clear();
                state.view.token.clear();
                state.view.preview = Preview::default();
                start = Instant::now();
                next = start;
            }
            if !self.service.state().view.paired && start.elapsed() > Duration::from_secs(300) {
                if !self.service.state().view.members.is_empty() {
                    cfg = self.load()?.ok_or("missing binding")?;
                    let mut state = self.service.state();
                    state.view.phase = "offline";
                    state.view.paired = true;
                    continue;
                }
                self.clear()?;
                self.service.phase("expired");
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
                self.service.state().view.addresses = listeners.iter().map(|(ip, _)| *ip).collect();
                network = Some(Instant::now());
            }
            {
                let mut state = self.service.state();
                if let Some(d) = &discovery {
                    d.poll(&own, &cfg.peer, &mut state.view.found);
                }
                if let Some(ip) = state.join.take() {
                    cfg.target = Some(ip);
                    next = Instant::now();
                    state.view.phase = "connecting";
                }
                if state.now {
                    next = Instant::now();
                    state.now = false;
                    self.forget_failures();
                }
            }
            let paired = self.service.state().view.paired;
            let incoming = listeners
                .iter()
                .find_map(|(_, l)| l.accept().ok())
                .filter(|(_, ip)| matches!(ip.ip(),std::net::IpAddr::V4(a) if a.is_private()));
            let mut dialing = false;
            let socket =
                if let Some((socket, _)) = incoming.filter(|_| paired || cfg.target.is_none()) {
                    cfg.target = None;
                    Some(socket)
                } else {
                    if Instant::now() < next {
                        continue;
                    }
                    if paired {
                        let count = cfg.members.len();
                        let i = (0..count)
                            .map(|i| (cursor + i) % count)
                            .find(|i| cfg.members[*i].target.is_some());
                        let Some(i) = i else {
                            let mut state = self.service.state();
                            if state.view.last.is_some_and(|last| {
                                chrono::Utc::now().timestamp_millis() - last > 30000
                            }) {
                                state.view.phase = "offline"
                            }
                            continue;
                        };
                        cfg.select(i);
                        cursor = (i + 1) % count;
                    }
                    let Some(mut ip) = cfg.target else { continue };
                    if failures > 0 && paired {
                        let state = self.service.state();
                        let found = &state.view.found;
                        if let Some(candidate) = found.get((failures - 1) % (found.len() + 1)) {
                            ip = *candidate;
                        }
                    }
                    dialing = true;
                    TcpStream::connect_timeout(&addr(ip).into(), Duration::from_secs(2)).ok()
                };
            let result = match socket {
                Some(s) => self.round(&mut cfg, &mut catalog, s),
                None => Err("offline".into()),
            };
            let mut state = self.service.state();
            state.socket = None;
            if result.is_err() {
                failures = failures.saturating_add(1);
                if !state.view.paired && cfg.peer.is_empty() && !state.stop {
                    if dialing {
                        cfg.target = None;
                    }
                    state.view.phase = "pair";
                } else if state.view.paired
                    && !matches!(state.view.phase, "backupFailed" | "stopping")
                {
                    state.view.phase = "offline"
                }
            } else {
                failures = 0
            }
            if dialing {
                next = Instant::now()
                    + Duration::from_secs(if state.view.paired {
                        8 / cfg.members.len().max(1) as u64
                    } else {
                        1
                    });
            }
        }
    }

    fn run(&self) {
        let mut pending = self.load();
        self.service.phase("off");
        self.recount();
        loop {
            thread::sleep(Duration::from_millis(250));
            self.maintain();
            if self.service.state().stop {
                if self.clear().is_err() {
                    continue;
                }
                *self.service.state() = Control::default();
                self.service.phase("off");
                pending = Ok(None);
            }
            if std::mem::take(&mut self.service.state().start) {
                pending = self.bind().map(Some);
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

pub fn secondary(app: &AppHandle) -> bool {
    app.state::<SyncService>().state().view.options.secondary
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
                    let backups = app.state::<AppPaths>().backups.clone();
                    let notify = Box::new(move || {
                        let _ = app.emit("device-sync-applied", ());
                    });
                    Worker::new(writer, read, backups, notify, vault, service).run()
                }
                Err(_) => service.phase("unavailable"),
            }
        });
    if worker.is_err() {
        fallback.phase("unavailable")
    }
}
