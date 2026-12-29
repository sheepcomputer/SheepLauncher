use super::store::{Account, Cape, Entitlement, Profile, Skin, Token};
use super::{valid_id, valid_name};
use crate::{Engine, LogLevel, skins::download::texture_url};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use ureq::{Agent, Body, http::Response};
use uuid::Uuid;

pub(super) const SCOPE: &str = "XboxLive.SignIn XboxLive.offline_access";
pub(super) const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
pub(super) const PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Copy, Clone, Eq, PartialEq)]
pub(super) enum Failure {
    Offline,
    Timeout,
    Expired,
    Disabled,
    Invalid,
    Cancelled,
    CodeExpired,
    BadChallenge,
}

impl Failure {
    pub fn refresh_error(self) -> &'static str {
        match self {
            Self::Expired | Self::Disabled => super::SIGN_IN_AGAIN,
            Self::Offline => {
                "Could not reach the sign-in services. Check your connection and try again."
            }
            Self::Timeout => "Microsoft account refresh timed out. Try again.",
            Self::Cancelled => "Account refresh cancelled.",
            _ => "Could not refresh the Microsoft account. Try again.",
        }
    }
}

pub(super) fn classify(status: u16, error: &str) -> Failure {
    if matches!(status, 0 | 408 | 429 | 500..)
        || matches!(error, "temporarily_unavailable" | "server_error")
    {
        Failure::Offline
    } else if matches!(status, 400 | 401) {
        match error {
            "invalid_grant" => Failure::Expired,
            "interaction_required" | "login_required" | "consent_required" => Failure::Disabled,
            _ => Failure::Invalid,
        }
    } else {
        Failure::Invalid
    }
}

fn network_error(error: ureq::Error) -> Failure {
    if matches!(error, ureq::Error::Timeout(_)) {
        Failure::Timeout
    } else {
        Failure::Offline
    }
}

pub(super) fn response(
    result: Result<Response<Body>, ureq::Error>,
) -> Result<(u16, Value), Failure> {
    let mut response = result.map_err(network_error)?;
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(65536)
        .read_to_vec()
        .map_err(network_error)?;
    let data = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Ok((status, data))
}

pub(super) fn oauth_token(status: u16, reply: &Value, previous: &str) -> Result<Token, Failure> {
    let error = reply["error"].as_str().unwrap_or_default();
    if status != 200 || !error.is_empty() {
        return Err(classify(status, error));
    }
    let mut token = access_token(reply)?;
    token.refresh_token = reply["refresh_token"]
        .as_str()
        .unwrap_or(previous)
        .to_owned();
    if token.refresh_token.is_empty() {
        return Err(Failure::Invalid);
    }
    Ok(token)
}

fn access_token(reply: &Value) -> Result<Token, Failure> {
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let seconds = reply["expires_in"]
        .as_i64()
        .filter(|s| *s > 0)
        .ok_or(Failure::Invalid)?;
    let token = reply["access_token"]
        .as_str()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or(Failure::Invalid)?;
    Ok(Token {
        token: token.to_owned(),
        iat: Some(now),
        exp: Some(now.checked_add(seconds).ok_or(Failure::Invalid)?),
        ..Token::default()
    })
}

