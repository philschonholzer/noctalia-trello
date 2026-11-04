# trello-tray

A small status bar app for Linux and macOS that shows the Trello cards assigned to you in the lists you choose.

- **Tray icon** with the task count (purple: tasks, grey: none, red: error). Left-click toggles the popup. Right-click opens a menu with Show tasks, Refresh and Quit.
- **Popup** lists tasks grouped by board. Click a task to open it. The footer shows when the list was last updated and has a refresh button. Esc, the × button or clicking elsewhere closes it.
- **Light:** about 6 MB of private memory while idle. While the popup is open, its window buffers add roughly 3 MB at 1× scaling or 11 MB at 2×. The popup window is destroyed when it closes, which frees those buffers.
- **Two API calls per refresh:** all of your open cards in one request, plus a board and list lookup that is cached between refreshes.

Built with Rust and [Slint](https://slint.dev) using its software renderer, so there's no webview and no GPU context. The tray uses StatusNotifierItem over D-Bus on Linux (no GTK) and `NSStatusItem` on macOS.

## Configuration

Copy `config.example.toml` to `~/.config/trello-tray/config.toml` (on macOS too). `trello-tray --config-path` prints the exact location, and `TRELLO_TRAY_CONFIG` overrides it.

```toml
refresh_interval = 300          # seconds, 60–3600
# open_command = "webapp-trello" # URL is appended; default: webapp-trello > xdg-open/open

[auth]                          # or TRELLO_API_KEY / TRELLO_TOKEN env vars
api_key = "..."
token = "..."

[[boards]]
board = "Work Projects"
list = "In Progress"
```

Get the API key and token at <https://trello.com/app-key>. Names are case-sensitive. Leading emoji and symbols are ignored, so `list = "In Arbeit"` also matches "⚙️ In Arbeit"; an exact match is preferred. A list that can't be found is reported on stderr and skipped.

The config is re-read on every refresh, so you don't need to restart after editing it.

## Development

```bash
direnv allow        # or: nix develop
cargo run
cargo run -- --once # fetch once and print to the terminal
```

The flake provides the Rust toolchain, `rust-analyzer`, `slint-lsp` and the Wayland/X11 libraries winit loads at runtime. `nix build` produces a package.

```
src/
  main.rs       CLI and event loop setup
  app.rs        UI-thread state, actions, popup lifecycle
  fetcher.rs    background refresh thread
  trello.rs     Trello API client
  config.rs     config loading
  icon.rs       tray icon rendering
  tray/         linux.rs (ksni) and macos.rs (tray-icon)
ui/popup.slint  popup UI
ui/icons/       Tabler icons (MIT)
```

Every UI change goes through `app::dispatch(Action)`, which runs on the UI thread and can be called from any thread. To add a feature, add an `Action`, handle it in `App::handle`, and add the matching properties and callbacks in `popup.slint`.

## Installing

**Linux**

```bash
make install-service   # ~/.local/bin/trello-tray + systemd user unit
```

This needs a StatusNotifierItem host: Noctalia, Waybar, KDE, or GNOME with the AppIndicator extension. If the bar starts after the app, the icon appears once the bar is up.

On Wayland the compositor decides where the popup goes, so it usually opens centred. On macOS it opens under the menu bar icon.

**macOS**

```bash
make install-app       # /Applications/Trello Tray.app + LaunchAgent
```

The app runs only in the menu bar, with no Dock icon.

**Nix / home-manager**

The flake exports a home-manager module that installs the package, writes `config.toml` from Nix and starts the app with your graphical session (systemd user service on Linux, LaunchAgent on macOS).

```nix
# flake.nix
inputs.trello-tray.url = "github:philschonholzer/noctalia-trello";
inputs.trello-tray.inputs.nixpkgs.follows = "nixpkgs";

# home-manager configuration
imports = [ inputs.trello-tray.homeManagerModules.default ];

programs.trello-tray = {
  enable = true;
  # File with TRELLO_API_KEY=... and TRELLO_TOKEN=... lines (keeps secrets out of the Nix store).
  environmentFile = "/run/agenix/trello-tray";
  settings = {
    refresh_interval = 300;
    open_command = "firefox --new-window";
    boards = [
      { board = "Work Projects"; list = "In Progress"; }
      { board = "Personal"; list = "In Arbeit"; }
    ];
  };
};
```

`settings` maps one to one onto `config.toml`. `programs.trello-tray.autostart = false` skips the service, and `package` overrides the package. Setting `settings.auth.api_key` and `settings.auth.token` works too, but puts them in the world-readable Nix store.

## License

MIT
