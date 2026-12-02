use async_trait::async_trait;
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::sleep;

use crate::flow::{AuthMessage, AuthMessageProvider, AuthResultData, AuthState};
use crate::{AccountData, UserInfo};

use super::base::{AuthProvider, AuthProviderError};

const ELY_BY_BASE: &str = "https://ely.by/";
const ELY_BY_GAME_AUTH: &str = "https://authserver.ely.by/auth";

#[derive(thiserror::Error, Debug)]
pub enum ExchangeCodeError {
    #[error("invalid code")]
    InvalidCode,
    #[error("invalid token type")]
    InvalidTokenType,
    #[error("missing access token")]
    MissingAccessToken,
    #[error("network request failed while exchanging Ely.by code: {0}")]
    Reqwest(#[from] reqwest::Error),
}

#[derive(thiserror::Error, Debug)]
pub enum HandleRequestError {
    #[error("missing query string")]
    MissingQueryString,
    #[error("failed to parse auth callback query: {0}")]
    SerdeUrlEncoded(#[from] serde_urlencoded::de::Error),
    #[error("failed to exchange Ely.by auth code: {0}")]
    ExchangeCode(#[from] ExchangeCodeError),
    #[error("failed to build callback response: {0}")]
    Http(#[from] hyper::http::Error),
}

#[derive(thiserror::Error, Debug)]
pub enum ElyByAuthError {
    #[error("request channel closed unexpectedly")]
    RequestChannelClosed,
    #[error("authentication timed out")]
    AuthTimeout,
    #[error("failed to bind local callback server: {0}")]
    BindListener(#[source] std::io::Error),
    #[error("failed to read local callback listener address: {0}")]
    LocalAddr(#[source] std::io::Error),
    #[error("failed to accept callback connection: {0}")]
    AcceptConnection(#[source] std::io::Error),
    #[error("callback server failed: {0}")]
    Hyper(#[from] hyper::Error),
    #[error("failed while handling callback request: {0}")]
    HandleRequest(#[from] HandleRequestError),
    #[error("failed to exchange Ely.by auth code: {0}")]
    ExchangeCode(#[from] ExchangeCodeError),
    #[error("network request failed while fetching Ely.by profile: {0}")]
    Reqwest(#[from] reqwest::Error),
    #[error("{0}")]
    GameLogin(&'static str),
}

impl ElyByAuthError {
    pub fn is_client_error(&self) -> bool {
        matches!(self, Self::Reqwest(err) if err.status().is_some_and(|status| status.is_client_error()))
    }

    pub fn is_connect_error(&self) -> bool {
        matches!(self, Self::Reqwest(err) if err.is_connect())
    }

    pub fn is_timeout(&self) -> bool {
        matches!(self, Self::AuthTimeout)
            || matches!(self, Self::Reqwest(err) if err.is_timeout() || err.status().map(|status| status.as_u16()) == Some(524))
    }
}

pub(crate) fn elyby_default_launcher_name() -> String {
    "Potato Launcher".to_string()
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
pub struct ElyByAuthProvider {
    pub client_id: String,
    pub client_secret: String,
    #[serde(default = "elyby_default_launcher_name")]
    pub launcher_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    game_profile: Option<UserInfo>,
}

#[derive(Clone)]
pub struct ElyByCredentials {
    pub username: String,
    pub password: String,
    pub code: String,
}

impl std::fmt::Debug for ElyByCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ElyByCredentials(<redacted>)")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameLoginResponse {
    access_token: String,
    selected_profile: GameProfile,
}

#[derive(Deserialize)]
struct GameProfile {
    id: uuid::Uuid,
    name: String,
}

#[derive(Deserialize)]
struct AuthQuery {
    code: String,
}

async fn exchange_code(
    client: &Client,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<String, ExchangeCodeError> {
    let resp = client
        .post("https://account.ely.by/api/oauth2/v1/token")
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
            ("code", code),
        ])
        .send()
        .await?;

    let status = resp.status();
    let data: serde_json::Value = resp.json().await?;
    if status != 200 && data.get("error") == Some(&"invalid_request".into()) {
        return Err(ExchangeCodeError::InvalidCode);
    }

    if data.get("token_type") != Some(&"Bearer".into()) {
        return Err(ExchangeCodeError::InvalidTokenType);
    }

    if let Some(access_token) = data.get("access_token")
        && let Some(access_token) = access_token.as_str()
    {
        Ok(access_token.to_string())
    } else {
        Err(ExchangeCodeError::MissingAccessToken)
    }
}

enum TokenResult {
    Token(String),
    InvalidCode,
    Error(ElyByAuthError),
}

impl ElyByAuthProvider {
    pub fn new(client_id: String, client_secret: String, launcher_name: String) -> Self {
        ElyByAuthProvider {
            client_id,
            client_secret,
            launcher_name,
            game_profile: None,
        }
    }

    pub async fn login_with_credentials(
        client: &Client,
        credentials: ElyByCredentials,
    ) -> Result<(Self, AccountData), ElyByAuthError> {
        let password = if credentials.code.is_empty() {
            credentials.password
        } else {
            format!("{}:{}", credentials.password, credentials.code)
        };
        let response = client
            .post(format!("{ELY_BY_GAME_AUTH}/authenticate"))
            .json(&serde_json::json!({
                "username": credentials.username,
                "password": password,
                "clientToken": uuid::Uuid::new_v4().simple().to_string(),
            }))
            .send()
            .await?;
        if response.status().as_u16() == 401 {
            let error: serde_json::Value = response.json().await?;
            let message = if error
                .get("errorMessage")
                .and_then(serde_json::Value::as_str)
                == Some("Account protected with two factor auth.")
            {
                "В этом аккаунте включена двухфакторная защита. Введите одноразовый код."
            } else {
                "Ely.by отклонил логин, пароль или код. Проверьте данные и повторите вход."
            };
            return Err(ElyByAuthError::GameLogin(message));
        }
        let session: GameLoginResponse = response.error_for_status()?.json().await?;
        let user_info = UserInfo {
            uuid: session.selected_profile.id,
            username: session.selected_profile.name,
        };
        let provider = Self {
            client_id: String::new(),
            client_secret: String::new(),
            launcher_name: "Mine Kiwi Launcher".into(),
            game_profile: Some(user_info.clone()),
        };
        Ok((
            provider,
            AccountData {
                access_token: session.access_token,
                refresh_token: None,
                user_info,
            },
        ))
    }

    async fn print_auth_url(
        &self,
        redirect_uri: &str,
        message_provider: Arc<dyn AuthMessageProvider + Send + Sync>,
    ) {
        let url = format!(
            "https://account.ely.by/oauth2/v1?client_id={}&redirect_uri={}&response_type=code&scope=account_info%20minecraft_server_session&prompt=select_account",
            self.client_id, redirect_uri
        );
        let _ = open::that(&url);
        message_provider
            .set_message(AuthMessage::Link { url })
            .await;
    }

    async fn handle_request(
        &self,
        client: Client,
        redirect_uri: String,
        req: Request<hyper::body::Incoming>,
        token_tx: Box<mpsc::UnboundedSender<TokenResult>>,
    ) -> Result<Response<Full<Bytes>>, HandleRequestError> {
        let query = req
            .uri()
            .query()
            .ok_or(HandleRequestError::MissingQueryString)?;
        let auth_query: AuthQuery = serde_urlencoded::from_str(query)?;

        let token_result = match exchange_code(
            &client,
            &self.client_id,
            &self.client_secret,
            &auth_query.code,
            &redirect_uri,
        )
        .await
        {
            Ok(token) => TokenResult::Token(token),
            Err(ExchangeCodeError::InvalidCode) => TokenResult::InvalidCode,
            Err(e) => TokenResult::Error(e.into()),
        };

        let response = match &token_result {
            TokenResult::Token(_) => Response::builder()
                .status(302)
                .header(
                    "Location",
                    format!(
                        "https://account.ely.by/oauth2/code/success?appName={}",
                        self.launcher_name,
                    ),
                )
                .body(Full::new(Bytes::from("")))?,

            TokenResult::InvalidCode => Response::builder()
                .status(400)
                .body(Full::new(Bytes::from("Invalid code")))?,

            TokenResult::Error(_) => Response::builder()
                .status(500)
                .body(Full::new(Bytes::from("Internal server error")))?,
        };

        let _ = token_tx.send(token_result);

        Ok(response)
    }
}

#[async_trait]
impl AuthProvider for ElyByAuthProvider {
    async fn authenticate(
        &self,
        client: &Client,
        message_provider: Arc<dyn AuthMessageProvider + Send + Sync>,
    ) -> Result<AuthState, AuthProviderError> {
        if self.game_profile.is_some() {
            return Err(ElyByAuthError::GameLogin(
                "Сессия Ely.by истекла. Войдите ещё раз через раздел «Аккаунты».",
            )
            .into());
        }
        let addr = SocketAddr::from(([127, 0, 0, 1], 0));
        let listener = TcpListener::bind(addr)
            .await
            .map_err(ElyByAuthError::BindListener)?;

        let redirect_uri = format!(
            "http://localhost:{}/",
            listener
                .local_addr()
                .map_err(ElyByAuthError::LocalAddr)?
                .port()
        );
        self.print_auth_url(&redirect_uri, message_provider).await;

        let http_client = client.clone();
        let mut http = http1::Builder::new();
        http.keep_alive(false);

        loop {
            let stream;
            tokio::select! {
                _ = sleep(Duration::from_secs(120)) => {
                    return Err(ElyByAuthError::AuthTimeout.into());
                }

                st = listener.accept() => {
                    stream = st.map_err(ElyByAuthError::AcceptConnection)?.0;
                }
            }

            let io = TokioIo::new(stream);

            let (token_tx, mut token_rx) = mpsc::unbounded_channel();
            let token_tx = Box::new(token_tx);

            http.serve_connection(
                io,
                service_fn(|req: Request<hyper::body::Incoming>| {
                    let token_tx = token_tx.clone();
                    let client = http_client.clone();
                    self.handle_request(client, redirect_uri.clone(), req, token_tx)
                }),
            )
            .await
            .map_err(ElyByAuthError::Hyper)?;

            if let Some(token) = token_rx.recv().await {
                match token {
                    TokenResult::Token(token) => {
                        return Ok(AuthState::UserInfo(AuthResultData {
                            access_token: token,
                            refresh_token: None,
                        }));
                    }
                    TokenResult::InvalidCode => continue,
                    TokenResult::Error(e) => return Err(e.into()),
                }
            } else {
                return Err(ElyByAuthError::RequestChannelClosed.into());
            }
        }
    }

    async fn refresh(&self, _client: &Client, _: String) -> Result<AuthState, AuthProviderError> {
        Ok(AuthState::Auth)
    }

    async fn get_user_info(
        &self,
        client: &Client,
        token: &str,
    ) -> Result<AuthState, AuthProviderError> {
        if let Some(profile) = &self.game_profile {
            client
                .post(format!("{ELY_BY_GAME_AUTH}/validate"))
                .json(&serde_json::json!({"accessToken": token}))
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(ElyByAuthError::Reqwest)?;
            return Ok(AuthState::Success(profile.clone()));
        }
        let resp: UserInfo = client
            .get("https://account.ely.by/api/account/v1/info")
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .map_err(ElyByAuthError::Reqwest)?
            .error_for_status()
            .map_err(ElyByAuthError::Reqwest)?
            .json()
            .await
            .map_err(ElyByAuthError::Reqwest)?;
        Ok(AuthState::Success(resp))
    }

    fn get_injector_url(&self) -> Option<String> {
        Some(ELY_BY_BASE.to_string())
    }
}
