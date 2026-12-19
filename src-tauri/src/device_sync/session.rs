//! The worker owns one session. Only TCP dialing is asynchronous. Configuration,
//! catalog access, handshakes and publishing progress stay on this thread.
use super::*;

const INVITATION: Duration = Duration::from_secs(300);
const PAIR_RETRY: Duration = Duration::from_secs(1);
const PAIR_CONNECT: Duration = Duration::from_secs(2);
const ADDRESS_REFRESH: Duration = Duration::from_secs(5);
const WAKE_AFTER: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    Stop,
    Restart,
    Poll { paired: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RoundResult {
    Done,
    Busy,
    Failed,
}

impl From<Result<()>> for RoundResult {
    fn from(result: Result<()>) -> Self {
        match result {
            Ok(()) => Self::Done,
            Err(e) if e.downcast_ref::<WriterLockError>() == Some(&WriterLockError::Busy) => Self::Busy,
            Err(_) => Self::Failed,
        }
    }
}

struct ConnectionAttempt {
    dialing: bool,
    socket: Option<TcpStream>,
}

pub(super) struct Session<'a> {
    worker: &'a Worker,
    cfg: Config,
    own: String,
    catalog: db::Catalog,
    schedule: Schedule,
    listeners: Vec<(Ipv4Addr, TcpListener)>,
    last_network: Option<Instant>,
    last_release: Instant,
    invitation_start: Instant,
    next_pair: Instant,
    prefer_incoming: bool,
}

impl<'a> Session<'a> {
    pub(super) fn new(worker: &'a Worker, cfg: Config) -> Self {
        let now = Instant::now();
        let own = cfg.identity.id();
        worker.deliveries.borrow_mut().clear();
        worker.cache.replace(members::Cache::default());
        {
            let mut state = worker.service.state();
            state.view.local_id = own.clone();
            state.view.members = cfg.members.clone();
            state.view.options = cfg.options.clone();
            state.view.paired = !cfg.peer.is_empty();
            state.view.phase = if state.view.paired { "offline" } else { "pair" };
        }
        Self {
            worker, cfg, own,
            catalog: db::Catalog::default(),
            schedule: Schedule::default(),
            listeners: Vec::new(),
            last_network: None,
            last_release: now,
            invitation_start: now,
            next_pair: now,
            prefer_incoming: true,
        }
    }

    pub(super) fn run(mut self) -> Result<()> {
        let discovery = Discovery::new(&self.own).ok();
        loop {
            thread::sleep(scheduler::TICK);
            self.maintain()?;
            let paired = match self.configure()? {
                Next::Stop => return Ok(()),
                Next::Restart => continue,
                Next::Poll { paired } => paired,
            };
            self.refresh_listeners()?;
            let now = Instant::now();
            self.poll_controls(paired, now, discovery.as_ref())?;
            let Some(attempt) = self.choose_connection(paired, now) else { continue };
            let result = match attempt.socket {
                Some(socket) => self.worker.round(&mut self.cfg, &mut self.catalog, socket).into(),
                None => RoundResult::Failed,
            };
            self.finish_round(attempt.dialing, result, Instant::now());
        }
    }

    fn maintain(&mut self) -> Result<()> {
        self.worker.service.active()?;
        db::check_binding(&self.worker.read, &self.cfg.generation)?;
        self.worker.maintain();
        if self.last_release.elapsed() > RELEASE_EVERY {
            self.last_release = Instant::now();
            self.worker.settle_held(&self.cfg.generation, 0)?;
        }
        Ok(())
    }

    pub(super) fn configure(&mut self) -> Result<Next> {
        // Take all three requests together. Credential I/O must happen after
        // releasing the control lock so the UI can pause or stop immediately.
        let (add, revoke, options) = {
            let mut state = self.worker.service.state();
            (std::mem::take(&mut state.add), state.revoke.take(), state.options.take())
        };
        if let Some(id) = revoke {
            if !self.revoke(&id)? {
                return Ok(Next::Stop);
            }
        }
        if let Some(options) = options {
            self.cfg.options = options;
            self.cfg.persist(self.worker)?;
            self.worker.service.persisted_options(&self.cfg.options);
            self.schedule.wake(Instant::now(), true);
        }
        if add {
            self.invite();
        }
        let (paired, cancel, has_members) = {
            let state = self.worker.service.state();
            (state.view.paired, state.cancel, !state.view.members.is_empty())
        };
        if !paired && (cancel || self.invitation_start.elapsed() > INVITATION) {
            return self.close_invitation(cancel, has_members);
        }
        Ok(Next::Poll { paired })
    }

    fn revoke(&mut self, id: &str) -> Result<bool> {
        self.cfg.members.retain(|m| m.id != id);
        if self.cfg.members.is_empty() {
            self.worker.service.state().stop = true;
            return Ok(false);
        }
        self.cfg.select(0);
        self.cfg.persist(self.worker)?;
        self.worker.deliveries.borrow_mut().remove(id);
        let mut state = self.worker.service.state();
        state.view.peers.remove(id);
        state.view.names.retain(&self.worker.names_dir, &self.cfg.members);
        state.view.members = self.cfg.members.clone();
        state.view.summarize();
        Ok(true)
    }

