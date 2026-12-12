mod browser;

use super::{
    Account, Accounts, Session,
    vault::{Native, Vault},
};
use crate::{
    api::microsoft::{
        ApiError, ApiStage, DeviceCodePoll, LIVE_CLIENT_ID, LIVE_SCOPE, MicrosoftApi, OAUTH_SCOPE,
        OAuthTokens, Secret, UserClaim, XboxToken, valid_token,
    },
    config::env,
    download::Cancellation,
    game_directory::GameDirectory,
};
use reqwest::Url;
use std::{
    fmt, io,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

pub(crate) use browser::open_url;

const LIVE_REFRESH_PREFIX: &str = "live:";
const EXPIRY_MARGIN: Duration = Duration::from_secs(30);
const MIN_POLL_INTERVAL: Duration = Duration::from_secs(1);
const MAX_POLL_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Browser,
    DeviceCode,
    Microsoft,
    Xbox,
    Minecraft,
    Ownership,
    Profile,
    Saving,
}

impl Stage {
    pub fn status(self) -> &'static str {
        match self {
            Self::Browser => "Finish signing in in your browser…",
            Self::DeviceCode => "Waiting for Microsoft device code verification…",
            Self::Microsoft => "Confirming Microsoft sign-in…",
            Self::Xbox => "Signing in to Xbox…",
            Self::Minecraft => "Signing in to Minecraft Services…",
            Self::Ownership => "Checking Minecraft Java Edition ownership…",
            Self::Profile => "Loading your Minecraft profile…",
            Self::Saving => "Saving your Microsoft account securely…",
        }
    }

    fn service(self) -> &'static str {
        match self {
            Self::Microsoft | Self::Browser | Self::DeviceCode | Self::Saving => "Microsoft",
            Self::Xbox => "Xbox services",
            Self::Minecraft | Self::Ownership | Self::Profile => "Minecraft Services",
        }
    }
}

