//! Trello OAuth 2.0 login (authorization code with PKCE, public client) and
//! token storage in the system keyring (Secret Service on Linux, Keychain on macOS).

use crate::i18n::tr;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use keyring_core::api::CredentialStoreApi;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::trello::Error;

const CLIENT_ID: &str = match option_env!("TRELLO_TRAY_CLIENT_ID") {
    Some(id) => id,
    None => "kCF371JobwTEPCTshq70nYQ08ovmWLvn",
};
/// Must match a callback URL of the OAuth 2.0 client at https://trello.com/apps/admin.
const REDIRECT_URI: &str = "http://localhost:47821/callback";
const PORT: u16 = 47821;
const AUTHORIZE_URL: &str = "https://auth.atlassian.com/authorize";
const TOKEN_URL: &str = "https://auth.atlassian.com/oauth/token";
const SCOPES: &str = "read:board:trello read:member:trello offline_access";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
/// Refresh this many seconds before the access token actually expires.
const EXPIRY_MARGIN: u64 = 60;

/// Everything except RFC 3986 unreserved characters.
const QUERY_VALUE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

const KEYRING_SERVICE: &str = "trello-tray";
const KEYRING_USER: &str = "oauth";

/// Where the credentials of the last refresh came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Account {
    /// The config couldn't be loaded.
    Unknown,
    /// API key and token from the config or environment.
    ApiKey,
    LoggedIn,
    LoggedOut,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    refresh_token: String,
    /// Unix seconds.
    expires_at: u64,
}

impl Tokens {
    pub fn expired(&self) -> bool {
        now() + EXPIRY_MARGIN >= self.expires_at
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// Keyring

fn entry() -> Result<keyring_core::Entry, String> {
    #[cfg(target_os = "linux")]
    let store = zbus_secret_service_keyring_store::Store::new();
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new();
    store
        .and_then(|s| s.build(KEYRING_SERVICE, KEYRING_USER, None))
        .map_err(keyring_error)
}

fn keyring_error(e: keyring_core::Error) -> String {
    format!(
        "{} {e}",
        tr(
            "Cannot access the system keyring:",
            "Kein Zugriff auf den System-Schlüsselbund:"
        )
    )
}

/// Stored tokens, or `None` when not logged in.
pub fn load() -> Result<Option<Tokens>, String> {
    match entry()?.get_password() {
        Ok(json) => match serde_json::from_str(&json) {
            Ok(tokens) => Ok(Some(tokens)),
            Err(e) => {
                eprintln!("trello-tray: ignoring unreadable login in keyring: {e}");
                Ok(None)
            }
        },
        Err(keyring_core::Error::NoEntry) => Ok(None),
        Err(e) => Err(keyring_error(e)),
    }
}

pub fn save(tokens: &Tokens) -> Result<(), String> {
    let json = serde_json::to_string(tokens).map_err(|e| e.to_string())?;
    entry()?.set_password(&json).map_err(keyring_error)
}

pub fn clear() -> Result<(), String> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(e) => Err(keyring_error(e)),
    }
}

// Token endpoint

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct ErrorResponse {
    error: String,
    error_description: Option<String>,
}

/// A 4xx answer means the code or refresh token is no longer valid (`Error::Auth`).
fn request_tokens(
    agent: &ureq::Agent,
    body: serde_json::Value,
    previous_refresh_token: Option<&str>,
) -> Result<Tokens, Error> {
    let mut res = agent
        .post(TOKEN_URL)
        .config()
        .http_status_as_error(false)
        .build()
        .send_json(&body)
        .map_err(|e| Error::Other(format!("{} {e}", tr("Network error:", "Netzwerkfehler:"))))?;
    let status = res.status();
    if status.is_success() {
        let t: TokenResponse = res.body_mut().read_json().map_err(|e| {
            Error::Other(format!(
                "{} {e}",
                tr(
                    "Unexpected response from Trello login:",
                    "Unerwartete Antwort der Trello-Anmeldung:"
                )
            ))
        })?;
        let refresh_token = t
            .refresh_token
            .or_else(|| previous_refresh_token.map(String::from))
            .ok_or_else(|| {
                Error::Other(
                    tr(
                        "Trello login returned no refresh token",
                        "Trello-Anmeldung lieferte kein Refresh-Token",
                    )
                    .into(),
                )
            })?;
        return Ok(Tokens {
            access_token: t.access_token,
            refresh_token,
            expires_at: now() + t.expires_in,
        });
    }
    let message = match res.body_mut().read_json::<ErrorResponse>() {
        Ok(e) => e.error_description.unwrap_or(e.error),
        Err(_) => format!("HTTP {}", status.as_u16()),
    };
    if status.is_client_error() && status.as_u16() != 429 {
        Err(Error::Auth(message))
    } else {
        Err(Error::Other(format!("{} {message}", login_failed())))
    }
}

/// Exchanges the refresh token for new tokens. Refresh tokens are single use.
pub fn refresh(agent: &ureq::Agent, tokens: &Tokens) -> Result<Tokens, Error> {
    let body = json!({
        "grant_type": "refresh_token",
        "client_id": CLIENT_ID,
        "refresh_token": tokens.refresh_token,
    });
    request_tokens(agent, body, Some(&tokens.refresh_token)).map_err(|e| match e {
        Error::Auth(_) => Error::Auth(
            tr(
                "Your Trello login has expired. Log in again.",
                "Deine Trello-Anmeldung ist abgelaufen. Melde dich erneut an.",
            )
            .into(),
        ),
        e => e,
    })
}

