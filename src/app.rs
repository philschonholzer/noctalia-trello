use crate::i18n::tr;
use std::cell::RefCell;
use std::process;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};

use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};

use crate::auth::{self, Account};
use crate::config;
use crate::fetcher::{self, Command, Event};
use crate::icon::TrayState;
use crate::tray::Tray;
use crate::trello::{self, BoardInfo, BoardTasks};
use crate::{Popup, Row, RowKind};

/// A tray click right after the popup closed through focus loss is the same
/// click that caused the focus loss, so it shouldn't reopen the popup.
const REOPEN_GUARD: Duration = Duration::from_millis(300);

pub enum Action {
    Toggle,
    Hide,
    FocusLost,
    Refresh,
    Open(String),
    Login,
    LoginFinished(Result<(), String>),
    Logout,
    Tick,
    /// Uses `list` for `board`, or the default list if `None`.
    SetBoardList {
        board: String,
        list: Option<String>,
    },
    Quit,
    Fetch(Event),
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `action` on the UI thread. Safe to call from any thread.
pub fn dispatch(action: Action) {
    let _ = slint::invoke_from_event_loop(move || {
        APP.with_borrow_mut(|app| {
            if let Some(app) = app {
                app.handle(action);
            }
        })
    });
}

/// Creates the app on the UI thread. Call from inside the running event loop.
pub fn start() {
    let tray = match Tray::new(TrayState::Loading) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("trello-tray: {e}");
            let _ = slint::quit_event_loop();
            return;
        }
    };
    let refresh = fetcher::spawn(|event| dispatch(Action::Fetch(event)));
    APP.set(Some(App {
        tasks: Vec::new(),
        boards: Vec::new(),
        error: None,
        last_update: None,
        loading: true,
        open_command: None,
        account: Account::Unknown,
        login_url: None,
        refresh,
        tray,
        popup: None,
        hidden_at: None,
    }));
}

struct OpenPopup {
    ui: Popup,
    _tick: Timer,
}

struct App {
    tasks: Vec<BoardTasks>,
    /// Shown in the tray menu; kept when a refresh fails.
    boards: Vec<BoardInfo>,
    error: Option<String>,
    last_update: Option<SystemTime>,
    loading: bool,
    open_command: Option<String>,
    account: Account,
    /// Authorization page of the browser login in progress.
    login_url: Option<String>,
    refresh: Sender<Command>,
    tray: Tray,
    popup: Option<OpenPopup>,
    hidden_at: Option<Instant>,
}

impl App {
    fn handle(&mut self, action: Action) {
        match action {
            Action::Toggle => {
                if self.popup.is_some() {
                    self.hide();
                } else if self.hidden_at.is_some_and(|t| t.elapsed() < REOPEN_GUARD) {
                    self.hidden_at = None;
                } else {
                    self.show();
                }
            }
            Action::Hide => self.hide(),
            Action::FocusLost => {
                self.hide();
                self.hidden_at = Some(Instant::now());
            }
            Action::Refresh => {
                let _ = self.refresh.send(Command::Refresh);
            }
            Action::Open(url) => {
                open_url(self.open_command.as_deref(), &url);
                self.hide();
            }
            Action::Login => self.login(),
            Action::LoginFinished(result) => {
                self.login_url = None;
                if let Err(e) = result {
                    eprintln!("trello-tray: {e}");
                    self.error = Some(e);
                }
                self.sync_status();
            }
            Action::Logout => {
                let _ = self.refresh.send(Command::Logout);
            }
            Action::Tick => self.sync_status(),
            Action::SetBoardList { board, list } => {
                let mut state = config::load_ui_state();
                match list {
                    Some(list) => state.board_lists.insert(board, list),
                    None => state.board_lists.remove(&board),
                };
                if let Err(e) = config::save_ui_state(&state) {
                    eprintln!("trello-tray: {e}");
                    self.error = Some(e);
                    self.sync_status();
                }
                let _ = self.refresh.send(Command::Refresh);
            }
            Action::Quit => {
                self.hide();
                let _ = slint::quit_event_loop();
            }
            Action::Fetch(Event::Started) => {
                self.loading = true;
                self.sync_status();
            }
            Action::Fetch(Event::Finished {
                result,
                open_command,
                account,
            }) => {
                self.loading = false;
                self.open_command = open_command;
                if account != self.account {
                    self.account = account;
                    self.tray.set_account(account);
                }
                match result {
                    Ok(fetched) => {
                        self.tasks = fetched.tasks;
                        if fetched.boards != self.boards {
                            self.tray.set_boards(&fetched.boards);
                            self.boards = fetched.boards;
                        }
                        self.error = None;
                        self.last_update = Some(SystemTime::now());
                    }
                    Err(e) => {
                        self.tasks.clear();
                        self.error = Some(e);
                    }
                }
                self.tray.set_state(match &self.error {
                    Some(e) => TrayState::Error(e.clone()),
                    None => TrayState::Tasks(BoardTasks::count(&self.tasks)),
                });
                self.sync_rows();
                self.sync_status();
            }
        }
    }

