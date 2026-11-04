# trello-tray

Standalone Linux/macOS status bar app (Rust + Slint). See README.md for layout.

- Dev shell: `nix develop` / direnv (`flake.nix`).
- Keep memory low: Slint software renderer only, no async runtime, popup window is dropped on close.
- UI-thread changes go through `app::dispatch(Action)`.
- Example config: `config.example.toml`.
