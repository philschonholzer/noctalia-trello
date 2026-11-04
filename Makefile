VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BIN := target/release/trello-tray
APP := target/Trello Tray.app
PREFIX ?= $(HOME)/.local

.PHONY: build run install install-service app install-app

build:
	cargo build --release

run:
	cargo run

# Linux: binary into ~/.local/bin, autostart via systemd user unit
install: build
	install -Dm755 $(BIN) $(PREFIX)/bin/trello-tray

install-service: install
	install -Dm644 packaging/linux/trello-tray.service $(HOME)/.config/systemd/user/trello-tray.service
	systemctl --user daemon-reload
	systemctl --user enable --now trello-tray.service

# macOS: menu-bar-only .app bundle, autostart via LaunchAgent
app: build
	rm -rf "$(APP)"
	mkdir -p "$(APP)/Contents/MacOS"
	cp $(BIN) "$(APP)/Contents/MacOS/trello-tray"
	sed 's/@VERSION@/$(VERSION)/g' packaging/macos/Info.plist > "$(APP)/Contents/Info.plist"
	codesign --force --sign - "$(APP)"

install-app: app
	rm -rf "/Applications/Trello Tray.app"
	cp -R "$(APP)" /Applications/
	cp packaging/macos/dev.philip.trello-tray.plist $(HOME)/Library/LaunchAgents/
	launchctl bootstrap gui/$$(id -u) $(HOME)/Library/LaunchAgents/dev.philip.trello-tray.plist
