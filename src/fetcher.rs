use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::config;
use crate::trello::{Client, Task};

/// Retry interval while the config is missing or invalid.
const CONFIG_RETRY: Duration = Duration::from_secs(30);

pub enum Event {
    Started,
    Finished {
        result: Result<Vec<Task>, String>,
        open_command: Option<String>,
    },
}

/// Starts the background fetch loop. Send `()` to trigger an immediate refresh.
pub fn spawn(emit: impl Fn(Event) + Send + 'static) -> Sender<()> {
    let (tx, rx) = mpsc::channel::<()>();
    thread::Builder::new()
        .name("fetcher".into())
        .spawn(move || {
            let mut client: Option<Client> = None;
            loop {
                emit(Event::Started);
                let (result, open_command, wait) = match config::load() {
                    Err(e) => (Err(e), None, CONFIG_RETRY),
                    Ok(cfg) => {
                        let client = match &mut client {
                            Some(c) if c.same_credentials(&cfg) => c,
                            slot => slot.insert(Client::new(&cfg)),
                        };
                        let result = client.fetch_tasks(&cfg.boards);
                        (result, cfg.open_command, cfg.refresh_interval)
                    }
                };
                if let Err(e) = &result {
                    eprintln!("trello-tray: {e}");
                }
                emit(Event::Finished {
                    result,
                    open_command,
                });

                match rx.recv_timeout(wait) {
                    Ok(()) | Err(RecvTimeoutError::Timeout) => while rx.try_recv().is_ok() {},
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .expect("failed to spawn fetcher thread");
    tx
}