// Browser login

/// A browser login in progress: listens on localhost for the OAuth redirect.
pub struct Login {
    listeners: Vec<TcpListener>,
    verifier: String,
    state: String,
    url: String,
}

impl Login {
    pub fn start() -> Result<Self, String> {
        let bind_error = |e| {
            format!(
                "{} {PORT}: {e}",
                tr(
                    "Cannot listen for the Trello login on port",
                    "Trello-Anmeldung kann nicht auf Port lauschen:"
                )
            )
        };
        let mut listeners = vec![TcpListener::bind(("127.0.0.1", PORT)).map_err(bind_error)?];
        // Browsers may resolve localhost to ::1 first.
        if let Ok(l) = TcpListener::bind(("::1", PORT)) {
            listeners.push(l);
        }
        for l in &listeners {
            l.set_nonblocking(true).map_err(bind_error)?;
        }

        let verifier = random_token()?;
        let state = random_token()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let query = [
            ("client_id", CLIENT_ID),
            ("scope", SCOPES),
            ("redirect_uri", REDIRECT_URI),
            ("state", &state),
            ("response_type", "code"),
            ("prompt", "consent"),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]
        .iter()
        .map(|(k, v)| format!("{k}={}", utf8_percent_encode(v, QUERY_VALUE)))
        .collect::<Vec<_>>()
        .join("&");
        let url = format!("{AUTHORIZE_URL}?{query}");

        Ok(Self {
            listeners,
            verifier,
            state,
            url,
        })
    }

    /// The page the user has to open to log in.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Waits for the browser to come back with an authorization code and exchanges it for tokens.
    pub fn finish(self) -> Result<Tokens, String> {
        let (mut browser, code) = self.wait_for_code()?;
        drop(self.listeners);
        let result = code.and_then(|code| {
            let body = json!({
                "grant_type": "authorization_code",
                "client_id": CLIENT_ID,
                "code": code,
                "redirect_uri": REDIRECT_URI,
                "code_verifier": self.verifier,
            });
            request_tokens(&crate::trello::agent(), body, None).map_err(|e| match e {
                Error::Auth(m) => format!("{} {m}", login_failed()),
                Error::Other(m) => m,
            })
        });
        match &result {
            Ok(_) => respond(
                &mut browser,
                "200 OK",
                tr("Logged in to Trello", "Bei Trello angemeldet"),
            ),
            Err(e) => respond(&mut browser, "400 Bad Request", e),
        }
        result
    }

    /// Returns the browser connection, to answer once the login is complete, and the code.
    fn wait_for_code(&self) -> Result<(TcpStream, Result<String, String>), String> {
        let deadline = Instant::now() + LOGIN_TIMEOUT;
        while Instant::now() < deadline {
            for listener in &self.listeners {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if let Some(result) = handle_callback(stream, &self.state) {
                            return Ok(result);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(e) => return Err(format!("{} {e}", login_failed())),
                }
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(tr(
            "Trello login timed out. Try again.",
            "Zeitüberschreitung bei der Trello-Anmeldung. Versuche es erneut.",
        )
        .into())
    }
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| {
        format!(
            "{} {e}",
            tr(
                "Cannot generate login secret:",
                "Anmeldegeheimnis kann nicht erzeugt werden:"
            )
        )
    })?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Reads one HTTP request. Returns `None` (after answering it) if it wasn't the OAuth
/// redirect, e.g. a favicon request.
fn handle_callback(
    mut stream: TcpStream,
    state: &str,
) -> Option<(TcpStream, Result<String, String>)> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));

    let mut reader = BufReader::new(&stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).ok()?;
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
        header.clear();
    }

    // "GET /callback?code=...&state=... HTTP/1.1"
    let target = request_line.split_whitespace().nth(1).unwrap_or("");
    let Some(query) = target.strip_prefix("/callback?") else {
        respond(&mut stream, "404 Not Found", "Not found");
        return None;
    };
    let param = |name: &str| {
        query.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (k == name).then(|| {
                percent_decode_str(&v.replace('+', " "))
                    .decode_utf8_lossy()
                    .into_owned()
            })
        })
    };

    let result = if param("state").as_deref() != Some(state) {
        Err(format!(
            "{} {}",
            login_failed(),
            tr(
                "the browser returned an unexpected state. Try again.",
                "Der Browser lieferte einen unerwarteten Status. Versuche es erneut.",
            )
        ))
    } else if let Some(code) = param("code").filter(|c| !c.is_empty()) {
        Ok(code)
    } else {
        let reason = param("error_description")
            .or_else(|| param("error"))
            .unwrap_or_else(|| tr("no authorization code", "kein Autorisierungscode").into());
        Err(format!(
            "{} {reason}",
            tr(
                "Trello login was not completed:",
                "Trello-Anmeldung wurde nicht abgeschlossen:"
            )
        ))
    };

    Some((stream, result))
}

fn respond(stream: &mut TcpStream, status: &str, message: &str) {
    let message = message
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Trello Tray</title>\
         <body style=\"font-family:system-ui,sans-serif;text-align:center;padding:4em\">\
         <h2>{message}</h2><p>You can close this tab.</p></body>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn login_failed() -> &'static str {
    tr("Trello login failed:", "Trello-Anmeldung fehlgeschlagen:")
}
