//! Server-to-tablet message queue behind the SSE stream.
//!
//! Every message gets an increasing id and stays in a bounded replay buffer,
//! so a stream that dropped (iPad Safari does this on every nap) resumes from
//! `Last-Event-ID`. One live stream at a time: attaching replaces the old one.

use std::collections::VecDeque;
use std::sync::Mutex;

use tokio::sync::mpsc;

use super::auth::lock;

const REPLAY: usize = 4096;
/// Smaller than REPLAY: a stream that falls this far behind is cut and resumes from the buffer.
const LIVE: usize = 256;

pub(crate) type Frame = (u64, String);

pub(crate) struct Hub {
    inner: Mutex<Inner>,
}

struct Inner {
    last_id: u64,
    replay: VecDeque<Frame>,
    live: Option<mpsc::Sender<Frame>>,
    closed: bool,
}

impl Hub {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner { last_id: 0, replay: VecDeque::new(), live: None, closed: false }),
        }
    }

    /// Queue one JSON message. A closed hub drops it.
    pub fn push(&self, data: String) {
        let mut inner = lock(&self.inner);
        if !inner.closed {
            inner.append(data);
        }
    }

    /// Start (or take over) the live stream; frames after `after` come back first.
    pub fn attach(&self, after: Option<u64>) -> Option<(Vec<Frame>, mpsc::Receiver<Frame>)> {
        let mut inner = lock(&self.inner);
        if inner.closed {
            return None;
        }
        let (tx, rx) = mpsc::channel(LIVE);
        let after = after.unwrap_or(0);
        let missed = inner.replay.iter().filter(|(id, _)| *id > after).cloned().collect();
        inner.live = Some(tx);
        Some((missed, rx))
    }

    pub fn online(&self) -> bool {
        lock(&self.inner).live.as_ref().is_some_and(|tx| !tx.is_closed())
    }

    /// Tell the tablet it was revoked, then end its stream and forget everything.
    pub fn close(&self) {
        let mut inner = lock(&self.inner);
        if inner.closed {
            return;
        }
        inner.append(r#"{"type":"revoked"}"#.to_owned());
        inner.closed = true;
        inner.live = None;
        inner.replay.clear();
    }
}

impl Inner {
    fn append(&mut self, data: String) {
        self.last_id += 1;
        let frame = (self.last_id, data);
        if self.replay.len() == REPLAY {
            self.replay.pop_front();
        }
        self.replay.push_back(frame.clone());
        if self.live.as_ref().is_some_and(|tx| tx.try_send(frame).is_err()) {
            self.live = None;
        }
    }
}
