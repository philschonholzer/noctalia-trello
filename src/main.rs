mod app;
mod config;
mod fetcher;
mod icon;
mod tray;
mod trello;

use std::process::ExitCode;

slint::include_modules!();

const HELP: &str = "\
trello-tray: status bar app showing your in-progress Trello cards

Usage: trello-tray [--once | --config-path | --help | --version]

  --once         Fetch tasks once, print them and exit
  --config-path  Print the config file location and exit
";

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        None => run(),
        Some("--once") => once(),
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
    let result = config::load().and_then(|cfg| trello::Client::new(&cfg).fetch_tasks(&cfg.boards));
    match result {
        Ok(tasks) => {
            let mut board = "";
            for task in &tasks {
                if task.board != board {
                    board = &task.board;
                    println!("{board}");
                }
                println!("  {}  {}", task.name, task.url);
            }
            if tasks.is_empty() {
                println!("No tasks in progress");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
