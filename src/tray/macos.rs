//! NSStatusItem tray via the `tray-icon` crate.

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::app::{Action, dispatch};
use crate::icon::{self, TrayState};

const ICON_SIZE: u32 = 44;

fn make_icon(state: &TrayState) -> Option<Icon> {
    Icon::from_rgba(icon::render(state, ICON_SIZE), ICON_SIZE, ICON_SIZE).ok()
}

pub struct Tray {
    icon: TrayIcon,
    _menu: Menu,
}

impl Tray {
    /// Must be called on the main thread after the event loop has started.
    pub fn new(state: TrayState) -> Result<Self, String> {
        let menu = Menu::new();
        let show = MenuItem::with_id("show", "Show tasks", true, None);
        let refresh = MenuItem::with_id("refresh", "Refresh", true, None);
        let quit = MenuItem::with_id("quit", "Quit", true, None);
        menu.append_items(&[&show, &refresh, &PredefinedMenuItem::separator(), &quit])
            .map_err(|e| e.to_string())?;

        MenuEvent::set_event_handler(Some(|event: MenuEvent| match event.id().0.as_str() {
            "show" => dispatch(Action::Toggle),
            "refresh" => dispatch(Action::Refresh),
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
        Ok(Self { icon, _menu: menu })
    }

    pub fn set_state(&self, state: TrayState) {
        let _ = self.icon.set_icon(make_icon(&state));
        let _ = self.icon.set_tooltip(Some(state.tooltip()));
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
