//! Ender Backup for the desktop: runs the ender-backup server and shows its status and
//! settings in a window, with a tray icon. Closing the window keeps Ender running in the
//! tray so phones can keep backing up; "Quit Ender" stops the server too. If a server is
//! already running (started some other way), the window just shows that one.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod format;
mod i18n;
mod instance;
mod model;
mod pairing;
mod paths;
mod prefs;
mod server;
mod tray;
mod ui;

use std::sync::Arc;

use async_channel::{Receiver, Sender, unbounded};
use gpui::{
    App, AppContext as _, Bounds, Entity, Global, KeyBinding, Menu, MenuItem, OsAction, QuitMode,
    TitlebarOptions, WindowBounds, WindowHandle, WindowOptions, actions, point, px, size,
};
use gpui_component::Root;
use gpui_component::input::{Copy, Cut, Paste, SelectAll};

use i18n::Lang;
use model::Model;
use prefs::Prefs;
use server::{Server, ServerEvent};
use tray::{Tray, TrayAction};

actions!(ender, [Quit, CloseWindow]);

struct Ender {
    model: Entity<Model>,
    window: Option<WindowHandle<Root>>,
    /// The window is on its way (it opens a moment after asking for it).
    opening: bool,
    /// The server this app started (None if one was already running).
    server: Option<Server>,
    tray: Option<Tray>,
    /// The language the tray and menus are in.
    lang: Lang,
}

impl Global for Ender {}

fn main() {
    let hidden = std::env::args().any(|a| a == "--hidden");
    if instance::already_running(!hidden) {
        return;
    }
    let (tray_actions, actions) = unbounded();
    let show = tray_actions.clone();
    if let Err(e) = instance::listen(move || {
        let _ = show.try_send(TrayAction::Open);
    }) {
        eprintln!("ender: a second launch won't find this one: {e}");
    }

    let app = gpui_platform::application()
        .with_assets(gpui_component_assets::Assets)
        .with_quit_mode(QuitMode::Explicit);
    app.on_reopen(show_window); // macOS: its Dock icon
    app.run(move |cx| start(hidden, tray_actions, actions, cx));
}

fn start(hidden: bool, tray_actions: Sender<TrayAction>, actions: Receiver<TrayAction>, cx: &mut App) {
    gpui_component::init(cx);
    let prefs = Prefs::load();
    ui::theme::apply(prefs.dark, cx);

    let model = cx.new(|_| Model::new(prefs));
    let lang = model.read(cx).lang();
    let tray = Tray::new(lang, tray_actions).inspect_err(|e| eprintln!("ender: no tray icon: {e:#}")).ok();
    let no_tray = tray.is_none();
    cx.set_global(Ender { model: model.clone(), window: None, opening: false, server: None, tray, lang });

    cx.on_action(|_: &Quit, cx| quit(cx));
    cx.on_action(|_: &CloseWindow, cx| {
        if let Some(window) = cx.global::<Ender>().window {
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| close(window, cx));
            });
        }
    });
    let (quit_key, close_key) =
        if cfg!(target_os = "macos") { ("cmd-q", "cmd-w") } else { ("ctrl-q", "ctrl-w") };
    cx.bind_keys([KeyBinding::new(quit_key, Quit, None), KeyBinding::new(close_key, CloseWindow, None)]);
    set_menus(lang, cx);
    cx.observe(&model, |model, cx| {
        let lang = model.read(cx).lang();
        if cx.global::<Ender>().lang != lang {
            let ender = cx.global_mut::<Ender>();
            ender.lang = lang;
            if let Some(tray) = &ender.tray {
                tray.set_language(lang);
            }
            set_menus(lang, cx);
        }
    })
    .detach();
    // Also when the computer shuts down or the app is quit from outside.
    cx.on_app_quit(|cx| {
        cx.global_mut::<Ender>().server = None;
        async {}
    })
    .detach();

    cx.spawn(async move |cx| {
        while let Ok(action) = actions.recv().await {
            cx.update(|cx| match action {
                TrayAction::Open => show_window(cx),
                TrayAction::ToggleLogin => {
                    if let Some(tray) = &cx.global::<Ender>().tray {
                        tray.toggle_login();
                    }
                }
                TrayAction::Quit => quit(cx),
            });
        }
    })
    .detach();

    start_server(cx);
    pairing::watch(model, cx);
    // Without a tray icon there would be no way to reach a hidden Ender.
    if !hidden || no_tray {
        show_window(cx);
    }
}

