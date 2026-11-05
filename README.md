# trello-tray

A small status bar app for Linux and macOS that shows the Trello cards assigned to you that are in progress, across all your boards.

- **Tray icon** with the task count (purple: tasks, grey: none, red: error). Left-click toggles the popup. Right-click opens a menu with Show tasks, Refresh, Log in or Log out, Board lists, and Quit.
- **Popup** lists tasks grouped by board. A board without a list to use shows a short note instead. Click a task to open it. The footer shows when the list was last updated and has a refresh button. Esc, the × button or clicking elsewhere closes it.
- **Light:** about 6 MB of private memory while idle. While the popup is open, its window buffers add roughly 3 MB at 1× scaling or 11 MB at 2×. The popup window is destroyed when it closes, which frees those buffers.
- **Two API calls per refresh:** all of your open cards, plus your boards and their lists, so new boards appear on the next refresh.

Built with Rust and [Slint](https://slint.dev) using its software renderer, so there's no webview and no GPU context. The tray uses StatusNotifierItem over D-Bus on Linux (no GTK) and `NSStatusItem` on macOS.

## Configuration

Copy `config.example.toml` to `~/.config/trello-tray/config.toml` (on macOS too). `trello-tray --config-path` prints the exact location, and `--config <file>` or `TRELLO_TRAY_CONFIG` overrides it (for example `trello-tray --config test.toml --once`).

```toml
refresh_interval = 300          # seconds, 60–3600
# open_command = "webapp-trello" # URL is appended; default: webapp-trello > xdg-open/open

hidden_boards = ["Archive", "Personal"]

[board_lists]                   # optional default list per board
"Offerten" = "Potential"
```

Every open board you're a member of is shown, except the ones in `hidden_boards` (case-sensitive names). On each board, the app uses the first list called "In Arbeit", "In Umsetzung", "In Progress", "Doing", "Work in Progress" or "WIP". Case and leading emoji are ignored, so "⚙️ In Arbeit" counts. `[board_lists]` sets a different default list for a board. Boards with no list to use show a note in the popup. Boards whose list has none of your cards are left out.

### Choosing lists in the tray menu

**Board lists** in the tray menu shows every board that isn't hidden, with a ⚠ when no list is in use. Each board has a submenu with its lists. **Default (…)** uses the config value or the automatic match. Choosing an item refreshes right away. These choices are kept outside your config, in `~/.local/state/trello-tray/ui.toml` (`~/Library/Application Support/trello-tray/ui.toml` on macOS), and take precedence over `[board_lists]`. A list that no longer exists falls back to the default.

The config is re-read on every refresh, so you don't need to restart after editing it.

### Logging in

Click **Log in with Trello** in the popup, choose **Log in…** in the tray menu, or run `trello-tray --login`. Your browser opens Trello's OAuth 2.0 consent page. After you allow access, Trello redirects to `http://localhost:47821/callback`, where the app picks up the login. It only asks for read access to your boards and profile.

The app stores the login in the system keyring: Secret Service on Linux (GNOME Keyring, KWallet, KeePassXC) and the Keychain on macOS. It refreshes the access token on its own. If you don't use the app for 90 days, the login expires and you need to log in again. **Log out** in the tray menu or `trello-tray --logout` removes it.

To use a classic API key instead, set `api_key` and `token` under `[auth]` in the config, or set the `TRELLO_API_KEY` and `TRELLO_TOKEN` environment variables. They replace the browser login.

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
  auth.rs       OAuth 2.0 login and keyring storage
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
  settings = {
    refresh_interval = 300;
    open_command = "firefox --new-window";
    hidden_boards = [ "Archive" "Personal" ];
  };
};
```

`settings` maps one to one onto `config.toml`. `programs.trello-tray.autostart = false` skips the service, and `package` overrides the package. Log in once with the tray menu or `trello-tray --login`. To use an API key instead, point `environmentFile` at a file with `TRELLO_API_KEY=...` and `TRELLO_TOKEN=...` lines, which keeps them out of the Nix store. `settings.auth` works too, but puts them in the world-readable Nix store.

## License

MIT
