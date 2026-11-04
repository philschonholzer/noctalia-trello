use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::config::{BoardSpec, Config};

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

pub struct Client {
    agent: ureq::Agent,
    key: String,
    token: String,
    /// (board name, list name) -> list id. Rebuilt when a configured list is missing.
    lists: HashMap<(String, String), String>,
}

impl Client {
    pub fn new(cfg: &Config) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .user_agent(concat!("trello-tray/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self {
            agent,
            key: cfg.api_key.clone(),
            token: cfg.token.clone(),
            lists: HashMap::new(),
        }
    }

    pub fn same_credentials(&self, cfg: &Config) -> bool {
        self.key == cfg.api_key && self.token == cfg.token
    }

    fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, String> {
        let mut req = self
            .agent
            .get(format!("{API}{path}"))
            .query("key", &self.key)
            .query("token", &self.token);
        for (k, v) in query {
            req = req.query(*k, *v);
        }
        let mut res = req.call().map_err(|e| match e {
            ureq::Error::StatusCode(401) => {
                "Authentication failed. Check your API key and token.".to_string()
            }
            ureq::Error::StatusCode(code) => format!("Trello returned HTTP {code} for {path}"),
            e => format!("Network error: {e}"),
        })?;
        res.body_mut()
            .read_json()
            .map_err(|e| format!("Unexpected response from {path}: {e}"))
    }

    /// One request resolves every board and list the user can see.
    fn resolve_lists(&mut self, specs: &[BoardSpec]) -> Result<(), String> {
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
    pub fn fetch_tasks(&mut self, specs: &[BoardSpec]) -> Result<Vec<Task>, String> {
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