impl From<ApiStage> for Stage {
    fn from(stage: ApiStage) -> Self {
        match stage {
            ApiStage::Microsoft => Self::Microsoft,
            ApiStage::Xbox => Self::Xbox,
            ApiStage::Minecraft => Self::Minecraft,
            ApiStage::Ownership => Self::Ownership,
            ApiStage::Profile => Self::Profile,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceCodeInfo {
    pub user_code: String,
    pub verification_uri: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInProgress {
    Stage(Stage),
    DeviceCode(DeviceCodeInfo),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    MissingClientId,
    InvalidClientId,
    Random,
    OpenBrowser,
    BrowserCallback,
    CallbackTimeout,
    DeviceCodeExpired,
    Cancelled,
    Authorization,
    Network(Stage),
    Response(Stage),
    Rejected(Stage, u16),
    XboxProfile,
    XboxRegion,
    XboxAge,
    AppRegistration,
    NoOwnership,
    NoProfile,
    WrongProfile,
    SignInAgain,
    VaultUnavailable,
    VaultCapacity,
    VaultCorrupt,
    AccountFile(io::ErrorKind),
    Worker,
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::AccountFile(error.kind())
    }
}

impl From<ApiError> for Error {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::Network(stage) => Self::Network(stage.into()),
            ApiError::Response(stage) => Self::Response(stage.into()),
            ApiError::Rejected {
                stage,
                status,
                error,
                xbox_error,
            } => match (stage, status) {
                (ApiStage::Microsoft, _) if error.as_deref() == Some("invalid_grant") => {
                    Self::SignInAgain
                }
                (ApiStage::Xbox, _) => match xbox_error {
                    Some(2148916233) => Self::XboxProfile,
                    Some(2148916235) => Self::XboxRegion,
                    Some(2148916236..=2148916238) => Self::XboxAge,
                    _ => Self::Rejected(Stage::Xbox, status),
                },
                (ApiStage::Minecraft, 403) => Self::AppRegistration,
                (ApiStage::Profile, 404) => Self::NoProfile,
                (ApiStage::Ownership | ApiStage::Profile, 401) => Self::SignInAgain,
                _ => Self::Rejected(stage.into(), status),
            },
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingClientId | Self::InvalidClientId => {
                let problem = match self {
                    Self::MissingClientId => {
                        "Microsoft sign-in requires an Application (client) ID."
                    }
                    _ => "AVERION_MICROSOFT_CLIENT_ID must be a hyphenated UUID.",
                };
                write!(
                    f,
                    "{problem} Set AVERION_MICROSOFT_CLIENT_ID to the ID of a Microsoft Entra desktop app registered for personal Microsoft accounts, with the {} redirect URI and Minecraft Java Game Service API approval. Then restart Averion. See README for setup.",
                    callback_origin()
                )
            }
            Self::Random => f.write_str("Could not generate secure Microsoft sign-in values."),
            Self::OpenBrowser => f.write_str(
                "Could not open the default web browser. Check your system’s default browser and try again.",
            ),
            Self::BrowserCallback => f.write_str(
                "Could not open or use the local Microsoft sign-in callback. Check that localhost is available and try again.",
            ),
            Self::CallbackTimeout => write!(
                f,
                "Averion did not receive the Microsoft sign-in callback. Check the browser for errors and confirm that {} is registered as a desktop redirect URI, then try again.",
                callback_origin()
            ),
            Self::DeviceCodeExpired => {
                f.write_str("The Microsoft device code expired before sign-in completed. Try again.")
            }
            Self::Cancelled => f.write_str("Microsoft sign-in cancelled."),
            Self::Authorization => {
                f.write_str("Microsoft declined sign-in. Check the app registration and try again.")
            }
            Self::Network(stage) => write!(
                f,
                "Could not reach {}. Check your network connection and try again.",
                stage.service()
            ),
            Self::Response(stage) => {
                write!(f, "{} returned invalid authentication data.", stage.service())
            }
            Self::Rejected(stage, status) => {
                write!(f, "{} rejected the request (HTTP {status}).", stage.service())
            }
            Self::XboxProfile => f.write_str(
                "This Microsoft account needs an Xbox profile. Sign in at xbox.com to create one.",
            ),
            Self::XboxRegion => {
                f.write_str("Xbox services are unavailable in this account’s region.")
            }
            Self::XboxAge => {
                f.write_str("Xbox requires family settings or age verification for this account.")
            }
            Self::AppRegistration => f.write_str(
                "Minecraft Services rejected this application. Check its Minecraft Java API approval.",
            ),
            Self::NoOwnership => {
                f.write_str("This account does not have a Minecraft Java Edition entitlement.")
            }
            Self::NoProfile => {
                f.write_str("Create your Minecraft Java profile on minecraft.net and sign in again.")
            }
            Self::WrongProfile => f.write_str(
                "This sign-in returned a different Minecraft profile. Sign in again with the intended account.",
            ),
            Self::SignInAgain => f.write_str(
                "Your Microsoft session has expired or was revoked. Sign in again in Accounts.",
            ),
            Self::VaultUnavailable => f.write_str(
                "Secure credential storage is unavailable. Unlock or start your OS credential service and try again.",
            ),
            Self::VaultCapacity => {
                f.write_str("The OS credential store could not fit the Microsoft refresh token.")
            }
            Self::VaultCorrupt => f.write_str(
                "Saved Microsoft sign-in data could not be read. Sign in again in Accounts.",
            ),
            Self::AccountFile(kind) => write!(f, "Could not update saved accounts ({kind})."),
            Self::Worker => f.write_str("Could not finish the account operation."),
        }
    }
}

/// The registered redirect origin, e.g. the part of the callback template
/// before the `{port}` placeholder.
fn callback_origin() -> &'static str {
    let template = env::get("AVERION_MS_CALLBACK_URL");
    template.split('{').next().unwrap_or(template)
}

pub(crate) fn live_authorize_url() -> String {
    let mut url = Url::parse(env::get("AVERION_MS_LIVE_AUTHORIZE_URL"))
        .expect("valid live authorization URL");
    url.query_pairs_mut().extend_pairs([
        ("client_id", LIVE_CLIENT_ID),
        ("response_type", "code"),
        ("redirect_uri", env::get("AVERION_MS_LIVE_REDIRECT_URI")),
        ("scope", LIVE_SCOPE),
        ("prompt", "select_account"),
    ]);
    url.into()
}

