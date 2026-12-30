use super::auth::{self, Failure, Flow};
use super::store::{Account, SAVE_ERROR, Token};
use super::{
    AccountReply, LoginRequest, ProfileName, ProfileResponse, SignInMethod, SignInProgress,
};
use super::{State, UNAVAILABLE, request_id, valid_name};
use crate::Engine;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};
use url::Url;
use uuid::Uuid;

pub(super) const CANCELLED: &str = "Microsoft sign-in was cancelled.";
const TIMEOUT: &str = "Microsoft sign-in timed out. Start sign-in again.";
const EXPIRED: &str = "The Microsoft sign-in code expired. Start sign-in again.";
const FAILED: &str = "Microsoft sign-in failed. Start sign-in again and check your Microsoft and Xbox account setup.";
const ENDED: &str = "This sign-in session has ended. Sign in again.";
const PROFILE_FAILURE: &str =
    "Could not confirm profile creation. Sign in again to check your Minecraft profile.";

pub(super) struct Login {
    id: String,
    state: &'static str,
    status: &'static str,
    deadline: Instant,
    challenge: Value,
    reauth: Option<String>,
    candidate: Option<Account>,
    available: String,
    request: Option<Uuid>,
    agent: Option<ureq::Agent>,
}

impl Login {
    fn pending(&self) -> bool {
        matches!(self.state, "pending" | "profile" | "creating")
    }

    fn update(&mut self, state: &'static str, status: &'static str, timeout: u64) {
        self.state = state;
        self.status = status;
        self.deadline = Instant::now() + Duration::from_secs(timeout);
        self.challenge = Value::Null;
    }

    fn replace_agent(&mut self, agent: Option<ureq::Agent>) {
        if let Some(previous) = std::mem::replace(&mut self.agent, agent) {
            previous.shutdown();
        }
    }

    fn finish(&mut self, success: bool, status: &'static str) {
        let status = if self.state == "creating" && matches!(status, CANCELLED | TIMEOUT) {
            PROFILE_FAILURE
        } else {
            status
        };
        self.replace_agent(None);
        self.update(if success { "success" } else { "failed" }, status, 0);
        self.candidate = None;
        self.available.clear();
        self.request = None;
        self.reauth = None;
    }

    pub fn snapshot(&self) -> SignInProgress {
        self.snapshot_at(Instant::now())
    }

    fn snapshot_at(&self, now: Instant) -> SignInProgress {
        let field = |key: &str| self.challenge[key].as_str().map(str::to_owned);
        let user_code = field("userCode");
        SignInProgress {
            id: self.id.clone(),
            state: self.state.into(),
            status: self.status.into(),
            url: field("url"),
            browser_url: field("browserUrl"),
            expires_in: user_code.as_ref().map(|_| {
                let remaining = self.deadline.saturating_duration_since(now);
                remaining.as_secs() as i64 + i64::from(remaining.subsec_nanos() != 0)
            }),
            user_code,
        }
    }
}

impl State {
    fn current_login(&mut self, id: &str) -> Option<&mut Login> {
        self.login
            .as_mut()
            .filter(|login| login.id == id && login.pending())
    }

    pub(super) fn stop_login(&mut self) {
        if let Some(login) = self.login.as_mut().filter(|login| login.pending()) {
            login.finish(false, CANCELLED);
        }
    }

    pub(super) fn expire_login(&mut self) {
        if let Some(login) = self.login.as_mut()
            && login.pending()
            && login.deadline <= Instant::now()
        {
            login.finish(
                false,
                if login.challenge["userCode"].is_string() {
                    EXPIRED
                } else {
                    TIMEOUT
                },
            );
        }
    }
}

impl Engine {
    pub fn accounts_login(&self, request: LoginRequest) -> AccountReply {
        self.start_login(request, None)
    }

