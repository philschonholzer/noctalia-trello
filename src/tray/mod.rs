#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::Tray;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Tray;

use crate::i18n::tr;
use crate::trello::BoardInfo;

/// Label of the radio item that goes back to the config or automatic list.
pub fn default_label(default: Option<&str>) -> String {
    match default {
        Some(list) => format!("{} ({list})", tr("Default", "Standard")),
        None => format!("{} ({})", tr("Default", "Standard"), tr("none", "keine")),
    }
}

/// Board name, with a warning sign if no list is in use.
pub fn board_label(board: &BoardInfo) -> String {
    match board.current() {
        Some(_) => board.name.clone(),
        None => format!("{} ⚠", board.name),
    }
}
