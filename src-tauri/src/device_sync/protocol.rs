use super::{
    wire::{exchange, recv, send, Channel},
    Result,
};
use ielts_db::device_sync::{self as db, Index, REMOVED};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Clone, Serialize, Deserialize, Debug)]
pub struct Preview {
    pub incoming: usize,
    pub outgoing: usize,
    pub same: usize,
    pub skipped: usize,
    /// Records here that wait for something this machine lacks (an asset package).
    pub waiting: usize,
    #[serde(default)]
    pub invalid: usize,
    #[serde(default)]
    pub unconfirmed: usize,
}

pub(super) type Buckets = BTreeMap<u8, Index>;

/// Unchanged peers exchange just these digests. No payloads or complete
/// per-device indexes are held between rounds.
pub(super) struct Summary {
    root: String,
    hashes: BTreeMap<u8, String>,
    same: BTreeMap<u8, usize>,
    skipped: usize,
}
impl Summary {
    pub fn new(buckets: &Buckets, skipped: usize) -> Result<Self> {
        let mut hashes = BTreeMap::new();
        let mut same = BTreeMap::new();
        for (&id, index) in buckets {
            hashes.insert(id, db::digest(index)?);
            same.insert(id, index.values().filter(|h| *h != REMOVED).count());
        }
        Ok(Self { root: db::digest(&hashes)?, hashes, same, skipped })
    }
}
#[derive(Default)]
pub struct Transfer {
    pub unconfirmed: Index,
    pub sent: usize,
    pub received: usize,
    pub changed: bool,
}
#[derive(Default)]
pub struct Plan {
    pub token: String,
    pub preview: Preview,
    incoming: Index,
    outgoing: Index,
    dropped: BTreeSet<String>,
}
pub(super) fn buckets(index: &Index, permits: impl Fn(&str, &str) -> bool) -> Buckets {
    use sha2::{Digest, Sha256};
    let mut result = Buckets::new();
    for (key, value) in index.iter().filter(|(k, h)| permits(k, h)) {
        let bucket = Sha256::digest(key.as_bytes())[0];
        result
            .entry(bucket)
            .or_default()
            .insert(key.clone(), value.clone());
    }
    result
}
#[cfg(test)]
pub fn compare(s: &mut dyn Channel, client: bool, catalog: &db::Catalog, version: u32) -> Result<Plan> {
    let local = buckets(&catalog.index, |_, _| true);
    let info = Summary::new(&local, catalog.skipped)?;
    compare_summary(s, client, version, &info, || local)
}