    pub(super) fn start_login(
        &self,
        request: LoginRequest,
        reservation: Option<&super::Reservation>,
    ) -> AccountReply {
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = &self.qa_recovery {
            return fixture.login(&request, || self.claim_account_request(reservation));
        }
        let client = self.client_id()?;
        let mut state = self.account_state()?;
        self.claim_account_request(reservation)?;
        let id = request_id(&request.login_id, "login")?;
        let target = request
            .account_id
            .map(|id| {
                if id.len() != 32 {
                    return Err("Specify the saved Microsoft account ID");
                }
                Ok(id.to_ascii_lowercase())
            })
            .transpose()?;
        let device = request.method == SignInMethod::Device;
        if client.trim().is_empty() {
            return Err(UNAVAILABLE.into());
        }
        if state.login.as_ref().is_some_and(Login::pending) {
            return Err("A Microsoft sign-in is already in progress.".into());
        }
        if state.used_login_ids.contains(id) {
            return Err("Use a new login ID for each sign-in attempt.".into());
        }
        if let Some(target) = &target
            && state.store.find(target).is_none_or(Account::is_offline)
        {
            return Err("Choose the saved Microsoft account to sign in again.".into());
        }
        state.used_login_ids.insert(id.to_owned());
        state.login = Some(Login {
            id: id.to_owned(),
            state: "pending",
            reauth: target,
            status: if device {
                "Requesting a sign-in code from Microsoft…"
            } else {
                "Preparing Microsoft browser sign-in…"
            },
            challenge: Value::Null,
            deadline: Instant::now() + Duration::from_secs(120),
            candidate: None,
            available: String::new(),
            request: None,
            agent: None,
        });
        let snapshot = state.snapshot(&client);
        let engine = self.clone();
        let id = id.to_owned();
        if thread::Builder::new()
            .spawn(move || engine.sign_in(&id, &client, device))
            .is_err()
        {
            state.login.as_mut().unwrap().finish(false, FAILED);
            return Err(FAILED.into());
        }
        Ok(snapshot)
    }

    pub fn accounts_cancel(&self, id: String) -> AccountReply {
        let request = super::Request::login(&id)?;
        if self.remove_queued(&request) {
            return self.account_snapshot();
        }
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = &self.qa_recovery {
            return fixture.cancel(&id);
        }
        let client = self.client_id()?;
        let mut state = self.account_state()?;
        let login = state
            .login
            .as_mut()
            .filter(|login| login.id == id)
            .ok_or("Unknown login ID.")?;
        if login.pending() {
            login.finish(false, CANCELLED);
        }
        Ok(state.snapshot(&client))
    }

    fn sign_in(&self, id: &str, client: &str, device: bool) {
        let result = self.authenticate(id, client, device);
        let Ok(mut state) = self.account_state() else {
            return;
        };
        if self.stopping() || state.current_login(id).is_none() {
            return;
        }
        match result {
            Ok(candidate) => self.save_login(&mut state, candidate),
            Err(error) => {
                let status = match error {
                    Failure::CodeExpired => EXPIRED,
                    Failure::BadChallenge => {
                        "Microsoft returned an invalid sign-in code. Start sign-in again."
                    }
                    Failure::Timeout => TIMEOUT,
                    Failure::Offline => {
                        "Could not reach a sign-in service. Check your connection and try again."
                    }
                    Failure::Cancelled => CANCELLED,
                    _ => FAILED,
                };
                state.current_login(id).unwrap().finish(false, status);
            }
        }
    }

    fn authenticate(&self, id: &str, client: &str, device: bool) -> Result<Account, Failure> {
        let alive = || {
            !self.stopping()
                && self
                    .account_state()
                    .is_ok_and(|mut state| state.current_login(id).is_some())
        };
        let agent = self.http().map_err(|_| Failure::Offline)?;
        self.account_state()
            .map_err(|_| Failure::Cancelled)?
            .current_login(id)
            .ok_or(Failure::Cancelled)?
            .replace_agent(Some(agent.clone()));
        let mut flow = Flow {
            engine: self,
            agent,
            deadline: Instant::now() + Duration::from_secs(120),
            alive: &alive,
        };
        let token = if device {
            self.device_code(id, client, &mut flow)?
        } else {
            self.browser(id, client, &mut flow)?
        };
        let mut state = self.account_state().map_err(|_| Failure::Cancelled)?;
        let login = state.current_login(id).ok_or(Failure::Cancelled)?;
        login.update("pending", "Checking your Minecraft account…", 120);
        flow.deadline = login.deadline;
        drop(state);
        flow.minecraft(client, token)
    }

    fn challenge(
        &self,
        id: &str,
        status: &'static str,
        seconds: u64,
        challenge: Value,
    ) -> Result<Instant, Failure> {
        let mut state = self.account_state().map_err(|_| Failure::Cancelled)?;
        let login = state.current_login(id).ok_or(Failure::Cancelled)?;
        login.update("pending", status, seconds);
        login.challenge = challenge;
        Ok(login.deadline)
    }

