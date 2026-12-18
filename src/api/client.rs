use crate::download;
use futures::TryStreamExt;
use reqwest::{Client, StatusCode, Url, header::LOCATION, redirect, tls};
use std::{
    fmt, io,
    sync::{Arc, OnceLock},
    time::Duration,
};

const METADATA_TIMEOUT: Duration = Duration::from_secs(45);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Default)]
pub(crate) struct Https(Arc<OnceLock<Client>>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Error {
    Initialize,
    Timeout,
    Transport,
    Status(StatusCode, Option<String>),
    TooLarge,
    InvalidRedirect,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Initialize => f.write_str("Could not initialize HTTPS"),
            Self::Timeout => f.write_str("The HTTPS request timed out"),
            Self::Transport => f.write_str("Could not complete the HTTPS request"),
            Self::Status(status, detail) => match detail {
                Some(detail) => write!(f, "{detail} (HTTP {})", status.as_u16()),
                None => write!(f, "Download server returned HTTP {}", status.as_u16()),
            },
            Self::InvalidRedirect => f.write_str("Invalid GitHub release asset redirect"),
            Self::TooLarge => f.write_str("Download metadata exceeds the size limit"),
        }
    }
}

impl Https {
    pub(crate) fn client(&self) -> Result<&Client, Error> {
        if let Some(client) = self.0.get() {
            return Ok(client);
        }
        let client = Client::builder()
            .https_only(true)
            .redirect(redirect::Policy::none())
            .min_tls_version(tls::Version::TLS_1_2)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .user_agent(concat!("AverionLauncher/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| Error::Initialize)?;
        Ok(self.0.get_or_init(|| client))
    }

    async fn get(&self, url: Url, timeout: Duration) -> Result<reqwest::Response, Error> {
        let response = self
            .client()?
            .get(url)
            .timeout(timeout)
            .send()
            .await
            .map_err(request_error)?;
        if response.status() != StatusCode::OK {
            return Err(status_error(response).await);
        }
        Ok(response)
    }

    pub(crate) async fn metadata(&self, url: Url, limit: usize) -> Result<Vec<u8>, Error> {
        let mut response = self.get(url, METADATA_TIMEOUT).await?;
        if response
            .content_length()
            .is_some_and(|size| size > limit as u64)
        {
            return Err(Error::TooLarge);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(request_error)? {
            if chunk.len() > limit - bytes.len() {
                return Err(Error::TooLarge);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    pub(crate) async fn size(&self, url: Url) -> Result<u64, Error> {
        let response = self
            .client()?
            .head(url)
            .timeout(METADATA_TIMEOUT)
            .send()
            .await
            .map_err(request_error)?;
        if response.status() != StatusCode::OK {
            return Err(Error::Status(response.status(), None));
        }
        response
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok())
            .ok_or(Error::Transport)
    }

    pub(crate) async fn download(&self, url: Url) -> io::Result<download::Response> {
        let response = self.get(url, DOWNLOAD_TIMEOUT).await.map_err(io_error)?;
        Ok(download_response(response))
    }

    pub(crate) async fn github_release_asset(&self, url: Url) -> io::Result<download::Response> {
        let response = self
            .client()
            .map_err(io_error)?
            .get(url)
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await
            .map_err(|error| io_error(request_error(error)))?;
        let response = match response.status() {
            StatusCode::OK => response,
            StatusCode::FOUND | StatusCode::TEMPORARY_REDIRECT => {
                let target = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| Url::parse(value).ok())
                    .filter(super::github::is_release_asset_target)
                    .ok_or_else(|| io_error(Error::InvalidRedirect))?;
                self.get(target, DOWNLOAD_TIMEOUT).await.map_err(io_error)?
            }
            _ => return Err(io_error(status_error(response).await)),
        };
        Ok(download_response(response))
    }
}

pub(crate) fn parse_trusted_url(value: &str, hosts: &[&str]) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    if url.scheme() == "https"
        && url.host_str().is_some_and(|host| hosts.contains(&host))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
    {
        Some(url)
    } else {
        None
    }
}

fn download_response(response: reqwest::Response) -> download::Response {
    let total = response.content_length();
    let reader = response
        .bytes_stream()
        .map_err(|error| io_error(request_error(error)))
        .into_async_read();
    download::Response {
        body: Box::new(reader),
        total,
    }
}

fn request_error(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else {
        Error::Transport
    }
}

const ERROR_BODY_LIMIT: usize = 4 * 1024;

/// Failed requests carry the API's own explanation in the body; keeping it turns
/// a bare status code into the reason the request was rejected.
async fn status_error(mut response: reqwest::Response) -> Error {
    let status = response.status();
    let mut body = Vec::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        if body.len() + chunk.len() > ERROR_BODY_LIMIT {
            break;
        }
        body.extend_from_slice(&chunk);
    }
    Error::Status(status, api_description(&body))
}

fn api_description(body: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let description = ["description", "errorMessage", "message", "error"]
        .into_iter()
        .find_map(|key| value.get(key).and_then(|value| value.as_str()))
        .filter(|value| !value.is_empty())?;
    let detail = value
        .get("details")
        .and_then(|details| details.as_array())
        .and_then(|details| details.first())
        .and_then(|detail| detail.as_str());
    Some(match detail {
        Some(detail) => format!("{description}: {detail}"),
        None => description.to_owned(),
    })
}

fn io_error(error: Error) -> io::Error {
    let kind = match error {
        Error::Timeout => io::ErrorKind::TimedOut,
        Error::Status(StatusCode::NOT_FOUND, _) => io::ErrorKind::NotFound,
        Error::Status(StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED, _) => {
            io::ErrorKind::PermissionDenied
        }
        _ => io::ErrorKind::Other,
    };
    io::Error::new(kind, error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_error_descriptions_replace_the_bare_status_code() {
        let rejected = br#"{"error":"request_error","description":"deserializing JSON data","details":["invalid type: string \"project_type:mod\", expected a sequence"]}"#;
        assert_eq!(
            api_description(rejected).as_deref(),
            Some(
                "deserializing JSON data: invalid type: string \"project_type:mod\", expected a sequence"
            )
        );
        assert_eq!(
            api_description(
                br#"{"error":"not_found","description":"the requested route does not exist"}"#
            )
            .as_deref(),
            Some("the requested route does not exist")
        );
        assert!(api_description(b"<html>nope</html>").is_none());
        let error = Error::Status(StatusCode::BAD_REQUEST, api_description(rejected));
        assert!(
            error
                .to_string()
                .starts_with("deserializing JSON data: invalid type")
        );
        assert!(error.to_string().ends_with("(HTTP 400)"));
        assert_eq!(
            Error::Status(StatusCode::NOT_FOUND, None).to_string(),
            "Download server returned HTTP 404"
        );
    }

    #[test]
    #[ignore = "queries the live Modrinth API over HTTPS"]
    fn live_api_errors_show_their_description() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let url = Url::parse("https://api.modrinth.com/v2/not-a-route").unwrap();
            let error = Https::default()
                .metadata(url, ERROR_BODY_LIMIT)
                .await
                .unwrap_err();
            assert!(error.to_string().contains("does not exist"), "{error}");
        });
    }
}
