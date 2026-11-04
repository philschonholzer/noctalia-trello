use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::auth::{self, Account, Tokens};
use crate::config::{ApiKey, BoardSpec, Config};

const API: &str = "https://api.trello.com/1";
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub struct Task {
    pub name: String,
    pub board: String,
    pub url: String,
}

#[derive(Deserialize)]
struct Board {
    name: String,
    #[serde(default)]
    lists: Vec<List>,
}

#[derive(Deserialize)]
struct List {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Card {
    name: String,
    short_url: String,
    id_list: String,
    pos: f64,
}

#[derive(Debug)]
pub enum Error {
    /// Not logged in, or the login expired or was revoked. Logging in again fixes it.
    Auth(String),
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Auth(m) | Error::Other(m) => f.write_str(m),
        }
    }
}

pub enum Credentials {
    ApiKey(ApiKey),
    OAuth(Tokens),
}

impl Credentials {
    /// API key from the config if set, else the OAuth login from the keyring.
    pub fn load(cfg: &Config) -> Result<Self, Error> {
        if let Some(key) = &cfg.api_key {
            return Ok(Credentials::ApiKey(key.clone()));
        }
        match auth::load() {
            Ok(Some(tokens)) => Ok(Credentials::OAuth(tokens)),
            Ok(None) => Err(Error::Auth(
                "Log in to see the Trello cards assigned to you.".into(),
            )),
            Err(e) => Err(Error::Other(e)),
        }
    }
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(concat!("trello-tray/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

pub struct Client {
    agent: ureq::Agent,
    credentials: Credentials,
    /// (board name, list name) -> list id. Rebuilt when a configured list is missing.
    lists: HashMap<(String, String), String>,
}

impl Client {
    pub fn new(credentials: Credentials) -> Self {
        Self {
            agent: agent(),
            credentials,
            lists: HashMap::new(),
        }
    }

    pub fn account(&self) -> Account {
        match self.credentials {
            Credentials::ApiKey(_) => Account::ApiKey,
            Credentials::OAuth(_) => Account::LoggedIn,
        }
    }

    /// Whether this client still matches the credentials configured in `cfg`.
    pub fn matches(&self, cfg: &Config) -> bool {
        match (&self.credentials, &cfg.api_key) {
            (Credentials::ApiKey(a), Some(b)) => a == b,
            (Credentials::OAuth(_), None) => true,
            _ => false,
        }
    }

    fn get<T: DeserializeOwned>(&mut self, path: &str, query: &[(&str, &str)]) -> Result<T, Error> {
        if matches!(&self.credentials, Credentials::OAuth(t) if t.expired()) {
            self.refresh_tokens()?;
        }
        match self.request(path, query) {
            // The access token may have been revoked before its expiry.
            Err(Error::Auth(_)) if matches!(self.credentials, Credentials::OAuth(_)) => {
                self.refresh_tokens()?;
                self.request(path, query)
            }
            result => result,
        }
    }

    fn request<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, Error> {
        let mut req = self.agent.get(format!("{API}{path}"));
        req = match &self.credentials {
            Credentials::ApiKey(k) => req.query("key", &k.key).query("token", &k.token),
            Credentials::OAuth(t) => {
                req.header("Authorization", format!("Bearer {}", t.access_token))
            }
        };
        for (k, v) in query {
            req = req.query(*k, *v);
        }
        let mut res = req.call().map_err(|e| match e {
            ureq::Error::StatusCode(401) => match self.credentials {
                Credentials::ApiKey(_) => {
                    Error::Other("Authentication failed. Check your API key and token.".into())
                }
                Credentials::OAuth(_) => {
                    Error::Auth("Trello rejected your login. Log in again.".into())
                }
            },
            ureq::Error::StatusCode(code) => {
                Error::Other(format!("Trello returned HTTP {code} for {path}"))
            }
            e => Error::Other(format!("Network error: {e}")),
        })?;
        res.body_mut()
            .read_json()
            .map_err(|e| Error::Other(format!("Unexpected response from {path}: {e}")))
    }

    fn refresh_tokens(&mut self) -> Result<(), Error> {
        let Credentials::OAuth(tokens) = &self.credentials else {
            return Ok(());
        };
        let tokens = auth::refresh(&self.agent, tokens)?;
        // The old refresh token is now invalid, so the new one must be stored.
        if let Err(e) = auth::save(&tokens) {
            eprintln!("trello-tray: {e}");
        }
        self.credentials = Credentials::OAuth(tokens);
        Ok(())
    }

    /// One request resolves every board and list the user can see.
    fn resolve_lists(&mut self, specs: &[BoardSpec]) -> Result<(), Error> {
        let boards: Vec<Board> = self.get(
            "/members/me/boards",
            &[
                ("filter", "open"),
                ("fields", "name"),
                ("lists", "open"),
                ("list_fields", "name"),
            ],
        )?;
        self.lists = specs
            .iter()
            .filter_map(|spec| {
                let board = find_by_name(&boards, &spec.board, |b| &b.name)?;
                let list = find_by_name(&board.lists, &spec.list, |l| &l.name)?;
                Some(((spec.board.clone(), spec.list.clone()), list.id.clone()))
            })
            .collect();
        Ok(())
    }

    /// Fetches the user's open cards and returns those in the configured lists,
    /// ordered by configured board order, then by position in the list.
    pub fn fetch_tasks(&mut self, specs: &[BoardSpec]) -> Result<Vec<Task>, Error> {
        let key = |s: &BoardSpec| (s.board.clone(), s.list.clone());
        if specs.iter().any(|s| !self.lists.contains_key(&key(s))) {
            self.resolve_lists(specs)?;
            for s in specs.iter().filter(|s| !self.lists.contains_key(&key(s))) {
                eprintln!(
                    "trello-tray: list '{}' not found on board '{}'",
                    s.list, s.board
                );
            }
        }

        let mut cards: Vec<Card> = self.get(
            "/members/me/cards",
            &[("filter", "open"), ("fields", "name,shortUrl,idList,pos")],
        )?;
        cards.sort_by(|a, b| a.pos.total_cmp(&b.pos));

        let mut tasks = Vec::new();
        for spec in specs {
            let Some(list_id) = self.lists.get(&key(spec)) else {
                continue;
            };
            tasks.extend(
                cards
                    .iter()
                    .filter(|c| &c.id_list == list_id)
                    .map(|c| Task {
                        name: c.name.clone(),
                        board: spec.board.clone(),
                        url: c.short_url.clone(),
                    }),
            );
        }
        Ok(tasks)
    }
}

/// Strips decoration such as a leading emoji ("⚙️ In Arbeit" -> "In Arbeit").
fn normalize(name: &str) -> &str {
    name.trim_start_matches(|c: char| !c.is_alphanumeric())
        .trim_end()
}

/// Exact name match first, then a match ignoring leading emoji and symbols.
fn find_by_name<'a, T>(items: &'a [T], wanted: &str, name: impl Fn(&T) -> &str) -> Option<&'a T> {
    items.iter().find(|i| name(i) == wanted).or_else(|| {
        let wanted = normalize(wanted);
        items.iter().find(|i| normalize(name(i)) == wanted)
    })
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn normalize_strips_leading_emoji() {
        assert_eq!(normalize("⚙️ In Arbeit"), "In Arbeit");
        assert_eq!(normalize("🚀In Umsetzung "), "In Umsetzung");
        assert_eq!(normalize("In Arbeit"), "In Arbeit");
        assert_eq!(normalize("2026 Planung"), "2026 Planung");
    }
}
