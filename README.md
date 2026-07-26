# Trello Tasks Plugin for Noctalia v5

A Noctalia v5 plugin that displays your in-progress Trello cards from the "In Arbeit" list. Shows a bar widget with task count and opens a panel with a scrollable list of tasks from configured boards.

## Features

- **Bar Widget**: Shows Trello icon with task count
- **Panel Popup**: Displays tasks grouped by board
- **Click to Open**: Click tasks to open in `webapp-trello`
- **Auto-refresh**: Configurable refresh interval
- **Multi-board Support**: Monitor multiple Trello boards simultaneously
- **Error Handling**: Graceful error messages and fallbacks

## Installation

### 1. Get Trello API Credentials

1. Go to <https://trello.com/app-key>
2. Copy your **API Key**
3. Click the "Token" link to generate a **Token**
4. Copy the token (it's a long string)

### 2. Install the Plugin

Place it under `$XDG_DATA_HOME/noctalia/plugins/` (defaults to `~/.local/share/noctalia/plugins/`). The directory name must match the plugin id (`philip/trello`):

```bash
# Symlink from your dev directory (recommended for development)
mkdir -p ~/.local/share/noctalia/plugins/philip
ln -s ~/dev/private/noctalia-trello ~/.local/share/noctalia/plugins/philip/trello

# Or copy directly
mkdir -p ~/.local/share/noctalia/plugins/philip
cp -r ~/dev/private/noctalia-trello ~/.local/share/noctalia/plugins/philip/trello
```

Then enable "Trello Tasks" in **Settings → Plugins**. The plugin is auto-discovered if `$XDG_DATA_HOME` is set; if not (it was empty for me), add a **plugin source** in **Settings → Plugins** pointing to `~/.local/share/noctalia/plugins/philip` instead.

### 3. Configure Noctalia

Add the widget to your bar (via **Settings → Plugins → Trello Tasks Config** and **Settings → Bar** in the GUI, or by editing `~/.config/noctalia/noctalia.toml`):

```toml
# Add the widget to your bar
[widget.trello]
type = "philip/trello:tasks"

# Configure plugin settings
[plugin_settings."philip/trello"]
api_key = "your-api-key-here"
api_token = "your-token-here"

# Per-board list names with preserved order (Recommended)
board_config = '[{"board": "Work Projects", "list": "In Progress"}, {"board": "Personal", "list": "In Arbeit"}]'

refresh_interval = 300
```

### 4. Restart Noctalia

```bash
noctalia restart
```

## Configuration Options

### Plugin Settings

Configure these in the `[plugin_settings."philip/trello"]` section:

| Setting | Type | Default | Description |
|---------|------|---------|-------------|
| `api_key` | string | "" | Your Trello API key |
| `api_token` | string | "" | Your Trello API token |
| `board_config` | string | `'[]'` | JSON string with per-board list names. Recommended: `'[{"board":"...","list":"..."}]'` (preserves order). Alternative: `'{"board":"list"}'` (sorted alphabetically) |
| `board_names` | list | [] | *(Legacy)* Names of boards to monitor (e.g., `["Work", "Personal"]`); requires `list_name` |
| `list_name` | string | "In Arbeit" | *(Legacy)* Name of the list to show tasks from; used with `board_names` |
| `refresh_interval` | int | 300 | Seconds between API refreshes (60-3600) |

### Finding Board Names

To find your exact board names:

1. Go to <https://trello.com>
2. Look at your board titles - use the exact names
3. Add them to your `board_config` in the config

Example board entries:

- `{"board": "Work Projects", "list": "In Progress"}`
- `{"board": "Personal Tasks", "list": "To Do"}`
- `{"board": "Team Planning", "list": "In Arbeit"}`

## Usage

### Bar Widget

The widget shows:

- Trello checklist icon
- Number of tasks (e.g., "3")
- Color: Primary (tasks exist), Muted (no tasks), Red (error)
- Tooltip with task count

**Click the widget** to open the task panel.

### Task Panel

The panel displays:

- Tasks grouped by board name
- Task name and board
- Click any task to open in `webapp-trello`
- Last update timestamp
- Refresh button

### Opening Tasks

Tasks open in `webapp-trello` (if installed). If not found, falls back to `xdg-open`.

Install webapp-trello:

```bash
# Check if you have it
which webapp-trello

# If not, it may be available in your package manager
# or you can use xdg-open (default browser) instead
```

## Troubleshooting

### No tasks showing

1. **Check credentials**: Make sure API key and token are correct
2. **Check board names**: Use exact board names from Trello
3. **Check list name**: The list "In Arbeit" must exist on your boards
4. **Check logs**: Run `noctalia` in a terminal to see error messages

### Authentication errors

- Verify your API key and token are correct
- Make sure the token has not expired
- Generate a new token if needed

### Board not found

- Board names are case-sensitive
- Use the exact name as shown in Trello
- Check for typos or extra spaces

### Tasks not updating

- Check the `refresh_interval` setting (default: 5 minutes)
- Click the refresh button in the panel
- Restart Noctalia to force a refresh

## Development

### Plugin Structure

```
philip/trello/              # symlink → ~/dev/private/noctalia-trello
├── plugin.toml          # Manifest with settings schema
├── service.luau         # Background service for API calls
├── widget.luau          # Bar widget entry
├── panel.luau           # Panel UI with task list
└── translations/
    └── en.json          # English translations
```

### Testing

1. Enable debug logging in Noctalia
2. Watch logs: `journalctl -f | grep noctalia`
3. Test with different board configurations
4. Test error cases (invalid credentials, missing boards)

### API Endpoints Used

- `GET /1/members/me/boards` - List user's boards
- `GET /1/boards/{id}/lists` - Get lists on a board
- `GET /1/lists/{id}/cards` - Get cards in a list

## License

MIT License - see LICENSE file for details

## Credits

Created for Noctalia v5 by philip

Based on the [Noctalia Plugin Development Guide](https://docs.noctalia.dev/v5/plugins/development/)
