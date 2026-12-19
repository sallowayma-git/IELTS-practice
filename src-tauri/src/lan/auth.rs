//! Pairing and the single tablet session.
//!
//! One `Auth` owns the 6-digit code, the QR token, the failed-attempt budget
//! and the session. All secrets come from the OS RNG and are compared in
//! constant time. Nothing here touches the network or the clock directly.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

use super::hub::Hub;

/// Wrong guesses allowed in total before pairing locks.
pub(crate) const MAX_WRONG: u8 = 5;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the OS random source is available");
    bytes
}

pub(crate) fn new_token() -> String {
    random_bytes::<32>().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Uniform 6 digits: values past the last whole multiple of 10^6 are redrawn.
fn new_code() -> String {
    const LIMIT: u32 = 4_294_000_000;
    loop {
        let value = u32::from_le_bytes(random_bytes::<4>());
        if value < LIMIT {
            return format!("{:06}", value % 1_000_000);
        }
    }
}

/// Compare without an early exit; a length mismatch still scans the longer side.
pub(crate) fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

pub(crate) struct Session {
    pub token: String,
    pub device: String,
    pub connected_at: String,
    pub hub: Arc<Hub>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PairError {
    Invalid,
    Locked,
    Busy,
}

#[derive(Debug)]
pub(crate) struct PairRequest {
    pub id: String,
    pub approval: oneshot::Receiver<()>,
}

enum Access {
    Idle,
    Waiting { id: String, reply: Option<oneshot::Sender<()>> },
    Connected(Arc<Session>),
}

pub(crate) struct Auth {
    code: String,
    token: String,
    wrong: u8,
    locked_until: Option<Instant>,
    timer_armed: bool,
    cooldown: Duration,
    access: Access,
}

impl Auth {
    pub fn new(cooldown: Duration) -> Self {
        Self {
            code: new_code(),
            token: new_token(),
            wrong: 0,
            locked_until: None,
            timer_armed: false,
            cooldown,
            access: Access::Idle,
        }
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn session(&self) -> Option<&Arc<Session>> {
        match &self.access {
            Access::Connected(session) => Some(session),
            _ => None,
        }
    }

    pub fn pending_id(&self) -> Option<&str> {
        match &self.access {
            Access::Waiting { id, .. } => Some(id),
            _ => None,
        }
    }

    fn rotate(&mut self) {
        self.code = new_code();
        self.token = new_token();
        self.wrong = 0;
        self.locked_until = None;
        self.timer_armed = false;
    }

    /// Rotate once the cooldown has passed. True when it did.
    pub fn unlock_if_due(&mut self, now: Instant) -> bool {
        let due = self.locked_until.is_some_and(|until| now >= until);
        if due {
            self.rotate();
        }
        due
    }

    /// The delay after which the caller must call `unlock_if_due`, once per lock.
    pub fn take_unlock_delay(&mut self, now: Instant) -> Option<Duration> {
        let until = self.locked_until?;
        if self.timer_armed {
            return None;
        }
        self.timer_armed = true;
        Some(until.saturating_duration_since(now))
    }

    /// A valid secret reserves the slot, but grants no access to the tablet.
    pub fn pair(&mut self, secret: &str, now: Instant) -> Result<PairRequest, PairError> {
        if !matches!(self.access, Access::Idle) {
            return Err(PairError::Busy);
        }
        self.unlock_if_due(now);
        if self.locked_until.is_some() {
            return Err(PairError::Locked);
        }
        // Both comparisons always run: which one matched must not leak.
        let by_code = constant_time_eq(secret, &self.code);
        let by_token = constant_time_eq(secret, &self.token);
        if !(by_code | by_token) {
            return Err(self.wrong_guess(now));
        }
        let (reply, approval) = oneshot::channel();
        let id = new_token();
        self.access = Access::Waiting { id: id.clone(), reply: Some(reply) };
        self.rotate();
        Ok(PairRequest { id, approval })
    }

    /// A late decision must never approve or cancel a different request.
    pub fn resolve_pair(&mut self, request_id: &str, approved: bool) {
        let Access::Waiting { id, reply } = &mut self.access else { return };
        if id.as_str() != request_id {
            return;
        }
        if approved {
            let Some(reply) = reply.take() else { return };
            if reply.send(()).is_ok() {
                return;
            }
        }
        self.access = Access::Idle;
    }

    /// Only the original HTTP request can collect an approval. Revoking
    /// between the desktop reply and this step also cancels the handover.
    pub fn finish_pair(&mut self, request_id: &str, device: &str) -> Option<String> {
        if !matches!(&self.access, Access::Waiting { id, reply: None } if id == request_id) {
            return None;
        }
        let session = Arc::new(Session {
            token: new_token(),
            device: device.to_owned(),
            connected_at: chrono::Utc::now().to_rfc3339(),
            hub: Arc::new(Hub::new()),
        });
        let cookie = session.token.clone();
        self.access = Access::Connected(session);
        Some(cookie)
    }

    fn wrong_guess(&mut self, now: Instant) -> PairError {
        self.wrong += 1;
        if self.wrong >= MAX_WRONG {
            self.locked_until = Some(now + self.cooldown);
            return PairError::Locked;
        }
        PairError::Invalid
    }

    /// The session behind a cookie value, if it is the live one.
    pub fn authorize(&self, cookie: &str) -> Option<Arc<Session>> {
        let session = self.session()?;
        constant_time_eq(cookie, &session.token).then(|| Arc::clone(session))
    }

    /// Take control back: revoke the tablet and hand out fresh secrets.
    pub fn revoke(&mut self) -> Option<Arc<Session>> {
        let previous = std::mem::replace(&mut self.access, Access::Idle);
        self.rotate();
        match previous {
            Access::Connected(session) => Some(session),
            _ => None,
        }
    }
}
