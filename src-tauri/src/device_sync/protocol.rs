use super::{
    wire::{exchange, recv, send, Channel},
    Result,
};
use ielts_db::device_sync::{self as db, Index, REMOVED};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Clone, Serialize, Deserialize, Debug)]
pub struct Preview {
    pub incoming: usize,
    pub outgoing: usize,
    pub same: usize,
    pub conflicts: usize,
    pub skipped: usize,
    pub pending: Vec<String>,
}

type Buckets = BTreeMap<u8, Index>;
pub struct Plan {
    pub token: String,
    pub preview: Preview,
    incoming: Index,
    outgoing: Index,
}
fn buckets(index: &Index) -> Buckets {
    use sha2::{Digest, Sha256};
    let mut result = Buckets::new();
    for (key, value) in index {
        let bucket = Sha256::digest(key.as_bytes())[0];
        result
            .entry(bucket)
            .or_default()
            .insert(key.clone(), value.clone());
    }
    result
}
pub fn compare(s: &mut dyn Channel, client: bool, catalog: &db::Catalog) -> Result<Plan> {
    let local = buckets(&catalog.index);
    let hashes = local
        .iter()
        .map(|(k, v)| Ok((*k, db::digest(v)?)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    let (other, skipped) = exchange(s, client, &(hashes.clone(), catalog.skipped))?;
    let token = if client {
        db::digest(&(&hashes, &other))?
    } else {
        db::digest(&(&other, &hashes))?
    };
    let mut plan = Plan {
        token,
        preview: Preview {
            skipped: skipped.saturating_add(catalog.skipped),
            ..Default::default()
        },
        incoming: Index::new(),
        outgoing: Index::new(),
    };
    for n in 0..=255u8 {
        if hashes.get(&n) == other.get(&n) {
            if let Some(items) = local.get(&n) {
                plan.preview.same += items.values().filter(|v| *v != REMOVED).count();
            }
            continue;
        }
        let own = local.get(&n).cloned().unwrap_or_default();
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
                    if key.starts_with("a:") {
                        plan.preview.hold(key)
                    }
                    plan.incoming.insert(key.clone(), hash.clone());
                    plan.outgoing.insert(key.clone(), h.clone());
                }
                Some(_) => plan.preview.hold(key),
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
    plan.preview.incoming = plan.incoming.len();
    plan.preview.outgoing = plan.outgoing.len();
    Ok(plan)
}
impl Preview {
    fn hold(&mut self, key: &str) {
        self.conflicts += 1;
        if self.pending.len() < 8 {
            self.pending.push(key.chars().take(100).collect())
        }
    }
}
impl Plan {
    pub fn shared(&self, k: &str) -> bool {
        !self.incoming.contains_key(k) && !self.outgoing.contains_key(k)
    }
    // Stop-and-wait per aggregate. A lost reply is harmless: the next manifest
    // compares committed digests, never a speculative sender cursor.
    pub fn transfer<Record: Serialize + serde::de::DeserializeOwned>(
        &mut self,
        s: &mut dyn Channel,
        client: bool,
        mut get: impl FnMut(&str) -> Result<Option<Record>>,
        mut put: impl FnMut(&str, &str, &Record) -> Result<bool>,
    ) -> Result<()> {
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
                let ok = if sending {
                    let item = get(key)?;
                    let data = serde_json::to_vec(&item)?;
                    if data.len() > 16 * 1024 * 1024 {
                        send(s, &Option::<Record>::None)?
                    } else {
                        send(s, &item)?
                    }
                    recv::<bool>(s)?
                } else {
                    let item = recv::<Option<Record>>(s)?;
                    let ok = match item {
                        Some(record) => put(key, hash, &record)?,
                        None => false,
                    };
                    send(s, &ok)?;
                    ok
                };
                if !ok && !self.preview.pending.iter().any(|p| p == key) {
                    self.preview.hold(key)
                }
            }
        }
        Ok(())
    }
}