    fn show(&mut self) {
        let ui = match Popup::new() {
            Ok(ui) => ui,
            Err(e) => {
                eprintln!("trello-tray: cannot create popup: {e}");
                return;
            }
        };
        ui.on_dismiss(|| dispatch(Action::Hide));
        ui.on_refresh(|| dispatch(Action::Refresh));
        ui.on_open(|url| dispatch(Action::Open(url.into())));
        ui.on_login(|| dispatch(Action::Login));

        let focused = Rc::new(RefCell::new(false));
        ui.window().on_winit_window_event(move |_, event| {
            if let WindowEvent::Focused(now) = event {
                if *now {
                    *focused.borrow_mut() = true;
                } else if *focused.borrow() {
                    dispatch(Action::FocusLost);
                }
            }
            EventResult::Propagate
        });

        if let Some((x, y, w, h)) = self.tray.anchor() {
            let width = (600.0 * ui.window().scale_factor()) as i32;
            ui.window().set_position(slint::PhysicalPosition::new(
                (x + w as i32 / 2 - width / 2).max(0),
                y + h as i32 + 4,
            ));
        }

        let tick = Timer::default();
        tick.start(TimerMode::Repeated, Duration::from_secs(1), || {
            dispatch(Action::Tick)
        });

        self.popup = Some(OpenPopup { ui, _tick: tick });
        self.sync_rows();
        self.sync_status();

        let ui = &self.popup.as_ref().unwrap().ui;
        if let Err(e) = ui.show() {
            eprintln!("trello-tray: cannot show popup: {e}");
            self.popup = None;
            return;
        }
        ui.window().with_winit_window(|w| w.focus_window());
        let _ = self.refresh.send(Command::Refresh);
    }

    /// Opens the Trello authorization page; a background thread waits for the redirect.
    fn login(&mut self) {
        if let Some(url) = &self.login_url {
            open_in_browser(url);
            return;
        }
        let login = match auth::Login::start() {
            Ok(login) => login,
            Err(e) => {
                eprintln!("trello-tray: {e}");
                self.error = Some(e);
                self.sync_status();
                return;
            }
        };
        open_in_browser(login.url());
        self.login_url = Some(login.url().to_owned());
        self.sync_status();

        let refresh = self.refresh.clone();
        let spawned = std::thread::Builder::new()
            .name("login".into())
            .spawn(move || {
                let result = login.finish().and_then(|tokens| auth::save(&tokens));
                if result.is_ok() {
                    let _ = refresh.send(Command::Reload);
                }
                dispatch(Action::LoginFinished(result));
            });
        if let Err(e) = spawned {
            self.login_url = None;
            self.error = Some(format!(
                "{} {e}",
                tr(
                    "Cannot start login:",
                    "Anmeldung kann nicht gestartet werden:"
                )
            ));
            self.sync_status();
        }
    }

    /// Drops the window entirely so the app idles with minimal memory.
    fn hide(&mut self) {
        if let Some(popup) = self.popup.take() {
            let _ = popup.ui.hide();
            drop(popup);
            // Hand the freed window buffers back to the OS instead of keeping them in the heap.
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            unsafe {
                libc::malloc_trim(0);
            }
        }
    }

    fn sync_rows(&self) {
        let Some(popup) = &self.popup else { return };
        let mut rows: Vec<Row> = Vec::new();
        for group in &self.tasks {
            rows.push(Row {
                kind: RowKind::Header,
                text: group.board.as_str().into(),
                url: Default::default(),
            });
            match &group.tasks {
                Some(tasks) => rows.extend(tasks.iter().map(|t| Row {
                    kind: RowKind::Task,
                    text: t.name.as_str().into(),
                    url: t.url.as_str().into(),
                })),
                None => rows.push(Row {
                    kind: RowKind::Info,
                    text: trello::no_list_info().into(),
                    url: Default::default(),
                }),
            }
        }
        popup.ui.set_rows(ModelRc::new(VecModel::from(rows)));
    }

    fn sync_status(&self) {
        let Some(popup) = &self.popup else { return };
        let ui = &popup.ui;
        ui.set_error(self.error.clone().unwrap_or_default().into());
        ui.set_logged_out(self.account == Account::LoggedOut);
        ui.set_logging_in(self.login_url.is_some());
        ui.set_loading(self.loading);
        ui.set_updated(
            self.last_update
                .map(|t| format!("{} {}", tr("Updated", "Aktualisiert"), time_ago(t)))
                .unwrap_or_default()
                .into(),
        );
    }
}

fn time_ago(t: SystemTime) -> String {
    let secs = t.elapsed().map(|d| d.as_secs()).unwrap_or(0);
    let (n, unit) = match secs {
        0..10 => return tr("just now", "gerade eben").into(),
        10..60 => (secs, "s"),
        60..3600 => (secs / 60, "m"),
        3600..86400 => (secs / 3600, "h"),
        _ => (secs / 86400, "d"),
    };
    if crate::i18n::german() {
        format!("vor {n}{unit}")
    } else {
        format!("{n}{unit} ago")
    }
}

fn in_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|p| p.join(program).is_file()))
}

const SYSTEM_OPENER: &str = if cfg!(target_os = "macos") {
    "open"
} else {
    "xdg-open"
};

fn open_url(open_command: Option<&str>, url: &str) {
    let command = match open_command {
        Some(c) => c,
        None if in_path("webapp-trello") => "webapp-trello",
        None => SYSTEM_OPENER,
    };
    run_with_url(command, url);
}

/// Opens `url` in the default browser, ignoring `open_command`.
pub fn open_in_browser(url: &str) {
    run_with_url(SYSTEM_OPENER, url);
}

fn run_with_url(command: &str, url: &str) {
    let mut parts = command.split_whitespace();
    let Some(program) = parts.next() else { return };
    match process::Command::new(program).args(parts).arg(url).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("trello-tray: cannot run '{command}': {e}"),
    }
}
