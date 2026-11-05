//! StatusNotifierItem tray over D-Bus (no GTK).

use crate::i18n::tr;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use ksni::{Category, Icon, MenuItem, ToolTip};

use crate::app::{Action, dispatch};
use crate::auth::Account;
use crate::icon::{self, TrayState};

struct Sni {
    state: TrayState,
    account: Account,
}

impl ksni::Tray for Sni {
    fn id(&self) -> String {
        "trello-tray".into()
    }

    fn title(&self) -> String {
        tr("Trello Tasks", "Trello-Aufgaben").into()
    }

    fn category(&self) -> Category {
        Category::ApplicationStatus
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        [32, 64]
            .into_iter()
            .map(|size| {
                let mut data = icon::render(&self.state, size);
                for px in data.as_chunks_mut::<4>().0 {
                    px.rotate_right(1); // RGBA -> ARGB
                }
                Icon {
                    width: size as i32,
                    height: size as i32,
                    data,
                }
            })
            .collect()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: tr("Trello Tasks", "Trello-Aufgaben").into(),
            description: self.state.tooltip(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        dispatch(Action::Toggle);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let account: Option<MenuItem<Self>> = match self.account {
            Account::LoggedOut => Some(
                StandardItem {
                    label: tr("Log in…", "Anmelden…").into(),
                    activate: Box::new(|_| dispatch(Action::Login)),
                    ..Default::default()
                }
                .into(),
            ),
            Account::LoggedIn => Some(
                StandardItem {
                    label: tr("Log out", "Abmelden").into(),
                    activate: Box::new(|_| dispatch(Action::Logout)),
                    ..Default::default()
                }
                .into(),
            ),
            Account::ApiKey | Account::Unknown => None,
        };
        let mut items = vec![
            StandardItem {
                label: tr("Show tasks", "Aufgaben anzeigen").into(),
                activate: Box::new(|_| dispatch(Action::Toggle)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: tr("Refresh", "Aktualisieren").into(),
                activate: Box::new(|_| dispatch(Action::Refresh)),
                ..Default::default()
            }
            .into(),
        ];
        items.extend(account);
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: tr("Quit", "Beenden").into(),
                activate: Box::new(|_| dispatch(Action::Quit)),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

pub struct Tray {
    handle: Handle<Sni>,
}

impl Tray {
    pub fn new(state: TrayState) -> Result<Self, String> {
        // Don't fail when no status bar is running yet; the icon appears once one starts.
        let handle = Sni {
            state,
            account: Account::Unknown,
        }
        .assume_sni_available(true)
        .spawn()
        .map_err(|e| {
            format!(
                "{} {e}",
                tr(
                    "cannot register tray icon:",
                    "Tray-Symbol kann nicht registriert werden:"
                )
            )
        })?;
        Ok(Self { handle })
    }

    pub fn set_state(&self, state: TrayState) {
        self.handle.update(|t| t.state = state);
    }

    /// Shows "Log in…" or "Log out" in the menu.
    pub fn set_account(&self, account: Account) {
        self.handle.update(|t| t.account = account);
    }

    /// Physical position (x, y, width, height) of the icon, if the platform reports it.
    pub fn anchor(&self) -> Option<(i32, i32, u32, u32)> {
        None
    }
}
