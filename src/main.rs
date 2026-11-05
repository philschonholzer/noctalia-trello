mod app;
mod auth;
mod config;
mod fetcher;
mod i18n;
mod icon;
mod tray;
mod trello;

use std::process::ExitCode;

slint::include_modules!();

const HELP: &str = "\
trello-tray: status bar app showing your in-progress Trello cards

Usage: trello-tray [--config <file>] [--login | --logout | --once | --config-path | --help | --version]

  --config <file>  Load this config file instead of the default one
  --login          Log in to Trello in your browser and store the login in the system keyring
  --logout         Remove the stored login from the system keyring
  --once           Fetch tasks once, print them and exit
  --config-path    Print the config file location and exit
";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args
        .iter()
        .position(|a| a == "--config" || a.starts_with("--config="))
    {
        let arg = args.remove(i);
        let path = match arg.strip_prefix("--config=") {
            Some(p) => p.to_owned(),
            None if i < args.len() => args.remove(i),
            None => {
                eprint!("--config needs a file path\n\n{HELP}");
                return ExitCode::FAILURE;
            }
        };
        config::set_path(path.into());
    }
    if args.len() > 1 {
        eprint!("too many arguments\n\n{HELP}");
        return ExitCode::FAILURE;
    }
    match args.first().map(String::as_str) {
        None => run(),
        Some("--once") => once(),
        Some("--login") => login(),
        Some("--logout") => logout(),
        Some("--config-path") => {
            println!("{}", config::path().display());
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("trello-tray {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprint!("unknown argument '{other}'\n\n{HELP}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> ExitCode {
    let selector = slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into());

    #[cfg(target_os = "macos")]
    let selector = {
        use slint::winit_030::winit::platform::macos::{
            ActivationPolicy, EventLoopBuilderExtMacOS,
        };
        let mut builder = slint::winit_030::winit::event_loop::EventLoop::with_user_event();
        // Menu bar only: no Dock icon, no app switcher entry.
        builder.with_activation_policy(ActivationPolicy::Accessory);
        selector.with_winit_event_loop_builder(builder)
    };

    if let Err(e) = selector.select() {
        eprintln!("trello-tray: cannot initialize UI backend: {e}");
        return ExitCode::FAILURE;
    }
    if let Err(e) = slint::invoke_from_event_loop(app::start) {
        eprintln!("trello-tray: {e}");
        return ExitCode::FAILURE;
    }
    match slint::run_event_loop_until_quit() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("trello-tray: {e}");
            ExitCode::FAILURE
        }
    }
}

fn once() -> ExitCode {
    let result = config::load().and_then(|cfg| {
        trello::Credentials::load(&cfg)
            .and_then(|c| trello::Client::new(c).fetch_tasks(&cfg, &config::load_ui_state()))
            .map(|f| f.tasks)
            .map_err(|e| match e {
                trello::Error::Auth(m) => format!(
                    "{m} {}",
                    i18n::tr(
                        "Run `trello-tray --login`.",
                        "Führe `trello-tray --login` aus."
                    )
                ),
                trello::Error::Other(m) => m,
            })
    });
    match result {
        Ok(groups) => {
            for group in &groups {
                println!("{}", group.board);
                match &group.tasks {
                    Some(tasks) => {
                        for task in tasks {
                            println!("  {}  {}", task.name, task.url);
                        }
                    }
                    None => println!("  {}", trello::no_list_info()),
                }
            }
            if trello::BoardTasks::count(&groups) == 0 {
                println!(
                    "{}",
                    i18n::tr("No tasks in progress", "Keine Aufgaben in Arbeit")
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn login() -> ExitCode {
    let result = auth::Login::start()
        .and_then(|login| {
            println!(
                "{}\n\n  {}\n",
                i18n::tr(
                    "Opening your browser to log in to Trello. If it doesn't open, visit:",
                    "Der Browser wird für die Trello-Anmeldung geöffnet. Falls nicht, öffne:",
                ),
                login.url()
            );
            app::open_in_browser(login.url());
            login.finish()
        })
        .and_then(|tokens| auth::save(&tokens));
    match result {
        Ok(()) => {
            println!("{}", i18n::tr("Logged in.", "Angemeldet."));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("trello-tray: {e}");
            ExitCode::FAILURE
        }
    }
}

fn logout() -> ExitCode {
    match auth::clear() {
        Ok(()) => {
            println!("{}", i18n::tr("Logged out.", "Abgemeldet."));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("trello-tray: {e}");
            ExitCode::FAILURE
        }
    }
}