fn xbox_token(data: &Value) -> Result<Token, Failure> {
    let parse = |field: &str| {
        let timestamp = data[field].as_str().ok_or(Failure::Invalid)?;
        OffsetDateTime::parse(timestamp, &Rfc3339)
            .map(|time| time.unix_timestamp())
            .map_err(|_| Failure::Invalid)
    };
    let token = data["Token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Failure::Invalid)?;
    let claims = data["DisplayClaims"]["xui"]
        .as_array()
        .and_then(|items| items.iter().find(|c| c.get("uhs").is_some()))
        .ok_or(Failure::Invalid)?;
    if !claims["uhs"].as_str().is_some_and(|s| !s.is_empty())
        || !claims
            .as_object()
            .is_some_and(|o| o.values().all(Value::is_string))
    {
        return Err(Failure::Invalid);
    }
    Ok(Token {
        token: token.to_owned(),
        iat: Some(parse("IssueInstant")?),
        exp: Some(parse("NotAfter")?),
        extra: claims.clone(),
        ..Token::default()
    })
}

fn entitlement(data: &Value) -> Result<Entitlement, Failure> {
    let items = data["items"].as_array().ok_or(Failure::Invalid)?;
    Ok(Entitlement {
        owns_minecraft: items.iter().any(|item| item["name"] == "product_minecraft"),
        can_play_minecraft: items.iter().any(|item| item["name"] == "game_minecraft"),
    })
}

pub(super) fn profile(data: &Value) -> Result<Profile, Failure> {
    let id = data["id"]
        .as_str()
        .filter(|id| valid_id(id))
        .ok_or(Failure::Invalid)?;
    let name = data["name"]
        .as_str()
        .filter(|name| valid_name(name, 1))
        .ok_or(Failure::Invalid)?;
    let mut profile = Profile {
        id: id.to_owned(),
        name: name.to_owned(),
        ..Profile::default()
    };
    let field = |item: &Value, key: &str| {
        item[key]
            .as_str()
            .map(str::to_owned)
            .ok_or(Failure::Invalid)
    };
    for skin in data["skins"].as_array().into_iter().flatten() {
        if skin["state"] == "ACTIVE" {
            profile.skin = Skin {
                id: field(skin, "id")?,
                url: field(skin, "url")?,
                variant: field(skin, "variant")?,
                data: String::new(),
            };
        }
    }
    for cape in data["capes"].as_array().into_iter().flatten() {
        let id = field(cape, "id")?;
        if cape["state"] == "ACTIVE" {
            profile.cape.clone_from(&id);
        }
        profile.capes.push(Cape {
            id,
            url: field(cape, "url")?,
            alias: field(cape, "alias")?,
            data: String::new(),
        });
    }
    profile.capes.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(profile)
}

pub(super) struct Flow<'a> {
    pub engine: &'a Engine,
    pub agent: Agent,
    pub deadline: Instant,
    pub alive: &'a dyn Fn() -> bool,
}

