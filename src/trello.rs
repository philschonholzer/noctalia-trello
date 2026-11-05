use crate::i18n::tr;
use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::auth::{self, Account, Tokens};
use crate::config::{ApiKey, Config, UiState};

const API: &str = "https://api.trello.com/1";
const TIMEOUT: Duration = Duration::from_secs(15);

/// Lists whose cards count as "in progress", compared case-insensitively
/// after stripping leading emoji. The first match on a board wins.
const IN_PROGRESS_LISTS: &[&str] = &[
    "In Arbeit",
    "In Umsetzung",
    "In Progress",
    "Doing",
    "Work in Progress",
    "WIP",
];

pub fn no_list_info() -> &'static str {
    tr(
        "No \"In Arbeit\" list found. Choose one in the tray menu under \"Board lists\".",
        "Keine Liste «In Arbeit» gefunden. Wähle eine im Tray-Menü unter «Board-Listen».",
    )
}

#[derive(Debug, Clone)]
pub struct Task {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct BoardTasks {
    pub board: String,
    /// `None` if the board has no in-progress list.
    pub tasks: Option<Vec<Task>>,
}

/// A shown board and its lists, for choosing the list in the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardInfo {
    pub name: String,
    pub lists: Vec<String>,
    /// List chosen in the tray menu, if it still exists.
    pub chosen: Option<String>,
    /// List from the config or the automatic match.
    pub default: Option<String>,
}

impl BoardInfo {
    pub fn current(&self) -> Option<&str> {
        self.chosen.as_deref().or(self.default.as_deref())
    }
}

pub struct Fetched {
    pub tasks: Vec<BoardTasks>,
    pub boards: Vec<BoardInfo>,
}

impl BoardTasks {
    pub fn count(groups: &[BoardTasks]) -> usize {
        groups
            .iter()
            .filter_map(|g| g.tasks.as_ref())
            .map(Vec::len)
            .sum()
    }
}

#[derive(Deserialize)]
struct Member {
    id: String,
}

#[derive(Deserialize)]
struct Board {
    name: String,
    #[serde(default)]
    lists: Vec<List>,
    #[serde(default)]
    memberships: Vec<Membership>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Membership {
    id_member: String,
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
                tr(
                    "Log in to see the Trello cards assigned to you.",
                    "Melde dich an, um deine zugewiesenen Trello-Karten zu sehen.",
                )
                .into(),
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
    /// The logged-in member's id, looked up once.
    member_id: Option<String>,
}

impl Client {
    pub fn new(credentials: Credentials) -> Self {
        Self {
            agent: agent(),
            credentials,
            member_id: None,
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
                Credentials::ApiKey(_) => Error::Other(
                    tr(
                        "Authentication failed. Check your API key and token.",
                        "Authentifizierung fehlgeschlagen. Prüfe API-Key und Token.",
                    )
                    .into(),
                ),
                Credentials::OAuth(_) => Error::Auth(
                    tr(
                        "Trello rejected your login. Log in again.",
                        "Trello hat deine Anmeldung abgelehnt. Melde dich erneut an.",
                    )
                    .into(),
                ),
            },
            ureq::Error::StatusCode(code) => Error::Other(format!(
                "{} HTTP {code} ({path})",
                tr("Trello returned", "Trello antwortete mit")
            )),
            e => Error::Other(format!("{} {e}", tr("Network error:", "Netzwerkfehler:"))),
        })?;
        res.body_mut().read_json().map_err(|e| {
            Error::Other(format!(
                "{} {path}: {e}",
                tr("Unexpected response from", "Unerwartete Antwort von")
            ))
        })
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

    fn member_id(&mut self) -> Result<String, Error> {
        if let Some(id) = &self.member_id {
            return Ok(id.clone());
        }
        let me: Member = self.get("/members/me", &[("fields", "id")])?;
        self.member_id = Some(me.id.clone());
        Ok(me.id)
    }