    fn invite(&mut self) {
        self.cfg.peer.clear();
        self.cfg.target = None;
        let mut state = self.worker.service.state();
        state.reset_invitation();
        state.view.paired = false;
        state.view.phase = "pair";
        self.invitation_start = Instant::now();
        self.next_pair = self.invitation_start;
        self.schedule = Schedule::default();
    }

    fn close_invitation(&mut self, cancel: bool, has_members: bool) -> Result<Next> {
        if has_members {
            // Restore only committed membership. A preview has no authority.
            self.cfg = self.worker.load()?.ok_or("missing binding")?;
            let mut state = self.worker.service.state();
            state.reset_invitation();
            state.view.members = self.cfg.members.clone();
            state.view.phase = "offline";
            state.view.paired = true;
            return Ok(Next::Restart);
        }
        self.worker.clear()?;
        let mut state = self.worker.service.state();
        state.reset_invitation();
        state.view.local_id.clear();
        state.view.addresses.clear();
        state.view.found.clear();
        state.view.phase = if cancel { "off" } else { "expired" };
        Ok(Next::Stop)
    }

    fn refresh_listeners(&mut self) -> Result<()> {
        if self.last_network.is_some_and(|t| t.elapsed() <= ADDRESS_REFRESH) {
            return Ok(());
        }
        let ips = addresses();
        self.listeners.retain(|(ip, _)| ips.contains(ip));
        for ip in ips {
            if self.listeners.iter().any(|(a, _)| *a == ip) {
                continue;
            }
            let Ok(listener) = TcpListener::bind(addr(ip)) else { continue };
            listener.set_nonblocking(true)?;
            self.listeners.push((ip, listener));
        }
        let current = self.listeners.iter().map(|(ip, _)| *ip).collect::<Vec<_>>();
        let mut state = self.worker.service.state();
        let resumed = self.last_network.is_some_and(|t| t.elapsed() > WAKE_AFTER);
        if state.view.addresses != current || resumed {
            self.schedule.wake(Instant::now(), true);
            state.view.addresses = current;
        }
        self.last_network = Some(Instant::now());
        Ok(())
    }

    fn poll_controls(&mut self, paired: bool, now: Instant, discovery: Option<&Discovery>) -> Result<()> {
        if paired {
            self.schedule.update(&self.cfg.members, now);
            if self.schedule.changed(self.worker.watermark()?, now) {
                self.worker.recount();
            }
        }
        let mut state = self.worker.service.state();
        state.view.expire_contacts(chrono::Utc::now().timestamp_millis());
        if let Some(d) = discovery {
            d.poll(&self.own, |prefix, ip| {
                self.schedule.discovered(prefix, ip, now);
                let found = &mut state.view.found;
                if !found.contains(&ip) && found.len() < 16 {
                    found.push(ip);
                }
            });
        }
        if let Some(ip) = state.join.take() {
            self.cfg.target = Some(ip);
            self.next_pair = now;
            state.view.phase = "connecting";
        }
        if std::mem::take(&mut state.now) {
            self.next_pair = now;
            self.schedule.wake(now, true);
            self.worker.forget_failures();
        }
        Ok(())
    }

    // Alternate inbound and outbound. Only accept a socket when we can use it.
    fn choose_connection(&mut self, paired: bool, now: Instant) -> Option<ConnectionAttempt> {
        let can_accept = paired || self.cfg.target.is_none();
        if !can_accept {
            return self.dial(paired, now);
        }
        if self.prefer_incoming {
            self.accept().or_else(|| self.dial(paired, now))
        } else {
            self.dial(paired, now).or_else(|| self.accept())
        }
    }

    fn accept(&mut self) -> Option<ConnectionAttempt> {
        let (socket, peer) = self.listeners.iter().find_map(|(_, listener)| listener.accept().ok())?;
        if !matches!(peer.ip(), std::net::IpAddr::V4(ip) if ip.is_private()) {
            return None;
        }
        self.cfg.target = None;
        Some(ConnectionAttempt { dialing: false, socket: Some(socket) })
    }

    fn dial(&mut self, paired: bool, now: Instant) -> Option<ConnectionAttempt> {
        let socket = if paired {
            let (index, socket) = self.schedule.poll(&self.cfg.members, now)?;
            self.cfg.select(index);
            socket
        } else {
            if now < self.next_pair {
                return None;
            }
            TcpStream::connect_timeout(&addr(self.cfg.target?).into(), PAIR_CONNECT).ok()
        };
        Some(ConnectionAttempt { dialing: true, socket })
    }

    pub(super) fn finish_round(&mut self, dialing: bool, result: RoundResult, now: Instant) {
        self.prefer_incoming = dialing;
        let mut state = self.worker.service.state();
        state.socket = None;
        if state.stop || state.cancel {
            return;
        }
        // A successful invitation can have become paired during the round.
        let view = &mut state.view;
        if dialing && view.paired {
            let follow_up = result == RoundResult::Busy || view.preview.incoming + view.preview.outgoing > 0;
            self.schedule.finish(&self.cfg.peer, now, result != RoundResult::Failed, follow_up);
        } else if dialing {
            self.next_pair = now + PAIR_RETRY;
        }
        if result == RoundResult::Done || (result == RoundResult::Busy && view.paired) {
            return;
        }
        if !view.paired && self.cfg.peer.is_empty() {
            if dialing {
                self.cfg.target = None;
            }
            view.phase = "pair";
        } else if view.paired && (dialing || view.phase == "syncing") {
            view.offline(&self.cfg.peer);
        }
    }
}
