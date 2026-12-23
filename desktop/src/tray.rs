//! The tray (menu-bar) icon: open the window, start at login, quit.

use std::sync::Arc;

use anyhow::{Context as _, Result};
use async_channel::Sender;
use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayAction {
    Open,
    ToggleLogin,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    open: MenuItem,
    login: CheckMenuItem,
    quit: MenuItem,
    autostart: Option<AutoLaunch>,
}

impl Tray {
    pub fn new(lang: Lang, actions: Sender<TrayAction>) -> Result<Self> {
        let autostart = autostart().ok();
        let enabled = autostart.as_ref().is_some_and(|a| a.is_enabled().unwrap_or(false));
        let open = MenuItem::with_id("open", lang.t("Open Ender"), true, None);
        let login =
            CheckMenuItem::with_id("login", lang.t("Start at login"), autostart.is_some(), enabled, None);
        let quit = MenuItem::with_id("quit", lang.t("Quit Ender"), true, None);
        let menu = Menu::with_items(&[&open, &login, &PredefinedMenuItem::separator(), &quit])?;

        let clicks = actions.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = match event.id.as_ref() {
                "open" => TrayAction::Open,
                "login" => TrayAction::ToggleLogin,
                "quit" => TrayAction::Quit,
                _ => return,
            };
            let _ = clicks.try_send(action);
        })));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = actions.try_send(TrayAction::Open);
            }
        }));

        let icon = TrayIconBuilder::new()
            .with_id("ender")
            .with_icon(icon()?)
            .with_tooltip("Ender Backup")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        Ok(Tray { _icon: icon, open, login, quit, autostart })
    }

    pub fn set_language(&self, lang: Lang) {
        self.open.set_text(lang.t("Open Ender"));
        self.login.set_text(lang.t("Start at login"));
        self.quit.set_text(lang.t("Quit Ender"));
    }

    pub fn toggle_login(&self) {
        let Some(autostart) = &self.autostart else { return };
        let _ =
            if autostart.is_enabled().unwrap_or(false) { autostart.disable() } else { autostart.enable() };
        self.login.set_checked(autostart.is_enabled().unwrap_or(false));
    }
}

fn icon() -> Result<Icon> {
    let image = image::load_from_memory(include_bytes!("../icons/32x32.png"))?.into_rgba8();
    let (width, height) = image.dimensions();
    Ok(Icon::from_rgba(image.into_raw(), width, height)?)
}

/// Starting at login: in the tray, without the window. The name is the one earlier
/// versions used, so their setting still counts.
fn autostart() -> Result<AutoLaunch> {
    let exe = std::env::current_exe()?;
    // An AppImage runs from a temporary mount; what has to start is the file itself.
    let path = std::env::var_os("APPIMAGE").map(Into::into).unwrap_or(exe);
    let mut builder = AutoLaunchBuilder::new();
    builder
        .set_app_name("Ender Backup")
        .set_app_path(path.to_str().context("path isn't UTF-8")?)
        .set_args(&["--hidden"]);
    #[cfg(target_os = "macos")]
    builder.set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);
    Ok(builder.build()?)
}