impl Flow<'_> {
    pub fn remaining(&self) -> Result<Duration, Failure> {
        if !(self.alive)() {
            return Err(Failure::Cancelled);
        }
        let time = self.deadline.saturating_duration_since(Instant::now());
        if time.is_zero() {
            Err(Failure::Timeout)
        } else {
            Ok(time)
        }
    }

    pub fn auto_retry(
        &self,
        mut send: impl FnMut(Duration) -> Result<Response<Body>, ureq::Error>,
    ) -> Result<Response<Body>, Failure> {
        crate::retry::send(
            |message| self.engine.log_at(LogLevel::Warning, message),
            || self.remaining(),
            |timeout| send(timeout).map_err(network_error),
        )
    }

    pub fn refresh(&self, client: &str, previous: &str) -> Result<Account, Failure> {
        let request = self
            .agent
            .post(TOKEN)
            .config()
            .timeout_global(Some(self.remaining()?))
            .build();
        let refreshed = request.send_form([
            ("client_id", client),
            ("scope", SCOPE),
            ("grant_type", "refresh_token"),
            ("refresh_token", previous),
        ]);
        if refreshed.as_ref().is_ok_and(|r| r.status().as_u16() == 429) {
            self.engine
                .log_at(LogLevel::Warning, "Request Rate Limited for this request.");
        }
        let (status, reply) = response(refreshed)?;
        let msa = oauth_token(status, &reply, previous)?;
        self.minecraft(client, msa)
    }

    fn post(&self, url: &str, data: Value) -> Result<Value, Failure> {
        let reply = self.auto_retry(|timeout| {
            let mut request = self
                .agent
                .post(url)
                .header("Accept", "application/json")
                .config()
                .timeout_global(Some(timeout))
                .build();
            if url.ends_with("xboxlive.com/user/authenticate")
                || url.ends_with("xboxlive.com/xsts/authorize")
            {
                request = request.header("x-xbl-contract-version", "1");
            }
            request.send_json(&data)
        })?;
        let (status, body) = response(Ok(reply))?;
        if status == 200 {
            Ok(body)
        } else {
            Err(classify(status, ""))
        }
    }

    fn get(&self, url: &str, token: &str) -> Result<(u16, Value), Failure> {
        let reply = self.auto_retry(|timeout| {
            self.agent
                .get(url)
                .header("Authorization", format!("Bearer {token}"))
                .header("Accept", "application/json")
                .config()
                .timeout_global(Some(timeout))
                .build()
                .call()
        })?;
        response(Ok(reply))
    }

    fn skin(&self, url: &str) -> Option<Vec<u8>> {
        let mut reply = self
            .auto_retry(|timeout| {
                self.agent
                    .get(url)
                    .config()
                    .timeout_global(Some(timeout.min(Duration::from_secs(15))))
                    .build()
                    .call()
            })
            .ok()?;
        if reply.status().as_u16() != 200 {
            return None;
        }
        reply
            .body_mut()
            .with_config()
            .limit(256 * 1024)
            .read_to_vec()
            .ok()
    }

    pub fn minecraft(&self, client: &str, msa: Token) -> Result<Account, Failure> {
        let user = self.post("https://user.auth.xboxlive.com/user/authenticate", json!({
            "Properties": {"AuthMethod":"RPS", "SiteName":"user.auth.xboxlive.com", "RpsTicket":format!("d={}", msa.token)},
            "RelyingParty":"http://auth.xboxlive.com", "TokenType":"JWT"
        }))?;
        let utoken = xbox_token(&user)?;
        let xsts = self.post(
            "https://xsts.auth.xboxlive.com/xsts/authorize",
            json!({
                "Properties":{"SandboxId":"RETAIL", "UserTokens":[utoken.token]},
                "RelyingParty":"rp://api.minecraftservices.com/", "TokenType":"JWT"
            }),
        )?;
        let xsts = xbox_token(&xsts)?;
        if utoken.extra["uhs"] != xsts.extra["uhs"] {
            return Err(Failure::Invalid);
        }
        let uhs = xsts.extra["uhs"].as_str().ok_or(Failure::Invalid)?;
        let login = self.post(
            "https://api.minecraftservices.com/launcher/login",
            json!({
                "xtoken": format!("XBL3.0 x={uhs};{}", xsts.token), "platform":"PC_LAUNCHER"
            }),
        )?;
        if !login["username"].is_string() {
            return Err(Failure::Invalid);
        }
        let ygg = access_token(&login)?;
        let url = format!(
            "https://api.minecraftservices.com/entitlements/license?requestId={}",
            Uuid::new_v4()
        );
        let (status, data) = self.get(&url, &ygg.token)?;
        if status != 200 {
            return Err(classify(status, ""));
        }
        let entitlement = entitlement(&data)?;
        let (status, data) = self.get(PROFILE, &ygg.token)?;
        let mut profile = match status {
            404 => Profile::default(),
            200 => profile(&data)?,
            _ => return Err(classify(status, "")),
        };
        if let Some(url) = texture_url(&profile.skin.url)
            && let Some(png) = self.skin(&url)
        {
            profile.skin.data = STANDARD.encode(png);
        }
        self.remaining()?;
        Ok(Account {
            kind: "MSA".into(),
            active: false,
            client: client.to_owned(),
            msa,
            utoken,
            xsts,
            ygg,
            entitlement: Some(entitlement),
            profile,
            verified: true,
            failure: None,
        })
    }
}