pub(crate) fn extract_live_code(input: &str) -> Result<Zeroizing<String>, Error> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Error::Authorization);
    }
    let parsed = if trimmed.contains("://") {
        Url::parse(trimmed).ok()
    } else if trimmed.starts_with('?') || trimmed.contains("code=") || trimmed.contains("error=") {
        let query = trimmed.strip_prefix('?').unwrap_or(trimmed);
        Url::parse(&format!(
            "{}?{query}",
            env::get("AVERION_MS_LIVE_REDIRECT_URI")
        ))
        .ok()
    } else {
        None
    };
    if let Some(url) = parsed {
        let mut code = None;
        let mut error = None;
        for (key, value) in url.query_pairs() {
            match key.as_ref() {
                "code" if !value.is_empty() => {
                    code = Some(Zeroizing::new(value.into_owned()));
                }
                "error" if !value.is_empty() => {
                    error = Some(value.into_owned());
                }
                _ => {}
            }
        }
        if let Some(err) = error {
            return Err(if err == "access_denied" {
                Error::Cancelled
            } else {
                Error::Authorization
            });
        }
        return code
            .filter(|value| valid_token(value))
            .ok_or(Error::Authorization);
    }
    if valid_token(trimmed) {
        Ok(Zeroizing::new(trimmed.to_owned()))
    } else {
        Err(Error::Authorization)
    }
}

pub(crate) fn client_id() -> Result<String, Error> {
    let runtime = std::env::var_os(env::MICROSOFT_CLIENT_ID);
    // The process environment wins over the embedded `.env`, the embedded
    // `.env` over the build-time default, matching the documented precedence.
    let from_file = runtime
        .is_none()
        .then(|| env::optional(env::MICROSOFT_CLIENT_ID))
        .flatten()
        .map(std::ffi::OsStr::new);
    resolve_client_id(
        runtime.as_deref().or(from_file),
        option_env!("AVERION_MICROSOFT_CLIENT_ID"),
    )
}

fn resolve_client_id(
    runtime: Option<&std::ffi::OsStr>,
    build: Option<&str>,
) -> Result<String, Error> {
    let value = match runtime {
        Some(runtime) => runtime.to_str().ok_or(Error::InvalidClientId)?,
        None => build.ok_or(Error::MissingClientId)?,
    };
    super::canonical_uuid(value)
        .filter(|_| value.len() == 36)
        .ok_or(Error::InvalidClientId)
}

fn validate_xbox_user(token: &XboxToken) -> Result<&UserClaim, Error> {
    match token.claims.xui.as_slice() {
        [user]
            if !user.uhs.is_empty()
                && user.uhs.len() <= 32
                && user.uhs.bytes().all(|byte| byte.is_ascii_alphanumeric())
                && user.xid.len() <= 20
                && user.xid.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            Ok(user)
        }
        _ => Err(Error::Response(Stage::Xbox)),
    }
}

struct Verified {
    account: Account,
    token: Secret,
    expires_at: Instant,
    xuid: String,
}

impl Verified {
    fn session(self, client_id: &str) -> Result<Session, Error> {
        if self.expires_at.saturating_duration_since(Instant::now()) <= EXPIRY_MARGIN {
            return Err(Error::Response(Stage::Minecraft));
        }
        Ok(Session {
            player_name: self.account.name,
            uuid: self.account.uuid,
            access_token: self.token.0,
            user_type: "msa",
            client_id: client_id.to_owned(),
            xuid: self.xuid,
        })
    }
}

struct Services {
    api: MicrosoftApi,
}

impl Services {
    fn new() -> Result<Self, Error> {
        Ok(Self {
            api: MicrosoftApi::new()?,
        })
    }

