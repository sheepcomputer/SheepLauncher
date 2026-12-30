use std::fmt;

pub struct AccountSnapshot {
    pub sequence: u64,
    pub configured: bool,
    pub accounts: Vec<ProfileSummary>,
    pub active_id: String,
    pub login: Option<SignInProgress>,
    pub provider: Option<&'static str>,
}

impl fmt::Debug for AccountSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountSnapshot")
            .field("count", &self.accounts.len())
            .field("signing_in", &self.login.is_some())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Default)]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub owns_minecraft: bool,
    pub offline: bool,
    pub launch_eligible: bool,
    pub status: Option<String>,
    pub skin: Option<Vec<u8>>,
    pub face_bgra: Option<Vec<u8>>,
    pub skin_variant: Option<String>,
    pub capes: Vec<CapeSummary>,
}

#[derive(Clone)]
pub struct CapeSummary {
    pub id: String,
    pub name: String,
    pub active: bool,
}

#[derive(Clone)]
#[cfg_attr(
    feature = "qa-fixtures",
    derive(serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct SignInProgress {
    pub id: String,
    pub state: String,
    pub status: String,
    pub url: Option<String>,
    pub browser_url: Option<String>,
    pub user_code: Option<String>,
    pub expires_in: Option<i64>,
}

pub(crate) enum ProfileResponse {
    Availability(String),
    Created(Box<AccountSnapshot>),
}
