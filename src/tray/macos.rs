//! NSStatusItem tray via the `tray-icon` crate.

use crate::i18n::tr;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::app::{Action, dispatch};
use crate::auth::Account;
use crate::icon::{self, TrayState};

const ICON_SIZE: u32 = 44;

fn make_icon(state: &TrayState) -> Option<Icon> {
    Icon::from_rgba(icon::render(state, ICON_SIZE), ICON_SIZE, ICON_SIZE).ok()
}

/// Position of the login/logout item, after "Show tasks" and "Refresh".
const ACCOUNT_ITEM_POS: usize = 2;

pub struct Tray {
    icon: TrayIcon,
    menu: Menu,
    login: MenuItem,
    logout: MenuItem,
}

impl Tray {
    /// Must be called on the main thread after the event loop has started.
    pub fn new(state: TrayState) -> Result<Self, String> {
        let menu = Menu::new();
        let show = MenuItem::with_id("show", tr("Show tasks", "Aufgaben anzeigen"), true, None);
        let refresh = MenuItem::with_id("refresh", tr("Refresh", "Aktualisieren"), true, None);
        let login = MenuItem::with_id("login", tr("Log in…", "Anmelden…"), true, None);
        let logout = MenuItem::with_id("logout", tr("Log out", "Abmelden"), true, None);
        let quit = MenuItem::with_id("quit", tr("Quit", "Beenden"), true, None);
        menu.append_items(&[&show, &refresh, &PredefinedMenuItem::separator(), &quit])
            .map_err(|e| e.to_string())?;

        MenuEvent::set_event_handler(Some(|event: MenuEvent| match event.id().0.as_str() {
            "show" => dispatch(Action::Toggle),
            "refresh" => dispatch(Action::Refresh),
            "login" => dispatch(Action::Login),
            "logout" => dispatch(Action::Logout),
            "quit" => dispatch(Action::Quit),
            _ => {}
        }));
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                dispatch(Action::Toggle);
            }
        }));

        let mut builder = TrayIconBuilder::new()
            .with_id("trello-tray")
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .with_tooltip(state.tooltip());
        if let Some(icon) = make_icon(&state) {
            builder = builder.with_icon(icon);
        }
        let icon = builder.build().map_err(|e| e.to_string())?;
        Ok(Self {
            icon,
            menu,
            login,
            logout,
        })
    }

    pub fn set_state(&self, state: TrayState) {
        let _ = self.icon.set_icon(make_icon(&state));
        let _ = self.icon.set_tooltip(Some(state.tooltip()));
    }

    /// Shows "Log in…" or "Log out" in the menu.
    pub fn set_account(&self, account: Account) {
        // Removing an item that isn't in the menu fails harmlessly.
        let _ = self.menu.remove(&self.login);
        let _ = self.menu.remove(&self.logout);
        let item = match account {
            Account::LoggedOut => &self.login,
            Account::LoggedIn => &self.logout,
            Account::ApiKey | Account::Unknown => return,
        };
        let _ = self.menu.insert(item, ACCOUNT_ITEM_POS);
    }

    /// Physical position (x, y, width, height) of the icon in the menu bar.
    pub fn anchor(&self) -> Option<(i32, i32, u32, u32)> {
        let rect = self.icon.rect()?;
        Some((
            rect.position.x as i32,
            rect.position.y as i32,
            rect.size.width,
            rect.size.height,
        ))
    }
}