    fn device_code(&self, id: &str, client: &str, flow: &mut Flow<'_>) -> Result<Token, Failure> {
        let reply = flow.auto_retry(|timeout| {
            flow.agent
                .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
                .config()
                .timeout_global(Some(timeout))
                .build()
                .send_form([("client_id", client), ("scope", auth::SCOPE)])
        })?;
        let (status, data) = auth::response(Ok(reply))?;
        if status != 200 {
            return Err(auth::classify(status, ""));
        }
        let (challenge, lifetime) = device_challenge(&data)?;
        let mut interval = device_interval(&data)?;
        let code = data["device_code"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(Failure::BadChallenge)?;
        flow.deadline = self.challenge(
            id,
            "Enter the code on Microsoft's sign-in page.",
            lifetime,
            challenge,
        )?;
        loop {
            let poll = Instant::now() + Duration::from_secs(interval);
            while Instant::now() < poll {
                thread::sleep(flow.remaining()?.min(Duration::from_millis(100)));
            }
            let request = flow
                .agent
                .post(auth::TOKEN)
                .config()
                .timeout_global(Some(flow.remaining()?))
                .build();
            let result = auth::response(request.send_form([
                ("client_id", client),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", code),
            ]));
            if let Some(token) = poll_device(result, &mut interval)? {
                return Ok(token);
            }
        }
    }

    fn browser(&self, id: &str, client: &str, flow: &mut Flow<'_>) -> Result<Token, Failure> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| Failure::Invalid)?;
        listener
            .set_nonblocking(true)
            .map_err(|_| Failure::Invalid)?;
        let redirect = format!(
            "http://localhost:{}/",
            listener.local_addr().map_err(|_| Failure::Invalid)?.port()
        );
        let verifier = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        let state = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url =
            Url::parse("https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize")
                .unwrap();
        url.query_pairs_mut().extend_pairs([
            ("client_id", client),
            ("response_type", "code"),
            ("redirect_uri", redirect.as_str()),
            ("scope", auth::SCOPE),
            ("state", &state),
            ("prompt", "select_account"),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ]);
        flow.deadline = self.challenge(
            id,
            "Finish signing in in your browser.",
            600,
            json!({"browserUrl":url.as_str()}),
        )?;
        let code = loop {
            flow.remaining()?;
            match listener.accept() {
                Ok((stream, _)) => {
                    if let Some(result) = callback(stream, &state, &|| flow.remaining().is_ok()) {
                        break result?;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(100))
                }
                Err(_) => return Err(Failure::Invalid),
            }
        };
        drop(listener);
        let request = flow
            .agent
            .post(auth::TOKEN)
            .config()
            .timeout_global(Some(flow.remaining()?))
            .build();
        let (status, data) = auth::response(request.send_form([
            ("client_id", client),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect),
            ("code", &code),
            ("code_verifier", &verifier),
            ("scope", auth::SCOPE),
        ]))?;
        auth::oauth_token(status, &data, "")
    }

    fn save_login(&self, state: &mut State, mut candidate: Account) {
        let login = state.login.as_mut().unwrap();
        login.replace_agent(None);
        if candidate.profile.id.is_empty() {
            if login.reauth.is_some() || !candidate.owns() {
                login.finish(
                    false,
                    "Sign in with a Microsoft account that owns Minecraft: Java Edition.",
                );
            } else {
                login.update("profile", "Choose Minecraft name", 600);
                login.candidate = Some(candidate);
            }
            return;
        }
        if !candidate.valid()
            || !candidate.current_token()
            || candidate.msa.refresh_token.is_empty()
            || candidate.entitlement.is_none()
            || self.client_id().as_deref() != Ok(candidate.client.as_str())
        {
            login.finish(
                false,
                "Microsoft returned invalid Minecraft account data. Start sign-in again.",
            );
            return;
        }
        let id = candidate.id();
        if login
            .reauth
            .as_ref()
            .is_some_and(|target| *target != id || state.store.find(target).is_none())
        {
            login.finish(
                false,
                "Sign in with the Microsoft account for the selected Minecraft profile.",
            );
            return;
        }
        let mut updated = state.store.clone();
        if let Some(index) = updated.index(&id) {
            if state.refreshes.contains_key(&id)
                || state.changes.contains(&id)
                || self.account_in_use(&id)
            {
                login.finish(
                    false,
                    "Wait for the account refresh or game to finish, then sign in again.",
                );
                return;
            }
            candidate.active = updated.accounts[index].active;
            candidate
                .profile
                .id
                .clone_from(&updated.accounts[index].profile.id);
            updated.accounts[index] = candidate;
        } else {
            updated.accounts.push(candidate);
        }
        if login.reauth.is_none() {
            updated.select(&id);
        }
        if updated.save(&self.data).is_err() {
            login.finish(false, SAVE_ERROR);
            return;
        }
        let owned = updated.find(&id).unwrap().owns();
        login.finish(
            true,
            if owned {
                "Microsoft account signed in."
            } else {
                "Microsoft account signed in. Minecraft Java Edition ownership was not found."
            },
        );
        state.publish(updated);
    }