    /// Fetches the open cards assigned to the user, grouped by board in Trello's
    /// board order. Only boards the user is a member of and that aren't hidden are
    /// included; a board without a list to use is included with `tasks: None`,
    /// a board whose list holds none of the user's cards is left out.
    ///
    /// The list of a board is the one chosen in the tray menu (`ui`), else the one
    /// in the config, else the first in-progress list.
    pub fn fetch_tasks(&mut self, cfg: &Config, ui: &UiState) -> Result<Fetched, Error> {
        let me = self.member_id()?;
        let boards: Vec<Board> = self.get(
            "/members/me/boards",
            &[
                ("filter", "open"),
                ("fields", "name,memberships"),
                ("lists", "open"),
                ("list_fields", "name"),
            ],
        )?;
        let mut cards: Vec<Card> = self.get(
            "/members/me/cards",
            &[("filter", "open"), ("fields", "name,shortUrl,idList,pos")],
        )?;
        cards.sort_by(|a, b| a.pos.total_cmp(&b.pos));

        let mut fetched = Fetched {
            tasks: Vec::new(),
            boards: Vec::new(),
        };
        for board in boards
            .iter()
            .filter(|b| b.memberships.iter().any(|m| m.id_member == me))
            .filter(|b| !cfg.hidden_boards.iter().any(|h| h == b.name.trim()))
        {
            let name = board.name.trim();
            let named = |map: &crate::config::BoardLists| {
                map.get(name)
                    .and_then(|wanted| list_by_name(&board.lists, wanted))
            };
            let chosen = named(&ui.board_lists);
            let default = named(&cfg.board_lists).or_else(|| in_progress_list(&board.lists));
            let list = chosen.or(default);
            fetched.boards.push(BoardInfo {
                name: name.to_owned(),
                lists: board.lists.iter().map(|l| l.name.clone()).collect(),
                chosen: chosen.map(|l| l.name.clone()),
                default: default.map(|l| l.name.clone()),
            });

            let tasks = list.map(|list| {
                cards
                    .iter()
                    .filter(|c| c.id_list == list.id)
                    .map(|c| Task {
                        name: c.name.clone(),
                        url: c.short_url.clone(),
                    })
                    .collect::<Vec<_>>()
            });
            if tasks.as_ref().is_some_and(Vec::is_empty) {
                continue;
            }
            fetched.tasks.push(BoardTasks {
                board: name.to_owned(),
                tasks,
            });
        }
        Ok(fetched)
    }
}

/// Strips decoration such as a leading emoji ("⚙️ In Arbeit" -> "In Arbeit").
fn normalize(name: &str) -> &str {
    name.trim_start_matches(|c: char| !c.is_alphanumeric())
        .trim_end()
}

/// Exact match first, then one ignoring case and leading emoji.
fn list_by_name<'a>(lists: &'a [List], wanted: &str) -> Option<&'a List> {
    lists.iter().find(|l| l.name.trim() == wanted).or_else(|| {
        let wanted = normalize(wanted);
        lists
            .iter()
            .find(|l| normalize(&l.name).eq_ignore_ascii_case(wanted))
    })
}

fn in_progress_list(lists: &[List]) -> Option<&List> {
    lists.iter().find(|l| {
        let name = normalize(&l.name);
        IN_PROGRESS_LISTS
            .iter()
            .any(|w| name.eq_ignore_ascii_case(w))
    })
}

#[cfg(test)]
mod tests {
    use super::{List, in_progress_list, normalize};

    #[test]
    fn normalize_strips_leading_emoji() {
        assert_eq!(normalize("⚙️ In Arbeit"), "In Arbeit");
        assert_eq!(normalize("🚀In Umsetzung "), "In Umsetzung");
        assert_eq!(normalize("In Arbeit"), "In Arbeit");
        assert_eq!(normalize("2026 Planung"), "2026 Planung");
    }

    #[test]
    fn finds_in_progress_list() {
        let lists = |names: &[&str]| -> Vec<List> {
            names
                .iter()
                .map(|n| List {
                    id: n.to_string(),
                    name: n.to_string(),
                })
                .collect()
        };
        let found = |names: &[&str]| in_progress_list(&lists(names)).map(|l| l.name.clone());
        assert_eq!(
            found(&["Bereit", "⚙️ In Arbeit"]).as_deref(),
            Some("⚙️ In Arbeit")
        );
        assert_eq!(found(&["In Umsetzung"]).as_deref(), Some("In Umsetzung"));
        assert_eq!(found(&["in progress"]).as_deref(), Some("in progress"));
        assert_eq!(found(&["In Arbeit (max. 5)", "Potential"]), None);
    }
}
