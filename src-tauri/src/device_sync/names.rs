//! Device labels are local display metadata, separate from pairing credentials
//! and the learning database. Only a direct, paired peer can supply its name.
use super::{Config, Member, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

pub(super) const MUSIC: [&str; 22] = [
    "Etude",
    "Prelude",
    "Nocturne",
    "Aria",
    "Concerto",
    "Symphony",
    "Coda",
    "Scherzo",
    "Caprice",
    "Motif",
    "Sonata",
    "Rhapsody",
    "Fugue",
    "Ambient",
    "Liquid",
    "Synth",
    "House",
    "Trance",
    "Groove",
    "Techno",
    "Dubstep",
    "Hardstyle",
];

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Names {
    pub local: String,
    #[serde(default)]
    pub peers: BTreeMap<String, String>,
}

// Unicode Default_Ignorable_Code_Point plus the blank braille pattern.
// Joiners and variation selectors are valid inside a visible emoji sequence.
fn visible(c: char) -> bool {
    !c.is_whitespace()
        && !matches!(c as u32,
        0xad | 0x34f | 0x61c | 0x115f..=0x1160 | 0x17b4..=0x17b5 | 0x180b..=0x180f |
        0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f | 0x2800 | 0x3164 |
        0xfe00..=0xfe0f | 0xfeff | 0xffa0 | 0xfff0..=0xfff8 | 0x1bca0..=0x1bca3 |
        0x1d173..=0x1d17a | 0xe0000..=0xe0fff)
}

fn forbidden(c: char) -> bool {
    c.is_control()
        || matches!(c as u32,
        0x61c | 0x200b | 0x200e | 0x200f | 0x2028..=0x202e | 0x2060 | 0x2066..=0x2069 | 0xfeff)
}

fn valid(value: &str) -> Option<&str> {
    let value = value.trim();
    (value.chars().take(33).count() <= 32
        && value.chars().any(visible)
        && !value.contains(forbidden))
    .then_some(value)
}

// Older peers have no name field. Their fingerprint works even while offline.
fn fallback(id: &str) -> &'static str {
    let index = id
        .get(..8)
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .unwrap_or(0);
    MUSIC[index as usize % MUSIC.len()]
}

impl Names {
    pub fn for_binding(dir: &Path, binding: &Result<Option<Config>>) -> Self {
        match binding {
            Ok(Some(cfg)) => Self::open(dir, &cfg.members, Some(&cfg.identity.id())),
            Ok(None) => Self::open(dir, &[], None),
            // A locked keyring does not mean the peer list is empty.
            Err(_) => Self::read(dir).unwrap_or_default(),
        }
    }

    fn read(dir: &Path) -> Result<Self> {
        let data = match fs::read(dir.join("device-names.json")) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let saved: Self = serde_json::from_slice(&data)?;
        if saved.peers.len() > super::members::MAX_MEMBERS
            || valid(&saved.local) != Some(saved.local.as_str())
        {
            return Err("invalid device names".into());
        }
        Ok(saved)
    }

    pub fn open(dir: &Path, members: &[Member], local_id: Option<&str>) -> Self {
        let Ok(saved) = Self::read(dir) else {
            // Do not replace temporarily unreadable user settings with defaults.
            tracing::warn!("Could not read device display names");
            return Self::default();
        };
        let mut names = saved.clone();
        names.reconcile(members);
        if names.local.is_empty() {
            names.local = local_id
                .map(fallback)
                .filter(|s| !names.taken(s))
                .unwrap_or_else(|| names.random())
                .to_owned();
        }
        if saved.local != names.local || saved.peers != names.peers {
            names.cache(dir);
        }
        names
    }

    fn taken(&self, label: &str) -> bool {
        self.local.eq_ignore_ascii_case(label)
            || self.peers.values().any(|s| s.eq_ignore_ascii_case(label))
    }

    fn random(&self) -> &'static str {
        let available: Vec<_> = MUSIC.into_iter().filter(|s| !self.taken(s)).collect();
        // At most six peers and this computer can be excluded.
        available[(uuid::Uuid::new_v4().as_u128() % available.len() as u128) as usize]
    }

    fn save(&self, dir: &Path) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(dir.join("device-names.json"))?;
        Ok(())
    }

    pub fn rename(&mut self, dir: &Path, custom: Option<&str>) -> Result<()> {
        let label = match custom {
            Some(text) => valid(text).ok_or("invalid device name")?,
            None => self.random(),
        };
        let next = Self {
            local: label.to_owned(),
            peers: self.peers.clone(),
        };
        next.save(dir)?;
        *self = next;
        Ok(())
    }

    // A cache write failure must never interrupt a learning record transfer.
    fn cache(&self, dir: &Path) {
        if !self.local.is_empty() && self.save(dir).is_err() {
            tracing::warn!("Could not persist device display names");
        }
    }

    fn reconcile(&mut self, members: &[Member]) {
        self.peers.retain(|id, label| {
            members.iter().any(|m| &m.id == id) && valid(label) == Some(label.as_str())
        });
        for m in members {
            self.peers
                .entry(m.id.clone())
                .or_insert_with(|| fallback(&m.id).to_owned());
        }
    }

    pub fn remember(&mut self, dir: &Path, id: &str, name: Option<&str>) {
        let label = name.and_then(valid);
        if self
            .peers
            .get(id)
            .is_some_and(|s| label.is_none_or(|value| s == value))
        {
            return;
        }
        self.peers.insert(
            id.to_owned(),
            label.unwrap_or_else(|| fallback(id)).to_owned(),
        );
        self.cache(dir);
    }

    pub fn retain(&mut self, dir: &Path, members: &[Member]) {
        let previous = self.peers.len();
        self.peers
            .retain(|id, _| members.iter().any(|m| &m.id == id));
        if self.peers.len() != previous {
            self.cache(dir);
        }
    }
}