    async fn exchange(
        &self,
        client_id: &str,
        grant: &[(&str, &str)],
    ) -> Result<OAuthTokens, Error> {
        let tokens = self.api.exchange_token(client_id, grant).await?;
        expiration(
            tokens.expires_in,
            &tokens.token_type,
            Stage::Microsoft,
            Instant::now(),
        )?;
        Ok(tokens)
    }

    async fn exchange_live(&self, grant: &[(&str, &str)]) -> Result<OAuthTokens, Error> {
        let tokens = self.api.exchange_live_token(grant).await?;
        expiration(
            tokens.expires_in,
            &tokens.token_type,
            Stage::Microsoft,
            Instant::now(),
        )?;
        Ok(tokens)
    }

    async fn device_code_sign_in(
        &self,
        client_id: &str,
        cancel: &Cancellation,
        mut progress: impl FnMut(SignInProgress),
    ) -> Result<OAuthTokens, Error> {
        let prompt = self.api.request_device_code(client_id).await?;
        let deadline = Instant::now() + Duration::from_secs(prompt.expires_in);
        let mut interval =
            Duration::from_secs(prompt.interval).clamp(MIN_POLL_INTERVAL, MAX_POLL_INTERVAL);
        progress(SignInProgress::DeviceCode(DeviceCodeInfo {
            user_code: prompt.user_code,
            verification_uri: prompt.verification_uri,
        }));
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(Error::DeviceCodeExpired);
            }
            let wait = interval.min(deadline.saturating_duration_since(now));
            cancel
                .wait(tokio::time::sleep(wait))
                .await
                .map_err(|_| Error::Cancelled)?;
            match self
                .api
                .poll_device_code(client_id, prompt.device_code.0.as_str())
                .await?
            {
                DeviceCodePoll::Ready(tokens) => {
                    expiration(
                        tokens.expires_in,
                        &tokens.token_type,
                        Stage::Microsoft,
                        Instant::now(),
                    )?;
                    return Ok(tokens);
                }
                DeviceCodePoll::Pending => {}
                DeviceCodePoll::SlowDown => {
                    interval = (interval + Duration::from_secs(5)).min(MAX_POLL_INTERVAL);
                }
                DeviceCodePoll::Declined => return Err(Error::Cancelled),
                DeviceCodePoll::Expired => return Err(Error::DeviceCodeExpired),
            }
        }
    }

    async fn verify(
        &self,
        oauth_access: &Secret,
        mut progress: impl FnMut(Stage),
    ) -> Result<Verified, Error> {
        progress(Stage::Xbox);
        let user = self.api.authenticate_xbox(oauth_access.0.as_str()).await?;
        let xsts = self.api.authorize_xsts(user.token.0.as_str()).await?;
        let claim = validate_xbox_user(&xsts)?;
        let xbox_user = validate_xbox_user(&user)?;
        if claim.uhs != xbox_user.uhs {
            return Err(Error::Response(Stage::Xbox));
        }

        progress(Stage::Minecraft);
        let issued_at = Instant::now();
        let game = self
            .api
            .login_minecraft(&claim.uhs, xsts.token.0.as_str())
            .await?;
        let expires_at = expiration(
            game.expires_in,
            &game.token_type,
            Stage::Minecraft,
            issued_at,
        )?;

        progress(Stage::Ownership);
        let entitlements = self
            .api
            .fetch_entitlements(game.access_token.0.as_str())
            .await?;
        if !entitlements
            .items
            .iter()
            .any(|item| matches!(item.name.as_str(), "game_minecraft" | "product_minecraft"))
        {
            return Err(Error::NoOwnership);
        }

        progress(Stage::Profile);
        let profile = self.api.fetch_profile(game.access_token.0.as_str()).await?;
        let account =
            Account::microsoft(profile.name, &profile.id).ok_or(Error::Response(Stage::Profile))?;
        Ok(Verified {
            account,
            token: game.access_token,
            expires_at,
            xuid: if claim.xid.is_empty() {
                xbox_user.xid.clone()
            } else {
                claim.xid.clone()
            },
        })
    }
}

