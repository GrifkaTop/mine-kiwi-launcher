use std::{future::Future, sync::Arc, time::Duration};

use async_trait::async_trait;
use hyper::{Method, Request, server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use oauth2::{CsrfToken, PkceCodeChallenge};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use tokio::{net::TcpListener, sync::mpsc, time::timeout};

use crate::{
    UserInfo,
    flow::{AuthMessage, AuthMessageProvider, AuthResultData, AuthState},
};

use super::{
    base::{AuthProvider, AuthProviderError},
    elyby_callback::CallbackPage,
};

const ELY_BY_BASE: &str = "https://ely.by/";
const ISSUER: &str = "https://account.ely.by";
const SCOPES: &str = "account_info minecraft_server_session offline_access";
pub const ELYBY_REGISTRATION_REDIRECT: &str = "http://127.0.0.1/callback";

#[derive(thiserror::Error, Debug)]
pub enum ElyByAuthError {
    #[error("Время входа в Ely.by истекло. Нажмите кнопку входа ещё раз.")]
    AuthTimeout,
    #[error("Не удалось открыть локальный адрес авторизации Ely.by: {0}")]
    Listener(#[from] std::io::Error),
    #[error("Вход в Ely.by отменён в браузере.")]
    Denied,
    #[error("Ely.by отклонил вход: {0}")]
    Rejected(String),
    #[error("Ely.by не распознал идентификатор приложения или адрес возврата.")]
    InvalidClient,
    #[error("Ely.by вернул неполные данные для входа.")]
    InvalidToken,
    #[error("Ошибка запроса к Ely.by: {0}")]
    Reqwest(#[from] reqwest::Error),
    #[error("Сессия Ely.by истекла. Войдите ещё раз во вкладке «Аккаунт».")]
    LegacySessionExpired,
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

#[derive(Deserialize, Serialize, Clone, PartialEq)]
pub struct ElyByAuthProvider {
    pub client_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    client_secret: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    game_profile: Option<UserInfo>,
}

impl std::fmt::Debug for ElyByAuthProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ElyByAuthProvider")
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    token_type: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: String,
    iss: Option<String>,
    error: Option<String>,
}

fn authorization_url(client_id: &str, redirect: &str, state: &str, challenge: &str) -> Url {
    let mut url = Url::parse("https://account.ely.by/oauth2/v1").expect("valid Ely.by URL");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPES)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");
    url
}

fn callback_result(
    method: &Method,
    uri: &hyper::Uri,
    state: &str,
) -> Option<Result<String, ElyByAuthError>> {
    if method != Method::GET || uri.path() != "/callback" {
        return None;
    }
    let query: CallbackQuery = serde_urlencoded::from_str(uri.query()?).ok()?;
    if query.state != state || query.iss.is_some_and(|issuer| issuer != ISSUER) {
        return None;
    }
    match (query.error, query.code) {
        (Some(error), _) if error == "access_denied" => Some(Err(ElyByAuthError::Denied)),
        (Some(error), _) => Some(Err(ElyByAuthError::Rejected(error))),
        (None, Some(code)) if !code.is_empty() => Some(Ok(code)),
        _ => None,
    }
}

async fn wait_for_callback<T, F>(
    listener: TcpListener,
    state: &str,
    redeem: impl Fn(String) -> F,
) -> Result<T, ElyByAuthError>
where
    F: Future<Output = Result<T, ElyByAuthError>>,
{
    let mut http = http1::Builder::new();
    http.keep_alive(false)
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(5));
    loop {
        let (stream, _) = listener.accept().await?;
        let (result_tx, mut result_rx) = mpsc::unbounded_channel();
        let connection = http.serve_connection(
            TokioIo::new(stream),
            service_fn(|request: Request<_>| {
                let result = callback_result(request.method(), request.uri(), state);
                let result_tx = &result_tx;
                let redeem = &redeem;
                async move {
                    let page = if let Some(result) = result {
                        let authorized = match result {
                            Ok(code) => redeem(code).await,
                            Err(error) => Err(error),
                        };
                        let page = if authorized.is_ok() {
                            CallbackPage::Success
                        } else {
                            CallbackPage::Failed
                        };
                        let _ = result_tx.send(authorized);
                        page
                    } else {
                        CallbackPage::Invalid
                    };
                    Ok::<_, std::convert::Infallible>(page.response())
                }
            }),
        );
        let _ = timeout(Duration::from_secs(25), connection).await;
        if let Ok(result) = result_rx.try_recv() {
            return result;
        }
    }
}

impl ElyByAuthProvider {
    pub fn new(client_id: String) -> Self {
        Self {
            client_id,
            client_secret: String::new(),
            game_profile: None,
        }
    }

    async fn request_tokens(
        &self,
        client: &Client,
        mut fields: Vec<(&str, &str)>,
    ) -> Result<AuthState, ElyByAuthError> {
        fields.push(("client_id", &self.client_id));
        if !self.client_secret.is_empty() {
            fields.push(("client_secret", &self.client_secret));
        }
        let response = client
            .post("https://account.ely.by/api/oauth2/v1/token")
            .form(&fields)
            .timeout(Duration::from_secs(20))
            .send()
            .await?;
        let status = response.status();
        let tokens: TokenResponse = response.json().await?;
        if !status.is_success() {
            return match tokens.error.as_deref() {
                Some("invalid_client") => Err(ElyByAuthError::InvalidClient),
                Some("invalid_grant") if fields.contains(&("grant_type", "refresh_token")) => {
                    Ok(AuthState::Auth)
                }
                Some(error) => Err(ElyByAuthError::Rejected(error.to_owned())),
                None => Err(ElyByAuthError::Rejected(status.to_string())),
            };
        }
        let access_token = tokens
            .access_token
            .filter(|value| !value.is_empty())
            .ok_or(ElyByAuthError::InvalidToken)?;
        if !tokens
            .token_type
            .is_some_and(|value| value.eq_ignore_ascii_case("bearer"))
        {
            return Err(ElyByAuthError::InvalidToken);
        }
        Ok(AuthState::UserInfo(AuthResultData {
            access_token,
            refresh_token: tokens.refresh_token,
        }))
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
            return Err(ElyByAuthError::LegacySessionExpired.into());
        }
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(ElyByAuthError::Listener)?;
        let port = listener
            .local_addr()
            .map_err(ElyByAuthError::Listener)?
            .port();
        let redirect = format!("http://127.0.0.1:{port}/callback");
        let state = CsrfToken::new_random();
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let url = authorization_url(
            &self.client_id,
            &redirect,
            state.secret(),
            challenge.as_str(),
        )
        .to_string();
        let _ = open::that_detached(&url);
        message_provider
            .set_message(AuthMessage::Browser { url })
            .await;
        let redirect = redirect.as_str();
        let verifier = verifier.secret().as_str();
        let outcome = timeout(
            Duration::from_secs(180),
            wait_for_callback(listener, state.secret(), |code| async move {
                self.request_tokens(
                    client,
                    vec![
                        ("grant_type", "authorization_code"),
                        ("code", &code),
                        ("redirect_uri", redirect),
                        ("code_verifier", verifier),
                    ],
                )
                .await
            }),
        )
        .await
        .map_err(|_| ElyByAuthError::AuthTimeout)??;
        Ok(outcome)
    }

    async fn refresh(
        &self,
        client: &Client,
        old_token: String,
    ) -> Result<AuthState, AuthProviderError> {
        let mut state = self
            .request_tokens(
                client,
                vec![
                    ("grant_type", "refresh_token"),
                    ("refresh_token", &old_token),
                ],
            )
            .await?;
        if let AuthState::UserInfo(tokens) = &mut state
            && tokens.refresh_token.is_none()
        {
            tokens.refresh_token = Some(old_token);
        }
        Ok(state)
    }

    async fn get_user_info(
        &self,
        client: &Client,
        token: &str,
    ) -> Result<AuthState, AuthProviderError> {
        if let Some(profile) = &self.game_profile {
            client
                .post("https://authserver.ely.by/auth/validate")
                .json(&serde_json::json!({"accessToken": token}))
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(ElyByAuthError::Reqwest)?;
            return Ok(AuthState::Success(profile.clone()));
        }
        let profile: UserInfo = client
            .get("https://account.ely.by/api/account/v1/info")
            .bearer_auth(token)
            .send()
            .await
            .map_err(ElyByAuthError::Reqwest)?
            .error_for_status()
            .map_err(ElyByAuthError::Reqwest)?
            .json()
            .await
            .map_err(ElyByAuthError::Reqwest)?;
        Ok(AuthState::Success(profile))
    }

    fn get_injector_url(&self) -> Option<String> {
        Some(ELY_BY_BASE.into())
    }
}