fn quit(cx: &mut App) {
    if let Some(window) = cx.global::<Ender>().window {
        let _ = window.update(cx, |_, window, cx| remember_place(window, cx));
    }
    cx.quit();
}

fn start_server(cx: &mut App) {
    let model = cx.global::<Ender>().model.clone();
    model.update(cx, |m, cx| m.starting(cx));
    let (events, received) = unbounded();
    match Server::start(events) {
        Ok(server) => cx.global_mut::<Ender>().server = Some(server),
        Err(e) => {
            stopped(e.to_string(), cx);
            return;
        }
    }
    cx.spawn(async move |cx| {
        while let Ok(event) = received.recv().await {
            cx.update(|cx| match event {
                ServerEvent::Ready(url) => model.update(cx, |m, cx| m.ready(&url, cx)),
                ServerEvent::Stopped(why) => stopped(why, cx),
            });
        }
    })
    .detach();
}

/// The server isn't running: say why, with the window in sight.
fn stopped(why: String, cx: &mut App) {
    let ender = cx.global_mut::<Ender>();
    ender.server = None;
    let model = ender.model.clone();
    model.update(cx, |m, cx| m.stopped(why, cx));
    show_window(cx);
}

/// Opens the window, or brings it to the front.
fn show_window(cx: &mut App) {
    if let Some(window) = cx.global::<Ender>().window
        && window.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        cx.activate(true);
        return;
    }
    if std::mem::replace(&mut cx.global_mut::<Ender>().opening, true) {
        return;
    }
    let model = cx.global::<Ender>().model.clone();
    let prefs = model.read(cx).prefs.clone();
    let bounds = prefs
        .window
        .map(|[x, y, w, h]| Bounds::new(point(px(x), px(y)), size(px(w), px(h))))
        // Its display may be gone.
        .filter(|b| cx.displays().iter().any(|d| d.bounds().contains(&b.center())))
        .unwrap_or_else(|| Bounds::centered(None, size(px(1180.), px(880.)), cx));
    let options = WindowOptions {
        window_bounds: Some(if prefs.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }),
        window_min_size: Some(size(px(420.), px(560.))),
        titlebar: Some(TitlebarOptions { title: Some("Ender Backup".into()), ..Default::default() }),
        app_id: Some("ender".into()),
        icon: image::load_from_memory(include_bytes!("../icons/128x128.png"))
            .ok()
            .map(|i| Arc::new(i.into_rgba8())),
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        window.on_window_should_close(cx, |window, cx| {
            close(window, cx);
            false
        });
        let view = cx.new(|cx| ui::MainView::new(model, start_server, window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    });
    cx.spawn(async move |cx| {
        let opened = opened.await;
        cx.update(|cx| {
            let ender = cx.global_mut::<Ender>();
            ender.opening = false;
            match opened {
                Ok(window) => {
                    ender.window = Some(window);
                    cx.activate(true);
                }
                Err(e) => eprintln!("ender: couldn't open the window: {e:#}"),
            }
        });
    })
    .detach();
}

/// Closes the window; Ender (and backups) go on in the tray.
fn close(window: &mut gpui::Window, cx: &mut App) {
    remember_place(window, cx);
    window.remove_window();
    let ender = cx.global_mut::<Ender>();
    ender.window = None;
    if ender.tray.is_none() {
        cx.quit(); // nothing left to bring it back with
    }
}

fn remember_place(window: &mut gpui::Window, cx: &mut App) {
    let bounds = window.window_bounds();
    let b = bounds.get_bounds();
    let model = cx.global::<Ender>().model.clone();
    model.update(cx, |m, _| {
        m.prefs.window = Some([b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from));
        m.prefs.maximized = matches!(bounds, WindowBounds::Maximized(_));
        m.prefs.save();
    });
}

/// The macOS menu bar.
fn set_menus(l: Lang, cx: &mut App) {
    cx.set_menus([
        Menu::new("Ender Backup").items([MenuItem::action(l.t("Quit Ender"), Quit)]),
        Menu::new(l.t("Edit")).items([
            MenuItem::os_action(l.t("Cut"), Cut, OsAction::Cut),
            MenuItem::os_action(l.t("Copy"), Copy, OsAction::Copy),
            MenuItem::os_action(l.t("Paste"), Paste, OsAction::Paste),
            MenuItem::os_action(l.t("Select All"), SelectAll, OsAction::SelectAll),
        ]),
        Menu::new(l.t("Window")).items([MenuItem::action(l.t("Close Window"), CloseWindow)]),
    ]);
}
