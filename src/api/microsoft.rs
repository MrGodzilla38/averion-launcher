use super::client::Https;
use reqwest::{RequestBuilder, StatusCode, Url, header::ACCEPT};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use std::time::Duration;
use zeroize::Zeroizing;

pub(crate) const AUTHORIZE_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
pub(crate) const OAUTH_SCOPE: &str = "XboxLive.signin offline_access";
pub(crate) const LIVE_AUTHORIZE_URL: &str = "https://login.live.com/oauth20_authorize.srf";
pub(crate) const LIVE_REDIRECT_URI: &str = "https://login.live.com/oauth20_desktop.srf";
pub(crate) const LIVE_CLIENT_ID: &str = "00000000402b5328";
pub(crate) const LIVE_SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const DEVICE_CODE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const RESPONSE_LIMIT: usize = 256 * 1024;
const TOKEN_LIMIT: usize = 32 * 1024;
const VERIFICATION_HOSTS: &[&str] = &[
    "microsoft.com",
    "www.microsoft.com",
    "login.microsoftonline.com",
];

#[derive(Clone)]
pub(crate) struct Endpoints {
    pub oauth: String,
    pub live_token: String,
    pub device_code: String,
    pub xbox: String,
    pub xsts: String,
    pub minecraft: String,
    pub entitlements: String,
    pub profile: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            oauth: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token".into(),
            live_token: "https://login.live.com/oauth20_token.srf".into(),
            device_code: "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode"
                .into(),
            xbox: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            minecraft: "https://api.minecraftservices.com/authentication/login_with_xbox".into(),
            entitlements: "https://api.minecraftservices.com/entitlements/mcstore".into(),
            profile: "https://api.minecraftservices.com/minecraft/profile".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApiStage {
    Microsoft,
    Xbox,
    Minecraft,
    Ownership,
    Profile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ApiError {
    Network(ApiStage),
    Response(ApiStage),
    Rejected {
        stage: ApiStage,
        status: u16,
        error: Option<String>,
        xbox_error: Option<u64>,
    },
}

#[derive(Deserialize)]
pub(crate) struct Secret(#[serde(deserialize_with = "deserialize_secret")] pub Zeroizing<String>);

fn deserialize_secret<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Zeroizing<String>, D::Error> {
    let value = Zeroizing::new(String::deserialize(deserializer)?);
    if valid_token(&value) {
        Ok(value)
    } else {
        Err(serde::de::Error::custom("invalid token"))
    }
}

pub(crate) fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= TOKEN_LIMIT
        && value.bytes().all(|byte| byte.is_ascii_graphic())
}

#[derive(Deserialize)]
pub(crate) struct OAuthTokens {
    pub access_token: Secret,
    pub refresh_token: Option<Secret>,
    pub token_type: String,
    pub expires_in: u64,
}

#[derive(Deserialize)]
pub(crate) struct DeviceCodeResponse {
    pub device_code: Secret,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    #[serde(default = "default_device_interval")]
    pub interval: u64,
}

fn default_device_interval() -> u64 {
    5
}

pub(crate) enum DeviceCodePoll {
    Ready(OAuthTokens),
    Pending,
    SlowDown,
    Declined,
    Expired,
}

#[derive(Deserialize)]
pub(crate) struct XboxToken {
    #[serde(rename = "Token")]
    pub token: Secret,
    #[serde(rename = "DisplayClaims")]
    pub claims: Claims,
}

#[derive(Deserialize)]
pub(crate) struct Claims {
    pub xui: Vec<UserClaim>,
}

#[derive(Deserialize)]
pub(crate) struct UserClaim {
    pub uhs: String,
    #[serde(default)]
    pub xid: String,
}

#[derive(Deserialize)]
pub(crate) struct GameToken {
    pub access_token: Secret,
    pub token_type: String,
    pub expires_in: u64,
}

#[derive(Deserialize)]
pub(crate) struct Entitlements {
    pub items: Vec<Entitlement>,
}

#[derive(Deserialize)]
pub(crate) struct Entitlement {
    pub name: String,
}

#[derive(Deserialize)]
pub(crate) struct Profile {
    pub id: String,
    pub name: String,
}

#[derive(Default, Deserialize)]
struct RejectionBody {
    error: Option<String>,
    #[serde(rename = "XErr")]
    xbox_error: Option<u64>,
}

pub(crate) struct MicrosoftApi {
    client: reqwest::Client,
    endpoints: Endpoints,
}

impl MicrosoftApi {
    pub(crate) fn new() -> Result<Self, ApiError> {
        Ok(Self {
            client: Https::default()
                .client()
                .map_err(|_| ApiError::Network(ApiStage::Microsoft))?
                .clone(),
            endpoints: Endpoints::default(),
        })
    }

    #[cfg(test)]
    pub(crate) fn with_endpoints(client: reqwest::Client, endpoints: Endpoints) -> Self {
        Self { client, endpoints }
    }

    pub(crate) async fn exchange_token(
        &self,
        client_id: &str,
        grant: &[(&str, &str)],
    ) -> Result<OAuthTokens, ApiError> {
        let mut form = vec![("client_id", client_id), ("scope", OAUTH_SCOPE)];
        form.extend_from_slice(grant);
        request_json(
            self.client
                .post(&self.endpoints.oauth)
                .header(ACCEPT, "application/json")
                .form(&form),
            ApiStage::Microsoft,
        )
        .await
    }

    pub(crate) async fn exchange_live_token(
        &self,
        grant: &[(&str, &str)],
    ) -> Result<OAuthTokens, ApiError> {
        let mut form = vec![
            ("client_id", LIVE_CLIENT_ID),
            ("redirect_uri", LIVE_REDIRECT_URI),
            ("scope", LIVE_SCOPE),
        ];
        form.extend_from_slice(grant);
        request_json(
            self.client
                .post(&self.endpoints.live_token)
                .header(ACCEPT, "application/json")
                .form(&form),
            ApiStage::Microsoft,
        )
        .await
    }

    pub(crate) async fn request_device_code(
        &self,
        client_id: &str,
    ) -> Result<DeviceCodeResponse, ApiError> {
        let form = [("client_id", client_id), ("scope", OAUTH_SCOPE)];
        let response: DeviceCodeResponse = request_json(
            self.client
                .post(&self.endpoints.device_code)
                .header(ACCEPT, "application/json")
                .form(&form),
            ApiStage::Microsoft,
        )
        .await?;
        validate_device_code(&response)?;
        Ok(response)
    }

    pub(crate) async fn poll_device_code(
        &self,
        client_id: &str,
        device_code: &str,
    ) -> Result<DeviceCodePoll, ApiError> {
        let form = [
            ("grant_type", DEVICE_CODE_GRANT),
            ("client_id", client_id),
            ("device_code", device_code),
        ];
        let (status, bytes) = request_raw(
            self.client
                .post(&self.endpoints.oauth)
                .header(ACCEPT, "application/json")
                .form(&form),
            ApiStage::Microsoft,
        )
        .await?;
        if status.is_success() {
            let tokens = serde_json::from_slice::<OAuthTokens>(&bytes)
                .map_err(|_| ApiError::Response(ApiStage::Microsoft))?;
            return Ok(DeviceCodePoll::Ready(tokens));
        }
        let body = serde_json::from_slice::<RejectionBody>(&bytes).unwrap_or_default();
        if status == StatusCode::BAD_REQUEST {
            match body.error.as_deref() {
                Some("authorization_pending") => return Ok(DeviceCodePoll::Pending),
                Some("slow_down") => return Ok(DeviceCodePoll::SlowDown),
                Some("authorization_declined") => return Ok(DeviceCodePoll::Declined),
                Some("expired_token") => return Ok(DeviceCodePoll::Expired),
                _ => {}
            }
        }
        Err(ApiError::Rejected {
            stage: ApiStage::Microsoft,
            status: status.as_u16(),
            error: body.error,
            xbox_error: body.xbox_error,
        })
    }

    pub(crate) async fn authenticate_xbox(
        &self,
        oauth_access: &str,
    ) -> Result<XboxToken, ApiError> {
        let tickets = [
            Zeroizing::new(format!("d={oauth_access}")),
            Zeroizing::new(oauth_access.to_owned()),
            Zeroizing::new(format!("t={oauth_access}")),
        ];
        for (index, ticket) in tickets.iter().enumerate() {
            let (status, bytes) = request_raw(
                self.client
                    .post(&self.endpoints.xbox)
                    .header(ACCEPT, "application/json")
                    .header("x-xbl-contract-version", "1")
                    .json(&json!({
                        "Properties": {
                            "AuthMethod": "RPS",
                            "SiteName": "user.auth.xboxlive.com",
                            "RpsTicket": ticket.as_str()
                        },
                        "RelyingParty": "http://auth.xboxlive.com",
                        "TokenType": "JWT"
                    })),
                ApiStage::Xbox,
            )
            .await?;
            if status.is_success() {
                return serde_json::from_slice(&bytes)
                    .map_err(|_| ApiError::Response(ApiStage::Xbox));
            }
            if status != StatusCode::UNAUTHORIZED || index + 1 == tickets.len() {
                return Err(rejected(ApiStage::Xbox, status, &bytes));
            }
        }
        Err(ApiError::Response(ApiStage::Xbox))
    }

    pub(crate) async fn authorize_xsts(&self, xbl_token: &str) -> Result<XboxToken, ApiError> {
        request_json(
            self.client
                .post(&self.endpoints.xsts)
                .header(ACCEPT, "application/json")
                .header("x-xbl-contract-version", "1")
                .json(&json!({
                    "Properties": {
                        "SandboxId": "RETAIL",
                        "UserTokens": [xbl_token]
                    },
                    "RelyingParty": "rp://api.minecraftservices.com/",
                    "TokenType": "JWT"
                })),
            ApiStage::Xbox,
        )
        .await
    }

    pub(crate) async fn login_minecraft(
        &self,
        user_hash: &str,
        xsts_token: &str,
    ) -> Result<GameToken, ApiError> {
        let identity = Zeroizing::new(format!("XBL3.0 x={user_hash};{xsts_token}"));
        request_json(
            self.client
                .post(&self.endpoints.minecraft)
                .header(ACCEPT, "application/json")
                .json(&json!({ "identityToken": identity.as_str() })),
            ApiStage::Minecraft,
        )
        .await
    }

    pub(crate) async fn fetch_entitlements(
        &self,
        mc_access_token: &str,
    ) -> Result<Entitlements, ApiError> {
        request_json(
            self.client
                .get(&self.endpoints.entitlements)
                .header(ACCEPT, "application/json")
                .bearer_auth(mc_access_token),
            ApiStage::Ownership,
        )
        .await
    }

    pub(crate) async fn fetch_profile(&self, mc_access_token: &str) -> Result<Profile, ApiError> {
        request_json(
            self.client
                .get(&self.endpoints.profile)
                .header(ACCEPT, "application/json")
                .bearer_auth(mc_access_token),
            ApiStage::Profile,
        )
        .await
    }
}

fn validate_device_code(response: &DeviceCodeResponse) -> Result<(), ApiError> {
    let valid_user_code = !response.user_code.is_empty()
        && response.user_code.len() <= 32
        && response
            .user_code
            .bytes()
            .all(|byte| byte.is_ascii_graphic());
    let valid_uri = Url::parse(&response.verification_uri).is_ok_and(|url| {
        url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|host| VERIFICATION_HOSTS.contains(&host))
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    });
    if !valid_user_code || !valid_uri || response.expires_in < 10 {
        return Err(ApiError::Response(ApiStage::Microsoft));
    }
    Ok(())
}

async fn request_json<T: DeserializeOwned>(
    builder: RequestBuilder,
    stage: ApiStage,
) -> Result<T, ApiError> {
    let (status, bytes) = request_raw(builder, stage).await?;
    if !status.is_success() {
        return Err(rejected(stage, status, &bytes));
    }
    serde_json::from_slice(&bytes).map_err(|_| ApiError::Response(stage))
}

async fn request_raw(
    builder: RequestBuilder,
    stage: ApiStage,
) -> Result<(StatusCode, Zeroizing<Vec<u8>>), ApiError> {
    let mut response = builder
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|_| ApiError::Network(stage))?;
    let status = response.status();
    let mut bytes = Zeroizing::new(Vec::new());
    if response
        .content_length()
        .is_some_and(|size| size > RESPONSE_LIMIT as u64)
    {
        return Err(ApiError::Response(stage));
    }
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| ApiError::Network(stage))?
    {
        if chunk.len() > RESPONSE_LIMIT - bytes.len() {
            return Err(ApiError::Response(stage));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((status, bytes))
}

fn rejected(stage: ApiStage, status: StatusCode, body: &[u8]) -> ApiError {
    let parsed = serde_json::from_slice::<RejectionBody>(body).unwrap_or_default();
    ApiError::Rejected {
        stage,
        status: status.as_u16(),
        error: parsed.error,
        xbox_error: parsed.xbox_error,
    }
}
