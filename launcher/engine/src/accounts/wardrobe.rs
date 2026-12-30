use super::store::{Account, Cape};
use super::{AccountReply, SkinChange};
use crate::Engine;
use crate::skins::{
    decode_png,
    download::{download, texture_url},
    png, valid_skin,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::time::Duration;

const UNAVAILABLE: &str = "The cape is unavailable for this Minecraft account.";
const CHANGE_ERROR: &str =
    "Minecraft could not confirm the skin change. Refresh the account before trying again.";
const BUSY: &str = "Wait for the game or skin change to finish.";

fn cape<'a>(account: Option<&'a Account>, id: &str) -> Result<&'a Cape, String> {
    account
        .filter(|row| !row.is_offline())
        .and_then(|row| row.profile.capes.iter().find(|cape| cape.id == id))
        .ok_or_else(|| UNAVAILABLE.into())
}

impl Engine {
    pub(crate) fn skin_in_use(&self, png: &[u8]) -> Result<bool, String> {
        let state = self.account_state()?;
        let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
            .map_err(|_| "Could not read the selected skin.")?
            .into_rgba8();
        Ok(state.store.accounts.iter().any(|row| {
            decode_png(&row.profile.skin.data, 64).is_some_and(|active| active == image)
        }))
    }

    pub async fn cape(&self, account_id: &str, cape_id: &str) -> Result<Vec<u8>, String> {
        let id = account_id.to_owned();
        let cape = cape_id.to_owned();
        self.background(move |engine| engine.cape_bytes(&id, &cape))
            .await
    }

    pub(super) fn cape_bytes(&self, id: &str, cape_id: &str) -> Result<Vec<u8>, String> {
        if id.is_empty()
            || id.len() > 32
            || cape_id.is_empty()
            || cape_id.encode_utf16().count() > 64
        {
            return Err("Specify an account ID and cape ID".into());
        }
        let mut state = self.account_state()?;
        let owned = cape(state.store.find(id), cape_id)?;
        if decode_png(&owned.data, 256).is_some() {
            return STANDARD.decode(&owned.data).map_err(|_| UNAVAILABLE.into());
        }
        let url = texture_url(&owned.url).ok_or(UNAVAILABLE)?;
        if let Some(png) = state.capes.get(&url) {
            return Ok(png.clone());
        }
        if state.cape_downloads >= 8 {
            return Err("Wait for the other cape previews to finish loading and try again.".into());
        }
        state.cape_downloads += 1;
        drop(state);
        let result = self
            .http()
            .ok()
            .and_then(|agent| download(&agent, &url, Duration::from_secs(15)));
        let mut state = self.account_state()?;
        state.cape_downloads -= 1;
        let png = result
            .filter(|bytes| png(bytes, 256).is_some())
            .ok_or("Could not load this cape from Minecraft's texture service.")?;
        let current = cape(state.store.find(id), cape_id)?;
        if texture_url(&current.url).as_ref() != Some(&url) {
            return Err(UNAVAILABLE.into());
        }
        if state.capes.values().map(Vec::len).sum::<usize>() + png.len() > 4 * 1024 * 1024 {
            state.capes.clear();
        }
        state.capes.insert(url, png.clone());
        Ok(png)
    }

    pub fn accounts_change_skin(&self, change: SkinChange) -> AccountReply {
        let id = &change.account_id;
        let client = self.client_id()?;
        let state = self.account_state()?;
        let row = state
            .store
            .find(id)
            .filter(|_| change.confirmed)
            .ok_or("Confirm a skin change for a saved Minecraft profile.")?;
        if !row.owns() || row.status(&client, state.refreshes.contains_key(id)) != "Signed In" {
            return Err("Sign in to a Microsoft account with Minecraft Java Edition.".into());
        }
        if self.account_in_use(id) || state.changes.contains(id) {
            return Err(BUSY.into());
        }
        let upload = match change.upload {
            Some(upload) if valid_skin(&upload.png) => {
                Some((upload.png, upload.model.index_name()))
            }
            Some(_) => return Err("Select a valid Minecraft skin and model.".into()),
            None => None,
        };
        let refresh = row.should_refresh();
        drop(state);
        if refresh {
            self.refresh_account(id, None)?;
        }
        let mut state = self.account_state()?;
        let row = state
            .store
            .find(id)
            .filter(|row| {
                row.owns() && row.status(&client, false) == "Signed In" && row.current_token()
            })
            .ok_or("Account unavailable. Refresh the selected Microsoft account and try again.")?;
        if self.account_in_use(id) || state.busy(id) {
            return Err(BUSY.into());
        }
        let token = row.ygg.token.clone();
        state.changes.insert(id.clone());
        drop(state);
        let result = self.submit_skin(&token, upload);
        self.account_state()?.changes.remove(id);
        result?;
        self.refresh_account(id, None).map_err(|_| "Skin changed, but the profile could not be refreshed. Refresh the account to see the change.")?;
        self.account_snapshot()
    }

    fn submit_skin(&self, token: &str, upload: Option<(Vec<u8>, &str)>) -> Result<(), String> {
        let agent = self.http()?;
        let header = format!("Bearer {token}");
        let timeout = Some(Duration::from_secs(30));
        let url = "https://api.minecraftservices.com/minecraft/profile/skins";
        let response = if let Some((png, model)) = upload {
            let boundary = uuid::Uuid::new_v4().simple().to_string();
            let mut bytes = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
            bytes.extend_from_slice(&png);
            bytes.extend_from_slice(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{model}\r\n--{boundary}--\r\n").as_bytes());
            agent
                .post(url)
                .header("Authorization", header)
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .config()
                .timeout_global(timeout)
                .build()
                .send(&bytes)
        } else {
            agent
                .delete(format!("{url}/active"))
                .header("Authorization", header)
                .config()
                .timeout_global(timeout)
                .build()
                .call()
        };
        if !response.is_ok_and(|response| response.status().is_success()) {
            return Err(CHANGE_ERROR.into());
        }
        Ok(())
    }
}
