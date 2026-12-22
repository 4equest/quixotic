//! Desktop OAuth using oauth2-rs. Provider URLs are constants and never taken
//! from user configuration. Only --login opens a browser.
use crate::{Result, events::SCOPE, lang::Lang, storage};
use oauth2::{
    AuthType, AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointNotSet,
    EndpointSet, PkceCodeChallenge, RedirectUrl, RefreshToken, Scope, TokenResponse, TokenUrl,
    basic::{BasicClient, BasicTokenResponse},
};
use reqwest::{Url, blocking::Client};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server};
use zeroize::{Zeroize, Zeroizing};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
type Google = BasicClient<EndpointSet, EndpointNotSet, EndpointNotSet, EndpointNotSet, EndpointSet>;
#[derive(Deserialize)]
struct Download {
    installed: Desktop,
}
#[derive(Deserialize, Serialize)]
struct Desktop {
    client_id: String,
    client_secret: String,
}
#[derive(Deserialize, Serialize)]
struct Account {
    app: Desktop,
    refresh: String,
}
impl Drop for Desktop {
    fn drop(&mut self) {
        self.client_secret.zeroize()
    }
}
impl Drop for Account {
    fn drop(&mut self) {
        self.refresh.zeroize()
    }
}

impl Desktop {
    fn client(&self) -> Result<Google> {
        if !self.client_id.ends_with(".apps.googleusercontent.com") || self.client_secret.is_empty()
        {
            return Err("expected a Google Desktop app client JSON");
        }
        Ok(BasicClient::new(ClientId::new(self.client_id.clone()))
            .set_client_secret(ClientSecret::new(self.client_secret.clone()))
            .set_auth_type(AuthType::RequestBody)
            .set_auth_uri(AuthUrl::new(AUTH_URL.to_owned()).map_err(|_| "provider URL error")?)
            .set_token_uri(TokenUrl::new(TOKEN_URL.to_owned()).map_err(|_| "provider URL error")?))
    }
}

enum Reply {
    Ignore,
    Denied,
    Code(String),
}
fn validate(path: &str, expected: &str) -> Reply {
    if !path.starts_with("/?") {
        return Reply::Ignore;
    }
    let Ok(url) = Url::parse(&format!("http://127.0.0.1{path}")) else {
        return Reply::Ignore;
    };
    let mut states = url.query_pairs().filter(|(k, _)| k == "state");
    if !matches!(states.next(),Some((_,value)) if value==expected) || states.next().is_some() {
        return Reply::Ignore;
    }
    if url.query_pairs().any(|(k, _)| k == "error") {
        return Reply::Denied;
    }
    let mut codes = url.query_pairs().filter(|(k, _)| k == "code");
    match codes.next() {
        Some((_, code)) if !code.is_empty() && codes.next().is_none() => {
            Reply::Code(code.into_owned())
        }
        _ => Reply::Ignore,
    }
}

fn respond(request: Request, body: &str) {
    let response = Response::from_string(body)
        .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap())
        .with_header(Header::from_bytes("Referrer-Policy", "no-referrer").unwrap());
    let _ = request.respond(response);
}

fn authorize(app: &Desktop, http: &Client) -> Result<BasicTokenResponse> {
    let server = Server::http(("127.0.0.1", 0)).map_err(|_| "loopback listener unavailable")?;
    let host = server.server_addr().to_string();
    let redirect = RedirectUrl::new(format!("http://{host}/")).map_err(|_| "loopback URL error")?;
    let client = app.client()?.set_redirect_uri(redirect);
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state) = client
        .authorize_url(CsrfToken::new_random)
        .add_scope(Scope::new(SCOPE.to_owned()))
        .set_pkce_challenge(challenge)
        .add_extra_param("access_type", "offline")
        .add_extra_param("prompt", "consent")
        .url();
    webbrowser::open(url.as_str()).map_err(|_| "could not open the default browser")?;
    let deadline = Instant::now() + Duration::from_secs(300);
    let (code, request) = loop {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .ok_or("login timed out")?;
        let req = server
            .recv_timeout(timeout)
            .map_err(|_| "loopback callback failed")?
            .ok_or("login timed out")?;
        if req.method() != &Method::Get
            || !req
                .headers()
                .iter()
                .any(|h| h.field.equiv("Host") && h.value.as_str() == host)
        {
            respond(req, "Invalid request.");
            continue;
        }
        match validate(req.url(), state.secret()) {
            Reply::Ignore => respond(req, "Invalid request."),
            Reply::Denied => {
                respond(
                    req,
                    Lang::system().pick(
                        "ログインを中止しました。このタブを閉じてください。",
                        "Sign-in was cancelled. You can close this tab.",
                    ),
                );
                return Err("login declined");
            }
            Reply::Code(code) => break (code, req),
        }
    };
    let result = client
        .exchange_code(AuthorizationCode::new(code))
        .set_pkce_verifier(verifier)
        .request(http)
        .map_err(|_| "OAuth exchange failed");
    respond(
        request,
        if result.is_ok() {
            Lang::system().pick(
                "Google の認証が完了しました。最初の同期の結果は、コマンドを実行した画面に表示されます。",
                "Google sign-in is complete. The result of the first sync appears where you ran the command.",
            )
        } else {
            Lang::system().pick(
                "認証を完了できませんでした。OAuth クライアントの設定を確認してください。",
                "Sign-in could not be completed. Check your OAuth client.",
            )
        },
    );
    result
}
pub fn login(http: &Client, file: &Path) -> Result<(BasicTokenResponse, Zeroizing<Vec<u8>>)> {
    let json = Zeroizing::new(fs::read(file).map_err(|_| "could not read Desktop client JSON")?);
    let app = serde_json::from_slice::<Download>(&json)
        .map_err(|_| "expected installed client configuration")?
        .installed;
    let response = authorize(&app, http)?;
    let refresh = response
        .refresh_token()
        .ok_or("Google did not return an offline refresh token")?
        .secret()
        .to_owned();
    let protected = storage::protect(&Account { app, refresh })?;
    Ok((response, protected))
}
pub fn refresh(http: &Client, root: &Path) -> Result<BasicTokenResponse> {
    let mut account: Account = storage::load(root)?;
    let response = account
        .app
        .client()?
        .exchange_refresh_token(&RefreshToken::new(account.refresh.clone()))
        .request(http)
        .map_err(|_| "could not refresh authorization")?;
    if let Some(new) = response.refresh_token() {
        account.refresh.zeroize();
        account.refresh = new.secret().clone();
        storage::save(root, &account)?;
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_callback_state_and_code() {
        assert!(
            matches!(validate("/?code=1%2Fabc&state=right","right"),Reply::Code(s) if s=="1/abc")
        );
        for uri in [
            "/?code=abc",
            "/?code=abc&state=wrong",
            "/?state=right&state=right&code=abc",
            "/?state=right&code=abc&code=def",
            "/wrong?state=right&code=abc",
        ] {
            assert!(matches!(validate(uri, "right"), Reply::Ignore));
        }
        assert!(matches!(
            validate("/?state=right&error=access_denied", "right"),
            Reply::Denied
        ));
    }
    #[test]
    fn web_client_rejected() {
        assert!(serde_json::from_str::<Download>(r#"{"web":{}}"#).is_err());
    }
}
