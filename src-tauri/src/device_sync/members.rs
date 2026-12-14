//! A signer is learned only over a directly verified TLS connection.
//! A relay must present the original signature to a peer that knows that signer.
use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize, Default)]
pub(super) struct Member {
    pub id: String,
    pub target: Option<Ipv4Addr>,
    pub signer: String,
    #[serde(skip_deserializing, default)]
    pub last: Option<i64>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Options {
    pub ai: bool,
    pub files: bool,
    pub secondary: bool,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Signed {
    pub item: db::Record,
    pub signer: String,
    pub proof: String,
}
fn message(k: &str, h: &str) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&("evo-sync-v2", k, h))?)
}
impl Signed {
    pub fn verify(&self, cfg: &Config, k: &str, h: &str) -> Result<()> {
        if !cfg.members.iter().any(|m| m.signer == self.signer) {
            return Err("unknown origin".into());
        }
        UnparsedPublicKey::new(&ED25519, hex::decode(&self.signer)?)
            .verify(&message(k, h)?, &hex::decode(&self.proof)?)
            .map_err(|_| "invalid signature")?;
        Ok(())
    }
}
type Origins = BTreeMap<String, (String, String, String)>;
pub(super) struct Scope {
    ai: bool,
    files: bool,
    images: std::collections::BTreeSet<String>,
    allowed: Vec<String>,
    origins: Origins,
    key: Ed25519KeyPair,
}
impl Scope {
    pub fn agree(
        w: &Worker,
        cfg: &mut Config,
        s: &mut dyn wire::Channel,
        client: bool,
    ) -> Result<Self> {
        let key = cfg.identity.signer()?;
        let public = hex::encode(key.public_key());
        let other = exchange(s, client, &public)?;
        if hex::decode(&other)?.len() != 32 || other == public {
            return Err("invalid signer".into());
        }
        if let Some(m) = cfg.members.iter().find(|m| m.id == cfg.peer) {
            if m.signer != other {
                return Err("identity changed".into());
            }
        } else {
            if cfg.members.len() >= 4 || cfg.members.iter().any(|m| m.signer == other) {
                return Err("member limit".into());
            }
            cfg.members.push(Member {
                id: cfg.peer.clone(),
                signer: other.clone(),
                target: cfg.target,
                last: None,
            });
        }
        let trusted = cfg
            .members
            .iter()
            .map(|m| m.signer.clone())
            .collect::<Vec<_>>();
        let (version, ai, files, mut allowed) = exchange(
            s,
            client,
            &(wire::PROTOCOL, cfg.options.ai, cfg.options.files, trusted.clone()),
        )?;
        if version != wire::PROTOCOL {
            return Err("protocol".into());
        }
        // Cache only direct TLS declarations. A peer dropping a destination
        // revokes onward transfer on its next connection to this relay.
        if allowed.len() > 4 || allowed.iter().any(|s| s.len() != 64) {
            return Err("invalid recipients".into());
        }
        allowed.sort();
        allowed.dedup();
        let recipients = serde_json::to_string(&allowed)?;
        let last: Option<String> = w
            .read
            .query_row(
                "SELECT recipients FROM sync_grants WHERE signer=?1",
                [&other],
                |r| r.get(0),
            )
            .optional()?;
        if last.as_ref() != Some(&recipients) {
            let guard = w.writer.try_lock().map_err(|_| "busy")?;
            db::check_binding(&guard, &cfg.generation)?;
            guard.execute("INSERT INTO sync_grants VALUES(?1,?2) ON CONFLICT(signer) DO UPDATE SET recipients=excluded.recipients",[&other,&recipients])?;
        }
        let mut mutual = vec![other.clone()];
        for signer in allowed.iter().filter(|a| trusted.contains(a)) {
            let grant:bool=w.read.query_row("SELECT EXISTS(SELECT 1 FROM sync_grants g,json_each(g.recipients) r WHERE g.signer=?1 AND r.value=?2)",[signer,&other],|r|r.get(0))?;
            if grant {
                mutual.push(signer.clone())
            }
        }
        allowed = mutual;
        let mut images = std::collections::BTreeSet::new();
        if !files || !cfg.options.files {
            let mut q = w
                .read
                .prepare("SELECT id FROM attempts WHERE chart_image_snapshot IS NOT NULL")?;
            for id in q.query_map([], |r| r.get::<_, String>(0))? {
                let id = id?;
                images.insert(format!("a:{id}"));
                images.insert(format!("v:draft:{id}"));
            }
        }
        let mut q = w
            .read
            .prepare("SELECT object_key,revision,signer,signature FROM sync_origins")?;
        let origins = q
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self {
            ai: ai && cfg.options.ai,
            files: files && cfg.options.files,
            images,
            allowed,
            origins,
            key,
        })
    }
    pub fn permits(&self, k: &str, h: &str) -> bool {
        (self.ai || !db::sensitive(k))
            && (self.files || (!db::attachment(k) && !self.images.contains(k)))
            && self
                .origins
                .get(k)
                .is_none_or(|(revision, signer, _)| revision != h || self.allowed.contains(signer))
    }
    pub fn accepts(&self, item: &db::Record) -> bool {
        self.files
            || match item {
                db::Record::Attempt { attempt, .. } => {
                    attempt.get(22).is_some_and(serde_json::Value::is_null)
                }
                db::Record::Document { body, .. } => body["chart_image_snapshot"].is_null(),
                _ => true,
            }
    }
    pub fn envelope(&self, k: &str, item: db::Record) -> Result<Signed> {
        let h = db::digest(&item)?;
        if !self.permits(k, &h) || !self.accepts(&item) {
            return Err("denied".into());
        }
        if let Some((_, signer, proof)) = self.origins.get(k).filter(|(r, _, _)| *r == h) {
            return Ok(Signed {
                item,
                signer: signer.clone(),
                proof: proof.clone(),
            });
        }
        Ok(Signed {
            item,
            signer: hex::encode(self.key.public_key()),
            proof: hex::encode(self.key.sign(&message(k, &h)?)),
        })
    }
}
impl Config {
    pub fn select(&mut self, i: usize) {
        self.peer = self.members[i].id.clone();
        self.target = self.members[i].target;
    }
    pub fn persist(&self, w: &Worker) -> Result<()> {
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() > 2560 {
            return Err("credential size".into());
        }
        (w.credentials)(&self.generation)?.set_secret(&bytes)?;
        Ok(())
    }
}
