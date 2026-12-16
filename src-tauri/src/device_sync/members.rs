//! A signer is learned only over a directly verified TLS connection.
//! A relay must present the original signature to a peer that knows that signer.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use std::collections::BTreeMap;

pub(super) const MAX_MEMBERS: usize = 6;
// Limit the old wire format to its original forwarding allowance.
fn relay_recipients(version: u32) -> usize {
    if version == wire::LEGACY { 4 } else { MAX_MEMBERS - 1 }
}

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
struct Access {
    images: std::collections::BTreeSet<String>,
    origins: Origins,
}
#[derive(Clone, PartialEq, Eq)]
struct Permissions {
    ai: bool,
    files: bool,
    allowed: Vec<String>,
}
pub(super) struct Scope {
    version: u32,
    policy: Permissions,
    access: Arc<Access>,
    key: Ed25519KeyPair,
}
#[derive(Default)]
pub(super) struct Cache {
    epoch: Option<(i64, Option<i64>)>,
    access: Option<Arc<Access>>,
    summaries: BTreeMap<String, (Permissions, Arc<protocol::Summary>)>,
}
impl Cache {
    pub fn refresh(&mut self, c: &Connection, catalog: &db::Catalog) -> Result<()> {
        // data_version also covers grants and origins, which are deliberately
        // not part of the portable change index. The reader never writes.
        let version = c.query_row("PRAGMA data_version", [], |row| row.get(0))?;
        let epoch = (version, catalog.watermark());
        if self.epoch != Some(epoch) {
            *self = Self { epoch: Some(epoch), ..Default::default() };
        }
        Ok(())
    }
    fn access(&mut self, c: &Connection) -> Result<Arc<Access>> {
        if let Some(access) = &self.access {
            return Ok(access.clone());
        }
        let mut images = std::collections::BTreeSet::new();
        let mut q = c.prepare("SELECT id FROM attempts WHERE chart_image_snapshot IS NOT NULL")?;
        for id in q.query_map([], |r| r.get::<_, String>(0))? {
            let id = id?;
            images.insert(format!("a:{id}"));
            images.insert(format!("v:draft:{id}"));
        }
        let mut q = c.prepare("SELECT object_key,revision,signer,signature FROM sync_origins")?;
        let origins = q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?
            .collect::<rusqlite::Result<_>>()?;
        let access = Arc::new(Access { images, origins });
        self.access = Some(access.clone());
        Ok(access)
    }
}
impl Scope {
    pub fn agree(
        w: &Worker,
        cfg: &mut Config,
        s: &mut dyn wire::Channel,
        client: bool,
        version: u32,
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
            if cfg.members.len() >= MAX_MEMBERS || cfg.members.iter().any(|m| m.signer == other) {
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
        let limit = relay_recipients(version);
        let recipients: Vec<_> = cfg.members.iter().filter(|m| m.id != cfg.peer)
            .take(limit).map(|m| m.signer.clone()).collect();
        let (other_version, ai, files, mut allowed) = exchange(
            s,
            client,
            &(version, cfg.options.ai, cfg.options.files, recipients),
        )?;
        if other_version != version {
            return Err("protocol".into());
        }
        // Cache only direct TLS declarations. A peer dropping a destination
        // revokes onward transfer on its next connection to this relay.
        if allowed.len() > limit || allowed.iter().any(|s| s.len() != 64) {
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
        Ok(Self {
            version,
            policy: Permissions { ai: ai && cfg.options.ai, files: files && cfg.options.files, allowed },
            access: w.cache.borrow_mut().access(&w.read)?,
            key,
        })
    }
    pub fn compare(
        &self,
        cache: &mut Cache,
        peer: &str,
        catalog: &db::Catalog,
        s: &mut dyn wire::Channel,
        client: bool,
    ) -> Result<protocol::Plan> {
        let build = || protocol::buckets(&catalog.index, |k, h| self.permits(k, h));
        if let Some((_, summary)) = cache.summaries.get(peer).filter(|(policy, _)| *policy == self.policy) {
            return protocol::compare_summary(s, client, self.version, summary, build);
        }
        let buckets = build();
        let excluded = catalog.index.len() - buckets.values().map(BTreeMap::len).sum::<usize>();
        let summary = Arc::new(protocol::Summary::new(&buckets, catalog.skipped + excluded)?);
        cache.summaries.insert(peer.to_owned(), (self.policy.clone(), summary.clone()));
        protocol::compare_summary(s, client, self.version, &summary, || buckets)
    }
    pub fn permits(&self, k: &str, h: &str) -> bool {
        (self.policy.ai || !db::sensitive(k))
            && (self.policy.files || (!db::attachment(k) && !self.access.images.contains(k)))
            && self.access
                .origins
                .get(k)
                .is_none_or(|(revision, signer, _)| revision != h || self.policy.allowed.contains(signer))
    }
    pub fn accepts(&self, item: &db::Record) -> bool {
        self.policy.files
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
        if let Some((_, signer, proof)) = self.access.origins.get(k).filter(|(r, _, _)| *r == h) {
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
    // Credential Manager allows 2560 bytes. Older credentials use the
    // regular hex JSON form. If necessary pack only the two large DER
    // fields. Restore the original bytes before deriving any identity.
    pub fn credential(&self) -> Result<Vec<u8>> {
        let original = serde_json::to_vec(self)?;
        if original.len() <= 2560 {
            return Ok(original);
        }
        let mut packed = serde_json::to_value(self)?;
        for field in ["cert", "key"] {
            let value = packed["identity"][field].as_str().ok_or("missing identity")?;
            packed["identity"][field] = STANDARD.encode(hex::decode(value)?).into();
        }
        packed["encoding"] = "base64".into();
        let bytes = serde_json::to_vec(&packed)?;
        if bytes.len() > 2560 {
            return Err("credential size".into());
        }
        Ok(bytes)
    }
    pub fn from_credential(bytes: &[u8]) -> Result<Self> {
        let mut stored: Value = serde_json::from_slice(bytes)?;
        if stored["encoding"] == "base64" {
            for field in ["cert", "key"] {
                let value = stored["identity"][field].as_str().ok_or("missing identity")?;
                stored["identity"][field] = hex::encode(STANDARD.decode(value)?).into();
            }
        }
        Ok(serde_json::from_value(stored)?)
    }
    pub fn persist(&self, w: &Worker) -> Result<()> {
        (w.credentials)(&self.generation)?.set_secret(&self.credential()?)?;
        Ok(())
    }
}