fn expiration(
    seconds: u64,
    token_type: &str,
    stage: Stage,
    issued_at: Instant,
) -> Result<Instant, Error> {
    if !token_type.eq_ignore_ascii_case("bearer") || Duration::from_secs(seconds) <= EXPIRY_MARGIN {
        return Err(Error::Response(stage));
    }
    issued_at
        .checked_add(Duration::from_secs(seconds))
        .ok_or(Error::Response(stage))
}

pub(crate) async fn sign_in(
    client_id: &str,
    cancel: Cancellation,
    mut progress: impl FnMut(SignInProgress),
) -> Result<Accounts, Error> {
    let (account, refresh) = cancel
        .wait(async {
            let browser = browser::Browser::bind().await?;
            let code = browser
                .authorize(client_id, || {
                    progress(SignInProgress::Stage(Stage::Browser))
                })
                .await?;
            progress(SignInProgress::Stage(Stage::Microsoft));
            let services = Services::new()?;
            let tokens = services
                .exchange(
                    client_id,
                    &[
                        ("grant_type", "authorization_code"),
                        ("code", &code),
                        ("redirect_uri", browser.redirect()),
                        ("code_verifier", browser.verifier()),
                    ],
                )
                .await?;
            complete_oauth_sign_in(&services, tokens, |stage| {
                progress(SignInProgress::Stage(stage))
            })
            .await
        })
        .await
        .map_err(|_| Error::Cancelled)??;
    persist_account(account, refresh, &cancel, |stage| {
        progress(SignInProgress::Stage(stage))
    })
    .await
}

pub(crate) async fn sign_in_with_device_code(
    client_id: &str,
    cancel: Cancellation,
    mut progress: impl FnMut(SignInProgress),
) -> Result<Accounts, Error> {
    let (account, refresh) = cancel
        .wait(async {
            progress(SignInProgress::Stage(Stage::DeviceCode));
            let services = Services::new()?;
            let tokens = services
                .device_code_sign_in(client_id, &cancel, &mut progress)
                .await?;
            progress(SignInProgress::Stage(Stage::Microsoft));
            complete_oauth_sign_in(&services, tokens, |stage| {
                progress(SignInProgress::Stage(stage))
            })
            .await
        })
        .await
        .map_err(|_| Error::Cancelled)??;
    persist_account(account, refresh, &cancel, |stage| {
        progress(SignInProgress::Stage(stage))
    })
    .await
}

pub(crate) async fn sign_in_with_live_code(
    input: &str,
    cancel: Cancellation,
    mut progress: impl FnMut(SignInProgress),
) -> Result<Accounts, Error> {
    let code = extract_live_code(input)?;
    let (account, refresh) = cancel
        .wait(async {
            progress(SignInProgress::Stage(Stage::Microsoft));
            let services = Services::new()?;
            let tokens = services
                .exchange_live(&[
                    ("grant_type", "authorization_code"),
                    ("code", code.as_str()),
                ])
                .await?;
            let (account, refresh) = complete_oauth_sign_in(&services, tokens, |stage| {
                progress(SignInProgress::Stage(stage))
            })
            .await?;
            let prefixed = Secret(Zeroizing::new(format!(
                "{LIVE_REFRESH_PREFIX}{}",
                refresh.0.as_str()
            )));
            Ok::<_, Error>((account, prefixed))
        })
        .await
        .map_err(|_| Error::Cancelled)??;
    persist_account(account, refresh, &cancel, |stage| {
        progress(SignInProgress::Stage(stage))
    })
    .await
}

async fn complete_oauth_sign_in(
    services: &Services,
    tokens: OAuthTokens,
    progress: impl FnMut(Stage),
) -> Result<(Account, Secret), Error> {
    let refresh = tokens
        .refresh_token
        .ok_or(Error::Response(Stage::Microsoft))?;
    let verified = services.verify(&tokens.access_token, progress).await?;
    Ok((verified.account, refresh))
}

async fn persist_account(
    account: Account,
    refresh: Secret,
    cancel: &Cancellation,
    mut progress: impl FnMut(Stage),
) -> Result<Accounts, Error> {
    cancel.check().map_err(|_| Error::Cancelled)?;
    progress(Stage::Saving);
    blocking(move || {
        let directory = GameDirectory::discover()?;
        save_verified(&directory, &Native, account, &refresh.0)
    })
    .await
}

