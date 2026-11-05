use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::auth::{self, Account};
use crate::config;
use crate::trello::{Client, Credentials, Error, Fetched};

/// Retry interval while the config is missing or invalid.
const CONFIG_RETRY: Duration = Duration::from_secs(30);

pub enum Command {
    Refresh,
    /// The stored login changed; read it from the keyring again.
    Reload,
    Logout,
}

pub enum Event {
    Started,
    Finished {
        result: Result<Fetched, String>,
        open_command: Option<String>,
        account: Account,
    },
}

/// Starts the background fetch loop. Every command also triggers an immediate refresh.
pub fn spawn(emit: impl Fn(Event) + Send + 'static) -> Sender<Command> {
    let (tx, rx) = mpsc::channel::<Command>();
    thread::Builder::new()
        .name("fetcher".into())
        .spawn(move || {
            let mut client: Option<Client> = None;
            loop {
                emit(Event::Started);
                let (result, open_command, account, wait) = match config::load() {
                    Err(e) => (Err(e), None, Account::Unknown, CONFIG_RETRY),
                    Ok(cfg) => {
                        if client.as_ref().is_some_and(|c| !c.matches(&cfg)) {
                            client = None;
                        }
                        let fetched = match &mut client {
                            Some(c) => Ok(c),
                            slot => Credentials::load(&cfg).map(|c| slot.insert(Client::new(c))),
                        }
                        .and_then(|c| c.fetch_tasks(&cfg, &config::load_ui_state()));
                        match fetched {
                            Ok(tasks) => {
                                let account =
                                    client.as_ref().map_or(Account::Unknown, Client::account);
                                (Ok(tasks), cfg.open_command, account, cfg.refresh_interval)
                            }
                            Err(Error::Auth(e)) => {
                                client = None;
                                (
                                    Err(e),
                                    cfg.open_command,
                                    Account::LoggedOut,
                                    cfg.refresh_interval,
                                )
                            }
                            Err(Error::Other(e)) => {
                                let account = match (&client, &cfg.api_key) {
                                    (Some(c), _) => c.account(),
                                    (None, Some(_)) => Account::ApiKey,
                                    (None, None) => Account::Unknown,
                                };
                                (Err(e), cfg.open_command, account, cfg.refresh_interval)
                            }
                        }
                    }
                };
                if let Err(e) = &result {
                    eprintln!("trello-tray: {e}");
                }
                emit(Event::Finished {
                    result,
                    open_command,
                    account,
                });

                let first = match rx.recv_timeout(wait) {
                    Ok(command) => command,
                    Err(RecvTimeoutError::Timeout) => Command::Refresh,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                for command in std::iter::once(first).chain(rx.try_iter()) {
                    match command {
                        Command::Refresh => {}
                        Command::Reload => client = None,
                        Command::Logout => {
                            client = None;
                            if let Err(e) = auth::clear() {
                                eprintln!("trello-tray: {e}");
                            }
                        }
                    }
                }
            }
        })
        .expect("failed to spawn fetcher thread");
    tx
}