    pub fn accounts_profile_check(&self, params: ProfileName) -> Result<String, String> {
        match self.profile_request(params, false)? {
            ProfileResponse::Availability(status) => Ok(status),
            ProfileResponse::Created(_) => Err(ENDED.into()),
        }
    }

    pub fn accounts_profile_create(&self, params: ProfileName) -> AccountReply {
        match self.profile_request(params, true)? {
            ProfileResponse::Created(snapshot) => Ok(*snapshot),
            ProfileResponse::Availability(_) => Err(ENDED.into()),
        }
    }

    fn profile_request(
        &self,
        params: ProfileName,
        create: bool,
    ) -> Result<ProfileResponse, String> {
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = &self.qa_recovery {
            return fixture.name(&params, create);
        }
        self.profile_request_with(&params, create, Self::profile_response)
    }

    fn profile_request_with(
        &self,
        params: &ProfileName,
        create: bool,
        send: impl FnOnce(&ureq::Agent, &str, &str, bool) -> Result<Value, Failure>,
    ) -> Result<ProfileResponse, String> {
        let id = &params.login_id;
        let name = &params.name;
        let request = Uuid::new_v4();
        let (agent, token) = {
            let mut state = self.account_state()?;
            let login = state
                .current_login(id)
                .filter(|login| login.state == "profile")
                .ok_or(ENDED)?;
            if !valid_name(name, 3) || (create && *name != login.available) {
                return Err("Choose an available Minecraft name first.".into());
            }
            let agent = self
                .http()
                .map_err(|_| "Could not check this name. Try again.")?;
            let token = login.candidate.as_ref().ok_or(ENDED)?.ygg.token.clone();
            login.available.clear();
            login.replace_agent(Some(agent.clone()));
            login.request = Some(request);
            if create {
                login.update("creating", "Choose Minecraft name", 60);
            }
            (agent, token)
        };
        let result = send(&agent, name, &token, create);
        let mut state = self.account_state()?;
        let login = state
            .current_login(id)
            .filter(|login| login.request == Some(request))
            .ok_or(if create {
                PROFILE_FAILURE
            } else {
                "The Minecraft name request was cancelled."
            })?;
        login.request = None;
        login.agent = None;
        if !create {
            let status = result
                .ok()
                .and_then(|v| v["status"].as_str().map(str::to_owned))
                .ok_or("Could not check this name. Try again.")?;
            match status.as_str() {
                "AVAILABLE" => login.available = name.clone(),
                "DUPLICATE" | "NOT_ALLOWED" => {}
                _ => return Err("Could not check this name. Try again.".into()),
            }
            return Ok(ProfileResponse::Availability(status));
        }
        if let Ok(profile) = result.and_then(|data| auth::profile(&data))
            && profile.name == *name
        {
            let mut candidate = login.candidate.take().ok_or(ENDED)?;
            candidate.profile = profile;
            self.save_login(&mut state, candidate);
        } else {
            login.finish(false, PROFILE_FAILURE);
        }
        Ok(ProfileResponse::Created(Box::new(
            state.snapshot(&self.client_id()?),
        )))
    }

