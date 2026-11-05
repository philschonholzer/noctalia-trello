//! StatusNotifierItem tray over D-Bus (no GTK).

use crate::i18n::tr;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{RadioGroup, RadioItem, StandardItem, SubMenu};
use ksni::{Category, Icon, MenuItem, ToolTip};

use crate::app::{Action, dispatch};
use crate::auth::Account;
use crate::icon::{self, TrayState};
use crate::tray::{board_label, default_label};
use crate::trello::BoardInfo;

struct Sni {
    state: TrayState,
    account: Account,
    boards: Vec<BoardInfo>,
}

/// Menu labels treat `_` as an access key marker.
fn label(text: &str) -> String {
    text.replace('_', "__")
}

fn board_menu(board: &BoardInfo) -> MenuItem<Sni> {
    let selected = board
        .chosen
        .as_ref()
        .and_then(|c| board.lists.iter().position(|l| l == c))
        .map_or(0, |i| i + 1);
    let options = std::iter::once(default_label(board.default.as_deref()))
        .chain(board.lists.iter().cloned())
        .map(|l| RadioItem {
            label: label(&l),
            ..Default::default()
        })
        .collect();
    let name = board.name.clone();
    let lists = board.lists.clone();
    SubMenu {
        label: label(&board_label(board)),
        submenu: vec![
            RadioGroup {
                selected,
                select: Box::new(move |_, index| {
                    dispatch(Action::SetBoardList {
                        board: name.clone(),
                        list: index.checked_sub(1).map(|i| lists[i].clone()),
                    })
                }),
                options,
            }
            .into(),
        ],
        ..Default::default()
    }
    .into()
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
        if !self.boards.is_empty() {
            items.push(
                SubMenu {
                    label: tr("Board lists", "Board-Listen").into(),
                    submenu: self.boards.iter().map(board_menu).collect(),
                    ..Default::default()
                }
                .into(),
            );
        }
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
            boards: Vec::new(),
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

    /// Fills the "Board lists" submenu.
    pub fn set_boards(&self, boards: &[BoardInfo]) {
        let boards = boards.to_vec();
        self.handle.update(|t| t.boards = boards);
    }

    /// Physical position (x, y, width, height) of the icon, if the platform reports it.
    pub fn anchor(&self) -> Option<(i32, i32, u32, u32)> {
        None
    }
}
