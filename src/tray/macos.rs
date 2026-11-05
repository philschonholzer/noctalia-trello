//! NSStatusItem tray via the `tray-icon` crate.

use crate::i18n::tr;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::app::{Action, dispatch};
use crate::auth::Account;
use crate::icon::{self, TrayState};
use crate::tray::{board_label, default_label};
use crate::trello::BoardInfo;

const ICON_SIZE: u32 = 44;

fn make_icon(state: &TrayState) -> Option<Icon> {
    Icon::from_rgba(icon::render(state, ICON_SIZE), ICON_SIZE, ICON_SIZE).ok()
}

/// Position of the login/logout item, after "Show tasks" and "Refresh".
const ACCOUNT_ITEM_POS: usize = 2;

/// Menu ids of list choices: `list<SEP>board<SEP>list`, with an empty list for the default.
const LIST_ID: &str = "list";
const SEP: char = '\u{1f}';

pub struct Tray {
    icon: TrayIcon,
    menu: Menu,
    login: MenuItem,
    logout: MenuItem,
    boards: Option<Submenu>,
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
            id => {
                let mut parts = id.split(SEP);
                if let (Some(LIST_ID), Some(board), Some(list)) =
                    (parts.next(), parts.next(), parts.next())
                {
                    dispatch(Action::SetBoardList {
                        board: board.to_owned(),
                        list: (!list.is_empty()).then(|| list.to_owned()),
                    });
                }
            }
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
            boards: None,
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

    /// Rebuilds the "Board lists" submenu, placed right before the separator above "Quit".
    pub fn set_boards(&mut self, boards: &[BoardInfo]) {
        if let Some(old) = self.boards.take() {
            let _ = self.menu.remove(&old);
        }
        if boards.is_empty() {
            return;
        }
        let submenu = Submenu::new(tr("Board lists", "Board-Listen"), true);
        for board in boards {
            let item = Submenu::new(board_label(board), true);
            let id = |list: &str| format!("{LIST_ID}{SEP}{}{SEP}{list}", board.name);
            let _ = item.append(&CheckMenuItem::with_id(
                id(""),
                default_label(board.default.as_deref()),
                true,
                board.chosen.is_none(),
                None,
            ));
            let _ = item.append(&PredefinedMenuItem::separator());
            for list in &board.lists {
                let _ = item.append(&CheckMenuItem::with_id(
                    id(list),
                    list,
                    true,
                    board.chosen.as_deref() == Some(list.as_str()),
                    None,
                ));
            }
            let _ = submenu.append(&item);
        }
        let pos = self.menu.items().len().saturating_sub(2);
        let _ = self.menu.insert(&submenu, pos);
        self.boards = Some(submenu);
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