    fn profile_response(
        agent: &ureq::Agent,
        name: &str,
        token: &str,
        create: bool,
    ) -> Result<Value, Failure> {
        let authorization = format!("Bearer {token}");
        let timeout = Some(Duration::from_secs(30));
        let response = if create {
            agent
                .post(auth::PROFILE)
                .header("Authorization", authorization)
                .config()
                .timeout_global(timeout)
                .build()
                .send_json(json!({"profileName":name}))
        } else {
            agent
                .get(format!("{}/name/{name}/available", auth::PROFILE))
                .header("Authorization", authorization)
                .config()
                .timeout_global(timeout)
                .build()
                .call()
        };
        let (status, data) = auth::response(response)?;
        if (200..300).contains(&status) {
            Ok(data)
        } else {
            Err(Failure::Invalid)
        }
    }
}

pub(super) fn device_challenge(data: &Value) -> Result<(Value, u64), Failure> {
    let url = data["verification_uri"]
        .as_str()
        .ok_or(Failure::BadChallenge)?;
    if !matches!(
        url,
        "https://www.microsoft.com/link"
            | "https://microsoft.com/link"
            | "https://www.microsoft.com/devicelogin"
            | "https://microsoft.com/devicelogin"
    ) {
        return Err(Failure::BadChallenge);
    }
    let code = data["user_code"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 32
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        .ok_or(Failure::BadChallenge)?;
    let seconds = data["expires_in"]
        .as_u64()
        .filter(|n| (1..=3600).contains(n))
        .ok_or(Failure::BadChallenge)?;
    Ok((json!({"url":url, "userCode":code}), seconds))
}

fn device_interval(data: &Value) -> Result<u64, Failure> {
    match data.get("interval") {
        None => Ok(5),
        Some(value) => match value.as_u64() {
            Some(0) => Ok(5),
            Some(seconds @ 1..=3600) => Ok(seconds),
            _ => Err(Failure::BadChallenge),
        },
    }
}

fn poll_device(
    result: Result<(u16, Value), Failure>,
    interval: &mut u64,
) -> Result<Option<Token>, Failure> {
    let (status, reply) = match result {
        Err(Failure::Timeout) => {
            *interval = interval.saturating_mul(2).min(3600);
            return Ok(None);
        }
        Err(Failure::Offline) => return Ok(None),
        other => other?,
    };
    let error = reply["error"].as_str().unwrap_or_default();
    match error {
        "authorization_pending" => Ok(None),
        "slow_down" => {
            *interval = interval.saturating_add(5).min(3600);
            Ok(None)
        }
        "expired_token" => Err(Failure::CodeExpired),
        "" if reply["error_description"]
            .as_str()
            .is_some_and(|description| !description.is_empty()) =>
        {
            Err(Failure::Invalid)
        }
        "" if status != 200 => Ok(None),
        _ => auth::oauth_token(status, &reply, "").map(Some),
    }
}

fn callback(
    mut stream: TcpStream,
    state: &str,
    alive: &dyn Fn() -> bool,
) -> Option<Result<String, Failure>> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let timeout = Some(Duration::from_millis(100));
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    let mut bytes = [0; 8192];
    let mut size = 0;
    while size < bytes.len() && !bytes[..size].contains(&b'\n') {
        if Instant::now() >= deadline || !alive() {
            return None;
        }
        match stream.read(&mut bytes[size..]) {
            Ok(0) => return None,
            Ok(count) => size += count,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::Interrupted
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => return None,
        }
    }
    if Instant::now() >= deadline || !alive() || !bytes[..size].contains(&b'\n') {
        return None;
    }
    let request = std::str::from_utf8(&bytes[..size]).ok()?.lines().next()?;
    let result = callback_code(request, state);
    let (status, message) = if matches!(result, Some(Ok(_))) {
        (
            "200 OK",
            "You can close this window and return to Sheep Launcher.",
        )
    } else {
        (
            "400 Bad Request",
            "Sign-in could not be completed. Return to Sheep Launcher.",
        )
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{message}",
        message.len()
    );
    result
}

