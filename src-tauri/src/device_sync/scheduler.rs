//! Each paired dial target has its own timer. Only opening TCP runs in
//! parallel. Handshakes, trust checks and SQLite commits stay on the worker.
use super::{addr, Duration, Instant, Ipv4Addr, Member, TcpStream};
use std::collections::BTreeMap;
use std::net::SocketAddrV4;
use std::sync::mpsc;

pub(super) const TICK: Duration = Duration::from_millis(120);
const IDLE: Duration = Duration::from_millis(1500);
const FOLLOW_UP: Duration = Duration::from_millis(240);
const CONNECT: Duration = Duration::from_secs(2);
const ANNOUNCEMENT_COOLDOWN: Duration = Duration::from_secs(5);

type Pending = mpsc::Receiver<Option<TcpStream>>;
struct Target {
    due: Instant,
    failures: u32,
    candidates: Vec<Ipv4Addr>,
    preferred: Option<Ipv4Addr>,
    last_announcement: Option<Instant>,
    pending: Option<Pending>,
}
impl Target {
    fn new(now: Instant) -> Self {
        Self {
            due: now,
            failures: 0,
            candidates: vec![],
            preferred: None,
            last_announcement: None,
            pending: None,
        }
    }
    fn address(&mut self, known: Ipv4Addr) -> Ipv4Addr {
        if let Some(ip) = self.preferred.take() {
            return ip;
        }
        let mut ips =
            std::iter::once(known).chain(self.candidates.iter().copied().filter(|ip| *ip != known));
        let count = ips.clone().count();
        ips.nth(self.failures as usize % count).unwrap_or(known)
    }
    fn ready(&mut self) -> Option<Option<TcpStream>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(socket) => socket,
            Err(mpsc::TryRecvError::Disconnected) => None,
            Err(mpsc::TryRecvError::Empty) => return None,
        };
        self.pending = None;
        Some(result)
    }
}

pub(super) fn connect(endpoint: SocketAddrV4) -> Pending {
    let (send, recv) = mpsc::sync_channel(1);
    tauri::async_runtime::spawn(async move {
        let socket = tokio::time::timeout(CONNECT, tokio::net::TcpStream::connect(endpoint))
            .await
            .ok()
            .and_then(Result::ok)
            .and_then(|s| s.into_std().ok());
        let _ = send.send(socket);
    });
    recv
}

#[derive(Default)]
pub(super) struct Schedule {
    targets: BTreeMap<String, Target>,
    serial: Option<i64>,
    cursor: usize,
}
impl Schedule {
    pub fn update(&mut self, members: &[Member], now: Instant) {
        self.targets
            .retain(|id, _| members.iter().any(|m| m.id == *id && m.target.is_some()));
        for m in members.iter().filter(|m| m.target.is_some()) {
            self.targets
                .entry(m.id.clone())
                .or_insert_with(|| Target::new(now));
        }
    }
    pub fn discovered(&mut self, prefix: &str, ip: Ipv4Addr, now: Instant) {
        if !ip.is_private() || prefix.len() != 16 {
            return;
        }
        for (id, t) in &mut self.targets {
            if !id.starts_with(prefix) {
                continue;
            }
            if !t.candidates.contains(&ip) {
                t.candidates.insert(0, ip);
                t.candidates.truncate(8);
            }
            // A sleeping computer often returns at its old address. An
            // announcement is a reason to try, never proof of identity.
            if t.failures == 0
                || t.last_announcement
                    .is_some_and(|last| now.saturating_duration_since(last) < ANNOUNCEMENT_COOLDOWN)
            {
                continue;
            }
            t.last_announcement = Some(now);
            t.preferred = Some(ip);
            t.due = now;
        }
    }
    pub fn changed(&mut self, serial: i64, now: Instant) -> bool {
        let changed = self.serial.replace(serial) != Some(serial);
        if changed {
            self.wake(now, false);
        }
        changed
    }
    pub fn wake(&mut self, now: Instant, force: bool) {
        for t in self.targets.values_mut() {
            // Local edits wake reachable peers without retrying every offline
            // machine on each keystroke. Manual retry and network changes do.
            if force || t.failures == 0 {
                t.due = now;
            }
        }
    }
    pub fn finish(&mut self, id: &str, now: Instant, ok: bool, more: bool) {
        let Some(t) = self.targets.get_mut(id) else {
            return;
        };
        let delay = if ok {
            t.failures = 0;
            t.preferred = None;
            t.last_announcement = None;
            if more {
                FOLLOW_UP
            } else {
                IDLE
            }
        } else {
            t.failures = t.failures.saturating_add(1);
            Duration::from_secs((1u64 << t.failures.min(5)).min(30))
        };
        t.due = now + delay;
    }
    pub fn poll(&mut self, members: &[Member], now: Instant) -> Option<(usize, Option<TcpStream>)> {
        self.poll_with(members, now, |ip| connect(addr(ip)))
    }
    pub(super) fn poll_with(
        &mut self,
        members: &[Member],
        now: Instant,
        mut dial: impl FnMut(Ipv4Addr) -> Pending,
    ) -> Option<(usize, Option<TcpStream>)> {
        for member in members {
            let (Some(known), Some(t)) = (member.target, self.targets.get_mut(&member.id)) else {
                continue;
            };
            if t.pending.is_none() && t.due <= now && known.is_private() {
                t.pending = Some(dial(t.address(known)));
            }
        }
        for offset in 0..members.len() {
            let i = (self.cursor + offset) % members.len();
            let Some(t) = self.targets.get_mut(&members[i].id) else {
                continue;
            };
            if let Some(socket) = t.ready() {
                self.cursor = (i + 1) % members.len();
                return Some((i, socket));
            }
        }
        None
    }
}
