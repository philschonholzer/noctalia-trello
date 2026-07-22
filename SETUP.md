# Noctalia Trello Plugin - Setup Complete ✓

## Installation Status: Working!

The plugin is installed and running via symbolic link from your git repository.

### Directory Structure:
- **Git Repository:** `~/dev/private/noctalia-trello/`
- **Noctalia Link:** `~/.local/share/noctalia/plugins/noctalia-trello` → (symlink)
- **Config:** `~/.local/state/noctalia/settings.toml`

### Benefits of Symlink Setup:
✓ All changes are tracked by git
✓ Edit files in `~/dev/private/noctalia-trello/` directly
✓ Noctalia auto-reloads `.luau` files when you edit them
✓ No need to copy files after changes

### Current Status:
```
Plugin loaded: philip/trello (3 entries)
Service running: philip/trello:fetcher
Widget active: Bar widget with Trello icon
Panel available: philip/trello:panel
```

### Next Step: Configure List Name

The plugin is running but needs the correct list name. Check your log:
```
Trello: List 'In Arbeit' not found on board Offerten
```

**Fix:** Update `~/.local/state/noctalia/settings.toml`:
```toml
[plugin_settings."philip/trello"]
list_name = "Your Actual List Name"  # Use exact name from Trello
```

Then restart: `pkill noctalia && noctalia &`

### Development Workflow:

1. **Edit plugin files** in `~/dev/private/noctalia-trello/`
2. **Changes auto-reload** for `.luau` files
3. **Commit changes** with git as usual
4. For `plugin.toml` changes: restart Noctalia

### Git Commands:
```bash
cd ~/dev/private/noctalia-trello
git status
git add .
git commit -m "Update plugin"
git push
```

Enjoy your Trello integration! 🎉
