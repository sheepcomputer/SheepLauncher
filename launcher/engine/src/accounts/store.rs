use super::{CapeSummary, ProfileSummary};
use super::{offline_uuid, valid_id, valid_name};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::skins;
use image::RgbaImage;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::File;

use std::path::Path;

const INVALID: &str = "SheepLauncher's accounts.json is invalid. Restore a valid copy or move it aside and relaunch to sign in again.";
const UNSAFE: &str =
    "SheepLauncher requires accounts.json to be a private regular file owned by the current user.";
pub(super) const SAVE_ERROR: &str = "Could not save accounts.json in the SheepLauncher data directory. Check its permissions and available disk space.";

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Store {
    #[serde(rename = "formatVersion")]
    format_version: u32,
    pub accounts: Vec<Account>,
    #[serde(skip)]
    revision: Option<Revision>,
}

#[derive(Clone, Eq, PartialEq)]
struct Revision {
    device: u64,
    inode: u64,
    length: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Revision {
    fn read(file: &File) -> Result<Self, String> {
        let meta = file.snapshot().map_err(|_| UNSAFE)?;
        Ok(Self {
            device: meta.dev(),
            inode: meta.ino(),
            length: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        })
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Account {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub active: bool,
    pub profile: Profile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entitlement: Option<Entitlement>,
    #[serde(
        rename = "msa-client-id",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub client: String,
    #[serde(default, skip_serializing_if = "Token::empty")]
    pub msa: Token,
    #[serde(default, skip_serializing_if = "Token::empty")]
    pub utoken: Token,
    #[serde(rename = "xrp-mc", default, skip_serializing_if = "Token::empty")]
    pub xsts: Token,
    #[serde(default, skip_serializing_if = "Token::empty")]
    pub ygg: Token,
    #[serde(skip)]
    pub verified: bool,
    #[serde(skip)]
    pub failure: Option<super::auth::Failure>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Token {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub refresh_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iat: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exp: Option<i64>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub extra: Value,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Profile {
    pub id: String,
    pub name: String,
    pub skin: Skin,
    pub capes: Vec<Cape>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cape: String,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Skin {
    pub id: String,
    pub url: String,
    pub variant: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Cape {
    pub id: String,
    pub url: String,
    pub alias: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Entitlement {
    pub owns_minecraft: bool,
    pub can_play_minecraft: bool,
}

fn open_private(path: &Path) -> Result<Option<File>, String> {
    let file = match crate::platform_fs::open_read(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(UNSAFE.into()),
    };
    let meta = file.snapshot().map_err(|_| UNSAFE)?;
    if !meta.is_file() || !crate::platform_fs::private_owner(&file) || meta.nlink() != 1 {
        return Err(UNSAFE.into());
    }
    Ok(Some(file))
}

impl Store {
    pub fn load(data: &Path) -> Result<Self, String> {
        let path = data.join("accounts.json");
        let Some(file) = open_private(&path)? else {
            return Ok(Self {
                format_version: 3,
                accounts: Vec::new(),
                revision: None,
            });
        };
        let revision = Revision::read(&file)?;
        let mut store: Self = serde_json::from_reader(&file).map_err(|_| INVALID)?;
        if open_private(&path)?
            .as_ref()
            .map(Revision::read)
            .transpose()?
            != Some(revision.clone())
        {
            return Err(UNSAFE.into());
        }
        store.revision = Some(revision);
        let mut ids = HashSet::new();
        if store.format_version != 3 || store.accounts.iter().filter(|a| a.active).count() > 1 {
            return Err(INVALID.into());
        }
        for account in &mut store.accounts {
            if !account.valid() || !ids.insert(account.id()) {
                return Err(INVALID.into());
            }
            account.profile.capes.sort_by(|a, b| a.id.cmp(&b.id));
            account.profile.capes.dedup_by(|a, b| a.id == b.id);
            if !account
                .profile
                .capes
                .iter()
                .any(|cape| cape.id == account.profile.cape)
            {
                account.profile.cape.clear();
            }
        }
        Ok(store)
    }

    pub fn save(&mut self, data: &Path) -> Result<(), String> {
        let path = data.join("accounts.json");
        #[cfg(windows)]
        let _parent = crate::platform_fs::pin_directory(data).map_err(|_| SAVE_ERROR)?;
        #[cfg(windows)]
        let mut file = tempfile::Builder::new()
            .make_in(data, crate::platform_fs::create_user_file)
            .map_err(|_| SAVE_ERROR)?;
        #[cfg(not(windows))]
        let mut file = tempfile::NamedTempFile::new_in(data).map_err(|_| SAVE_ERROR)?;
        if !crate::platform_fs::private_owner(file.as_file())
            || !file
                .as_file()
                .snapshot()
                .is_ok_and(|meta| meta.is_file() && meta.nlink() == 1)
        {
            return Err(SAVE_ERROR.into());
        }
        serde_json::to_writer_pretty(&mut file, self).map_err(|_| SAVE_ERROR)?;
        file.as_file().sync_all().map_err(|_| SAVE_ERROR)?;
        let current = open_private(&path)
            .and_then(|file| file.as_ref().map(Revision::read).transpose())
            .map_err(|_| SAVE_ERROR)?;
        if current != self.revision {
            return Err(SAVE_ERROR.into());
        }
        let saved = if current.is_none() {
            file.persist_noclobber(&path)
        } else {
            file.persist(&path)
        }
        .map_err(|_| SAVE_ERROR)?;
        self.revision = Some(Revision::read(&saved).map_err(|_| SAVE_ERROR)?);
        Ok(())
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.accounts.iter().position(|row| row.id() == id)
    }

    pub fn find(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|row| row.id() == id)
    }

    pub fn active_id(&self) -> String {
        self.accounts
            .iter()
            .find(|row| row.active)
            .map(Account::id)
            .unwrap_or_default()
    }

    pub fn select(&mut self, id: &str) {
        for row in &mut self.accounts {
            row.active = row.id() == id;
        }
    }

    pub fn owner(&self, client: &str, allow_reauth: bool) -> Option<&Account> {
        let candidates = || {
            self.accounts
                .iter()
                .filter(|row| row.owns())
                .min_by_key(|row| !row.active)
        };
        self.accounts
            .iter()
            .filter(|row| row.eligible(client))
            .min_by_key(|row| !row.active)
            .or_else(|| allow_reauth.then(candidates).flatten())
    }
}

impl Token {
    fn empty(&self) -> bool {
        self.token.is_empty() && self.refresh_token.is_empty() && self.extra.is_null()
    }
}

impl Account {
    pub fn offline(name: &str) -> Self {
        Self {
            kind: "Offline".into(),
            active: false,
            client: String::new(),
            profile: Profile {
                id: offline_uuid(name),
                name: name.into(),
                ..Profile::default()
            },
            ygg: Token {
                token: "0".into(),
                iat: Some(time::OffsetDateTime::now_utc().unix_timestamp()),
                extra: json!({"userName":name, "clientToken":uuid::Uuid::new_v4().simple().to_string()}),
                ..Token::default()
            },
            msa: Token::default(),
            utoken: Token::default(),
            xsts: Token::default(),
            entitlement: None,
            verified: true,
            failure: None,
        }
    }

    pub fn id(&self) -> String {
        self.profile.id.to_ascii_lowercase()
    }

    pub fn valid(&self) -> bool {
        match self.kind.as_str() {
            "Offline" => {
                valid_name(&self.profile.name, 3)
                    && self.profile.id == offline_uuid(&self.profile.name)
                    && self.ygg.token == "0"
            }
            "MSA" => valid_id(&self.profile.id) && valid_name(&self.profile.name, 1),
            _ => false,
        }
    }

    pub fn is_offline(&self) -> bool {
        self.kind == "Offline"
    }

    pub fn owns(&self) -> bool {
        !self.is_offline() && self.entitlement.as_ref().is_some_and(|e| e.owns_minecraft)
    }

    pub fn eligible(&self, client: &str) -> bool {
        self.owns()
            && matches!(
                self.status(client, false),
                "Signed In" | "Offline" | "Timed Out" | "Refresh Failed"
            )
    }

    pub fn status(&self, client: &str, refreshing: bool) -> &'static str {
        use super::auth::Failure;
        if self.is_offline() {
            "Offline profile"
        } else if client.trim().is_empty() {
            "Sign In Unavailable"
        } else if refreshing {
            "Refreshing"
        } else if self.msa.refresh_token.is_empty() || self.failure == Some(Failure::Expired) {
            "Expired"
        } else if self.client != client || self.failure == Some(Failure::Disabled) {
            "Sign In Required"
        } else {
            match self.failure {
                Some(Failure::Offline) => "Offline",
                Some(Failure::Timeout) => "Timed Out",
                Some(_) => "Refresh Failed",
                None => "Signed In",
            }
        }
    }

    pub fn current_token(&self) -> bool {
        let token = &self.ygg.token;
        self.verified
            && !token.is_empty()
            && token != "0"
            && token != "-"
            && token.bytes().all(|b| b.is_ascii_graphic())
            && self
                .ygg
                .exp
                .is_some_and(|exp| exp > time::OffsetDateTime::now_utc().unix_timestamp())
    }

    pub fn should_refresh(&self) -> bool {
        !self.current_token()
            || self.ygg.exp.is_none_or(|exp| {
                exp < time::OffsetDateTime::now_utc().unix_timestamp() + 12 * 3600
            })
    }

    pub fn appearance(&self, entry: &mut ProfileSummary, budget: &mut usize) {
        for cape in self
            .profile
            .capes
            .iter()
            .filter(|cape| {
                !cape.id.is_empty()
                    && cape.id.encode_utf16().count() <= 64
                    && cape.alias.encode_utf16().count() <= 128
            })
            .take(256)
        {
            let size = cape.id.len() + cape.alias.len() + std::mem::size_of::<CapeSummary>();
            if size > *budget {
                break;
            }
            *budget -= size;
            entry.capes.push(CapeSummary {
                id: cape.id.clone(),
                name: cape.alias.clone(),
                active: cape.id == self.profile.cape,
            });
        }
        let skin = &self.profile.skin;
        let variant = skin.variant.to_ascii_uppercase();
        if matches!(variant.as_str(), "CLASSIC" | "SLIM") {
            entry.skin_variant = Some(variant);
        }
        if skin.data.len() > *budget {
            return;
        }
        let Some((bytes, image)) = skins::skin_image(&skin.data) else {
            return;
        };
        *budget -= bytes.len();
        entry.skin = Some(bytes);
        if *budget >= 256 {
            entry.face_bgra = Some(face(&image));
            *budget -= 256;
        }
    }
}

fn face(skin: &RgbaImage) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(256);
    for y in 8..16 {
        for x in 8..16 {
            let base = skin.get_pixel(x, y).0.map(u32::from);
            let overlay = skin.get_pixel(x + 32, y).0.map(u32::from);
            let top = overlay[3] * 255;
            let bottom = base[3] * (255 - overlay[3]);
            let alpha = top + bottom;
            for color in [2, 1, 0] {
                let value = overlay[color] * top + base[color] * bottom;
                pixels.push((value + alpha / 2).checked_div(alpha).unwrap_or(0) as u8);
            }
            pixels.push(((alpha + 127) / 255) as u8);
        }
    }
    pixels
}