pub(super) fn callback_code(request: &str, state: &str) -> Option<Result<String, Failure>> {
    let target = request.strip_prefix("GET /?")?.split_once(' ')?.0;
    let mut code = None;
    let mut valid_state = false;
    let mut error = false;
    for (key, value) in url::form_urlencoded::parse(target.as_bytes()) {
        match key.as_ref() {
            "state" if value == state && !valid_state => valid_state = true,
            "state" => return None,
            "code" if code.is_none() && !value.is_empty() => code = Some(value.into_owned()),
            "code" => return None,
            "error" => error = true,
            _ => {}
        }
    }
    if !valid_state {
        return None;
    }
    Some(if error {
        Err(Failure::Invalid)
    } else {
        code.ok_or(Failure::Invalid)
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{blocked_request, enabled};
    use super::*;

    #[test]
    fn device_controls_stay_available_until_the_challenge_expires() {
        let (_root, engine) = enabled();
        setup(&engine, "pending");
        let mut state = engine.account_state().unwrap();
        let login = state.login.as_mut().unwrap();
        let now = Instant::now();
        login.deadline = now + Duration::from_secs(2);
        assert_eq!(login.snapshot_at(now).expires_in, None);
        login.challenge = json!({"userCode": "fixture"});
        for (elapsed_ms, seconds) in [
            (0, 2),
            (1, 2),
            (1000, 1),
            (1001, 1),
            (1999, 1),
            (2000, 0),
            (2001, 0),
        ] {
            let snapshot = login.snapshot_at(now + Duration::from_millis(elapsed_ms));
            assert_eq!(
                snapshot.expires_in,
                Some(seconds),
                "elapsed {elapsed_ms} ms"
            );
        }
        login.finish(false, CANCELLED);
        let snapshot = login.snapshot_at(now);
        assert_eq!(snapshot.expires_in, None);
        assert!(snapshot.user_code.is_none());
    }

    #[test]
    fn device_polling_validates_intervals_and_retries_transient_failures() {
        for (value, interval) in [
            (json!({}), 5),
            (json!({"interval":0}), 5),
            (json!({"interval":3600}), 3600),
        ] {
            assert_eq!(device_interval(&value).ok(), Some(interval));
        }
        for invalid in [json!(-1), json!(3601), json!("slow")] {
            assert!(matches!(
                device_interval(&json!({"interval":invalid})),
                Err(Failure::BadChallenge)
            ));
        }
        let mut interval = 5;
        for response in [
            Err(Failure::Offline),
            Ok((503, Value::Null)),
            Ok((400, json!({"error":"authorization_pending"}))),
        ] {
            assert!(matches!(poll_device(response, &mut interval), Ok(None)));
            assert_eq!(interval, 5);
        }
        assert!(matches!(
            poll_device(Err(Failure::Timeout), &mut interval),
            Ok(None)
        ));
        assert_eq!(interval, 10);
        assert!(matches!(
            poll_device(Ok((400, json!({"error":"slow_down"}))), &mut interval),
            Ok(None)
        ));
        assert_eq!(interval, 15);
        assert!(matches!(
            poll_device(Ok((400, json!({"error":"expired_token"}))), &mut interval),
            Err(Failure::CodeExpired)
        ));
        assert!(matches!(
            poll_device(Ok((400, json!({"error":"access_denied"}))), &mut interval),
            Err(Failure::Invalid)
        ));
        assert!(matches!(
            poll_device(
                Ok((
                    200,
                    json!({"access_token":"synthetic","refresh_token":"synthetic","expires_in":3600})
                )),
                &mut interval
            ),
            Ok(Some(_))
        ));
    }

    #[test]
    fn stalled_browser_callback_honors_cancellation_and_total_deadline() {
        for cancel in [true, false] {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let mut browser = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (stream, _) = listener.accept().unwrap();
            browser.write_all(b"GET /?").unwrap();
            let start = Instant::now();
            let checks = std::cell::Cell::new(0);
            assert!(
                callback(stream, "fixture", &|| {
                    checks.set(checks.get() + 1);
                    !cancel || checks.get() < 3
                })
                .is_none()
            );
            assert!(checks.get() >= 3);
            if cancel {
                assert!(start.elapsed() < Duration::from_secs(1));
            } else {
                assert!(start.elapsed() >= Duration::from_secs(2));
                assert!(start.elapsed() < Duration::from_secs(3));
            }
        }
    }

    #[test]
    fn browser_return_accepts_fragmented_requests_on_nonblocking_listeners() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut browser = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        browser
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let (stream, _) = listener.accept().unwrap();
        stream.set_nonblocking(true).unwrap();
        browser.write_all(b"GET /?state=fixture&").unwrap();
        let worker = thread::spawn(move || callback(stream, "fixture", &|| true));
        thread::sleep(Duration::from_millis(30));
        browser.write_all(b"code=example HTTP/1.1\r\n\r\n").unwrap();
        let mut reply = String::new();
        browser.read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 200 OK"));
        assert!(matches!(worker.join().unwrap(), Some(Ok(code)) if code == "example"));
    }

    fn setup(engine: &Engine, state: &'static str) {
        let mut candidate = Account::offline("Fixture");
        candidate.kind = "MSA".into();
        candidate.profile = Default::default();
        candidate.client = "fixture".into();
        candidate.msa.refresh_token = "synthetic".into();
        candidate.ygg.token = "synthetic".into();
        candidate.ygg.exp = Some(time::OffsetDateTime::now_utc().unix_timestamp() + 3600);
        candidate.entitlement = Some(super::super::store::Entitlement {
            owns_minecraft: true,
            can_play_minecraft: true,
        });
        engine.account_state().unwrap().login = Some(Login {
            id: "fixture".into(),
            state,
            status: "Fixture",
            deadline: Instant::now() + Duration::from_secs(60),
            challenge: Value::Null,
            reauth: None,
            candidate: Some(candidate),
            available: "Fixture".into(),
            request: None,
            agent: None,
        });
    }

    fn profile() -> Value {
        json!({"id":"11111111111141118111111111111111","name":"Fixture"})
    }

    #[test]
    fn cancellation_during_profile_creation_reports_unconfirmed_outcome_without_persisting() {
        let (_root, engine) = enabled();
        setup(&engine, "profile");
        let params = ProfileName {
            login_id: "fixture".into(),
            name: "Fixture".into(),
        };
        let result = engine.profile_request_with(&params, true, |agent, _, _, _| {
            blocked_request(agent, || {
                let snapshot = engine.accounts_cancel(params.login_id.clone()).unwrap();
                assert_eq!(snapshot.login.unwrap().status, PROFILE_FAILURE);
            });
            Ok(profile())
        });
        assert_eq!(result.err().unwrap(), PROFILE_FAILURE);
        assert!(!engine.data.join("accounts.json").exists());
        assert!(engine.account_snapshot().unwrap().accounts.is_empty());
    }

    #[test]
    fn completed_profile_creation_remains_successful_after_late_cancellation() {
        let (_root, engine) = enabled();
        setup(&engine, "profile");
        let params = ProfileName {
            login_id: "fixture".into(),
            name: "Fixture".into(),
        };
        let result = engine
            .profile_request_with(&params, true, |_, _, _, _| Ok(profile()))
            .unwrap();
        let ProfileResponse::Created(snapshot) = result else {
            panic!()
        };
        assert_eq!(snapshot.login.unwrap().state, "success");
        assert_eq!(snapshot.accounts.len(), 1);
        let latest = engine.accounts_cancel(params.login_id.clone()).unwrap();
        assert_eq!(latest.login.unwrap().state, "success");
        assert_eq!(latest.active_id, snapshot.active_id);
    }

    #[test]
    fn cancelling_a_pending_login_interrupts_its_transport() {
        let (_root, engine) = enabled();
        setup(&engine, "pending");
        let agent = engine.http().unwrap();
        engine
            .account_state()
            .unwrap()
            .login
            .as_mut()
            .unwrap()
            .replace_agent(Some(agent.clone()));
        blocked_request(&agent, || {
            let snapshot = engine.accounts_cancel("fixture".into()).unwrap();
            assert_eq!(snapshot.login.unwrap().status, CANCELLED);
        });
        assert!(
            engine
                .account_state()
                .unwrap()
                .login
                .as_ref()
                .unwrap()
                .agent
                .is_none()
        );
    }

    #[test]
    fn superseded_name_requests_cannot_restore_stale_availability() {
        let (_root, engine) = enabled();
        setup(&engine, "profile");
        let params = ProfileName {
            login_id: "fixture".into(),
            name: "Fixture".into(),
        };
        let result = engine.profile_request_with(&params, false, |agent, _, _, _| {
            blocked_request(agent, || {
                let result = engine
                    .profile_request_with(&params, false, |_, _, _, _| {
                        Ok(json!({"status":"DUPLICATE"}))
                    })
                    .unwrap();
                assert!(
                    matches!(result, ProfileResponse::Availability(status) if status == "DUPLICATE")
                );
            });
            Ok(json!({"status":"AVAILABLE"}))
        });
        assert!(result.is_err());
        assert!(
            engine
                .profile_request_with(&params, true, |_, _, _, _| panic!())
                .is_err()
        );
        assert!(!engine.data.join("accounts.json").exists());
    }
}