fn save_verified(
    directory: &GameDirectory,
    vault: &impl Vault,
    account: Account,
    refresh: &str,
) -> Result<Accounts, Error> {
    let _lock = directory.lock_accounts()?;
    let mut accounts = super::load(directory)?;
    let new_account = accounts.index_of(&account).is_none();
    let uuid = account.uuid.clone();
    accounts.insert(account)?;
    vault.write(&uuid, refresh)?;
    if let Err(error) = super::write(directory, &accounts) {
        if new_account {
            let _ = vault.remove(&uuid);
        }
        return Err(error.into());
    }
    Ok(accounts)
}

pub(crate) async fn launch_session(
    directory: &GameDirectory,
    account: Account,
) -> Result<Session, Error> {
    if let Some(session) = account.offline_session() {
        return Ok(session);
    }
    let uuid = account.uuid.clone();
    let directory = directory.clone();
    let (lock, refresh) = blocking({
        let uuid = uuid.clone();
        let directory = directory.clone();
        move || {
            let lock = directory.lock_accounts()?;
            if super::load(&directory)?
                .active()
                .is_none_or(|active| !active.same_identity(&account))
            {
                return Err(Error::WrongProfile);
            }
            Ok((lock, Native.read(&uuid)?))
        }
    })
    .await?;
    let services = Services::new()?;
    let (verified, rotated, session_client_id) = if let Some(live_refresh) =
        refresh.strip_prefix(LIVE_REFRESH_PREFIX)
    {
        let (verified, rotated) = refresh_live_session(&services, &uuid, live_refresh).await?;
        let rotated = rotated.map(|secret| {
            Secret(Zeroizing::new(format!(
                "{LIVE_REFRESH_PREFIX}{}",
                secret.0.as_str()
            )))
        });
        (verified, rotated, LIVE_CLIENT_ID.to_owned())
    } else {
        let client_id = client_id()?;
        let (verified, rotated) = refresh_session(&services, &client_id, &uuid, &refresh).await?;
        (verified, rotated, client_id)
    };
    let profile = verified.account.clone();
    let session = verified.session(&session_client_id)?;
    blocking(move || {
        let _lock = lock;
        if let Some(rotated) = rotated {
            Native.write(&uuid, &rotated.0)?;
        }
        let mut accounts = super::load(&directory)?;
        let index = accounts.index_of(&profile).ok_or(Error::WrongProfile)?;
        if accounts.entries[index] != profile {
            accounts.entries[index] = profile;
            super::write(&directory, &accounts)?;
        }
        Ok(())
    })
    .await?;
    Ok(session)
}

async fn refresh_live_session(
    services: &Services,
    uuid: &str,
    refresh: &str,
) -> Result<(Verified, Option<Secret>), Error> {
    if !valid_token(refresh) {
        return Err(Error::SignInAgain);
    }
    let tokens = services
        .exchange_live(&[("grant_type", "refresh_token"), ("refresh_token", refresh)])
        .await?;
    let verified = services.verify(&tokens.access_token, |_| {}).await?;
    if verified.account.uuid != uuid {
        return Err(Error::WrongProfile);
    }
    Ok((verified, tokens.refresh_token))
}

async fn refresh_session(
    services: &Services,
    client_id: &str,
    uuid: &str,
    refresh: &str,
) -> Result<(Verified, Option<Secret>), Error> {
    if !valid_token(refresh) {
        return Err(Error::SignInAgain);
    }
    let tokens = services
        .exchange(
            client_id,
            &[("grant_type", "refresh_token"), ("refresh_token", refresh)],
        )
        .await?;
    let verified = services.verify(&tokens.access_token, |_| {}).await?;
    if verified.account.uuid != uuid {
        return Err(Error::WrongProfile);
    }
    Ok((verified, tokens.refresh_token))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Error::Worker)?
}

#[cfg(test)]
mod tests;