pub(super) fn compare_summary(
    s: &mut dyn Channel,
    client: bool,
    version: u32,
    summary: &Summary,
    build: impl FnOnce() -> Buckets,
) -> Result<Plan> {
    // Equal authorized catalogs need one digest per direction, even with
    // all 256 buckets populated. On a miss use the existing bucket exchange.
    if version >= super::wire::COMPACT {
        let (root, skipped) = exchange(s, client, &(summary.root.clone(), summary.skipped))?;
        if root == summary.root {
            return Ok(Plan {
                token: root,
                preview: Preview {
                    same: summary.same.values().sum(),
                    skipped: skipped.saturating_add(summary.skipped),
                    ..Default::default()
                },
                ..Default::default()
            });
        }
    }
    let hashes = &summary.hashes;
    let (other, skipped) = exchange(s, client, &(hashes.clone(), summary.skipped))?;
    let token = if client {
        db::digest(&(hashes, &other))?
    } else {
        db::digest(&(&other, hashes))?
    };
    let mut local = if hashes == &other { Buckets::new() } else { build() };
    let mut plan = Plan {
        token,
        preview: Preview {
            skipped: skipped.saturating_add(summary.skipped),
            ..Default::default()
        },
        ..Default::default()
    };
    for n in 0..=255u8 {
        if hashes.get(&n) == other.get(&n) {
            plan.preview.same += summary.same.get(&n).copied().unwrap_or_default();
            continue;
        }
        let own = local.remove(&n).unwrap_or_default();
        let remote = exchange(s, client, &own)?;
        if (!remote.is_empty())
            .then(|| db::digest(&remote))
            .transpose()?
            .as_ref()
            != other.get(&n)
        {
            return Err("index mismatch".into());
        }
        for (key, hash) in &remote {
            match own.get(key) {
                Some(h) if h == hash => {
                    plan.preview.same += usize::from(hash != REMOVED);
                }
                Some(h)
                    if (key.starts_with("v:") || key.starts_with("a:"))
                        && h != REMOVED
                        && hash != REMOVED =>
                {
                    plan.incoming.insert(key.clone(), hash.clone());
                    plan.outgoing.insert(key.clone(), h.clone());
                }
                // Removed on one side: deletions stay where they happened.
                Some(_) => (),
                None if hash != REMOVED => {
                    plan.incoming.insert(key.clone(), hash.clone());
                }
                None => (),
            }
        }
        for (key, hash) in own {
            if hash != REMOVED && !remote.contains_key(&key) {
                plan.outgoing.insert(key, hash);
            }
        }
    }
    plan.tally();
    Ok(plan)
}
impl Plan {
    pub fn still_incoming(&self, key: &str, hash: &str) -> bool {
        self.incoming.get(key).is_some_and(|h| h == hash)
    }
    pub fn still_outgoing(&self, key: &str, hash: &str) -> bool {
        self.outgoing.get(key).is_some_and(|h| h == hash)
    }
    fn tally(&mut self) {
        self.preview.incoming = self.incoming.len();
        self.preview.outgoing = self.outgoing.len();
    }
    /// Both sides name the planned incoming records they do not need (already
    /// settled here, or paused after a failure). Neither side sends those.
    pub fn trim(
        &mut self,
        s: &mut dyn Channel,
        client: bool,
        unneeded: impl Fn(&str, &str) -> bool,
    ) -> Result<()> {
        let mine: Vec<String> = self
            .incoming
            .iter()
            .filter(|(k, h)| unneeded(k, h))
            .map(|(k, _)| k.clone())
            .collect();
        let theirs: Vec<String> = exchange(s, client, &mine)?;
        for key in mine {
            self.incoming.remove(&key);
            self.dropped.insert(key);
        }
        for key in theirs {
            if self.outgoing.remove(&key).is_some() {
                self.dropped.insert(key);
            }
        }
        self.tally();
        Ok(())
    }
    pub fn shared(&self, k: &str) -> bool {
        !self.incoming.contains_key(k) && !self.outgoing.contains_key(k) && !self.dropped.contains(k)
    }
    // Stop-and-wait per aggregate. A lost reply is harmless: the next manifest
    // compares committed digests, never a speculative sender cursor.
    pub fn transfer<Record: Serialize + serde::de::DeserializeOwned>(
        &self,
        s: &mut dyn Channel,
        client: bool,
        mut get: impl FnMut(&str) -> Result<Option<Record>>,
        mut put: impl FnMut(&str, &str, &Record) -> Result<bool>,
    ) -> Result<Transfer> {
        let mut report = Transfer::default();
        for sending in [client, !client] {
            let items = if sending {
                &self.outgoing
            } else {
                &self.incoming
            };
            let mut ordered = items.iter().collect::<Vec<_>>();
            ordered.sort_by_key(|(k, _)| match k.split(':').nth(1).unwrap_or_default() {
                "essay" | "list" | "word" | "plan" => 0,
                "draft" | "suite" => 2,
                "mark" | "feedback" | "endless" | "task" => 3,
                _ => 1,
            });
            for (key, hash) in ordered {
                if sending {
                    let item = get(key)?;
                    let data = serde_json::to_vec(&item)?;
                    if data.len() > 16 * 1024 * 1024 {
                        send(s, &Option::<Record>::None)?
                    } else {
                        send(s, &item)?
                    }
                    let accepted = recv::<bool>(s)?;
                    if accepted {
                        report.sent += 1;
                    } else if item.is_none() {
                        report.changed = true;
                    } else {
                        report.unconfirmed.insert(key.clone(), hash.clone());
                    }
                } else {
                    let ok = match recv::<Option<Record>>(s)? {
                        Some(record) => put(key, hash, &record)?,
                        None => {
                            report.changed = true;
                            false
                        }
                    };
                    report.received += usize::from(ok);
                    send(s, &ok)?;
                }
            }
        }
        Ok(report)
    }
}