#[cfg(test)]
mod tests {
    use hyper::StatusCode;

    use super::*;

    #[test]
    fn authorization_link_contains_pkce_and_minecraft_permissions() {
        let url = authorization_url(
            "mine kiwi",
            "http://127.0.0.1:4567/callback",
            "state",
            "challenge",
        );
        let pairs = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(pairs["client_id"], "mine kiwi");
        assert_eq!(pairs["redirect_uri"], "http://127.0.0.1:4567/callback");
        assert_eq!(pairs["state"], "state");
        assert_eq!(pairs["code_challenge"], "challenge");
        assert_eq!(pairs["code_challenge_method"], "S256");
        assert!(
            pairs["scope"]
                .split_whitespace()
                .any(|scope| scope == "minecraft_server_session")
        );
        assert!(!pairs.contains_key("client_secret"));
    }

    #[tokio::test]
    async fn wrong_state_does_not_consume_browser_callback() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let callback = tokio::spawn(async move {
            wait_for_callback(listener, "valid", |code| async move { Ok(code) }).await
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let rejected = client
            .get(format!(
                "http://{address}/callback?state=wrong&code=injected"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
        let approved = client
            .get(format!(
                "http://{address}/callback?state=valid&code=legit&iss=https%3A%2F%2Faccount.ely.by"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(approved.status(), StatusCode::OK);
        assert_eq!(
            approved.headers()["content-type"],
            "text/html; charset=utf-8"
        );
        assert!(approved.text().await.unwrap().contains("Вход выполнен"));
        assert_eq!(callback.await.unwrap().unwrap(), "legit");
    }

    #[tokio::test]
    async fn rejected_token_exchange_shows_failure_page() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let callback = tokio::spawn(async move {
            wait_for_callback(listener, "valid", |_| async {
                Err::<(), _>(ElyByAuthError::InvalidToken)
            })
            .await
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let page = client
            .get(format!("http://{address}/callback?state=valid&code=legit"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(page.contains("Вход не завершён"));
        assert!(matches!(
            callback.await.unwrap(),
            Err(ElyByAuthError::InvalidToken)
        ));
    }
}
