//! A small window for each phone that asks to pair, whether the main one is open or not.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    App, AppContext as _, AsyncApp, Bounds, Context, Entity, FontWeight, IntoElement, Render,
    TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, div, prelude::*, px, size,
};
use gpui_component::{Disableable as _, Root};

use crate::api::PairRequest;
use crate::model::Model;
use crate::ui::theme::palette;
use crate::ui::widgets::*;

/// How long an answered request stays up, to say what came of it.
const FAREWELL: Duration = Duration::from_millis(1500);

/// Asks the server for pairing requests every second, for as long as the app runs.
pub fn watch(model: Entity<Model>, cx: &mut App) {
    cx.spawn(async move |cx| {
        // The windows of the requests waiting. One the user closed isn't opened again: the
        // request is still in the main window.
        let mut shown: HashMap<String, Option<WindowHandle<Root>>> = HashMap::new();
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let Some(client) = cx.update(|cx| model.read(cx).client.clone()) else { continue };
            let Ok(pending) = cx.background_spawn(async move { client.pending_pairs() }).await else {
                continue;
            };
            for request in &pending {
                if !shown.contains_key(&request.id) {
                    let window = open(model.clone(), request.clone(), cx).await;
                    shown.insert(request.id.clone(), window);
                }
            }
            shown.retain(|id, window| {
                let waiting = pending.iter().any(|r| r.id == *id);
                if !waiting && let Some(window) = *window {
                    cx.spawn(async move |cx| {
                        cx.background_executor().timer(FAREWELL).await;
                        let _ = window.update(cx, |_, window, _| window.remove_window());
                    })
                    .detach();
                }
                waiting
            });
        }
    })
    .detach();
}

async fn open(model: Entity<Model>, request: PairRequest, cx: &mut AsyncApp) -> Option<WindowHandle<Root>> {
    let opened = cx.update(|cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(440.), px(210.)), cx))),
            titlebar: Some(TitlebarOptions { title: Some("Ender Backup".into()), ..Default::default() }),
            // Above the others; on Windows see keep_on_top.
            kind: if cfg!(windows) { gpui::WindowKind::Normal } else { gpui::WindowKind::Floating },
            is_resizable: false,
            is_minimizable: false,
            app_id: Some("ender".into()),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            #[cfg(windows)]
            keep_on_top(window);
            let view = cx.new(|_| PairView { model, request, outcome: Outcome::Waiting });
            cx.new(|cx| Root::new(view, window, cx))
        })
    });
    let window = opened.await.inspect_err(|e| eprintln!("ender: no window to pair a phone: {e:#}")).ok()?;
    let _ = window.update(cx, |_, window, cx| {
        cx.activate(true);
        window.activate_window();
    });
    Some(window)
}

#[cfg(windows)]
fn keep_on_top(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos};
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(handle) = handle.as_raw()
    {
        unsafe {
            SetWindowPos(handle.hwnd.get() as _, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Outcome {
    Waiting,
    Deciding,
    Paired,
    Denied,
    Expired,
}

struct PairView {
    model: Entity<Model>,
    request: PairRequest,
    outcome: Outcome,
}

impl PairView {
    fn decide(&mut self, approve: bool, cx: &mut Context<Self>) {
        let Some(client) = self.model.read(cx).client.clone() else { return };
        let id = self.request.id.clone();
        self.outcome = Outcome::Deciding;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { client.decide_pair(&id, approve) }).await;
            let _ = this.update(cx, |this, cx| {
                this.outcome = match result {
                    Ok(()) if approve => Outcome::Paired,
                    Ok(()) => Outcome::Denied,
                    Err(_) => Outcome::Expired,
                };
                this.model.update(cx, |m, cx| m.refresh(cx));
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for PairView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let l = self.model.read(cx).lang();
        let name = [("name", self.request.device_name.as_str())];
        let title = match self.outcome {
            Outcome::Waiting | Outcome::Deciding if self.request.device_name.is_empty() => {
                l.t("A phone wants to pair")
            }
            Outcome::Waiting | Outcome::Deciding => l.tv("“{name}” wants to pair with this computer", &name),
            Outcome::Paired => l.tv("Paired with {name}", &name),
            Outcome::Denied => l.t("Request denied"),
            Outcome::Expired => l.t("This request has expired."),
        };
        let answered = self.outcome != Outcome::Waiting;
        let note = matches!(self.outcome, Outcome::Waiting | Outcome::Deciding)
            .then(|| l.t("Only approve if you just tapped this computer in the Ender app."));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.ink)
            .text_size(px(14.))
            .line_height(px(20.))
            .px(px(24.))
            .pt(px(22.))
            .pb(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(icon_tile(Icon::Phone, 52., p.accent, p.tint).rounded(px(14.)))
                    .child(
                        div().flex_1().min_w_0().child(wordmark(55., &p)).child(
                            div()
                                .mt(px(4.))
                                .text_size(px(17.))
                                .line_height(px(22.))
                                .font_weight(FontWeight::BOLD)
                                .line_clamp(2)
                                .child(title),
                        ),
                    ),
            )
            .child(div().flex_1().mt(px(16.)).text_color(p.muted).children(note))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("deny", l.t("Deny"))
                            .disabled(answered)
                            .on_click(cx.listener(|this, _, _, cx| this.decide(false, cx))),
                    )
                    .child(
                        primary_button("approve", l.t("Approve"))
                            .disabled(answered)
                            .on_click(cx.listener(|this, _, _, cx| this.decide(true, cx))),
                    ),
            )
    }
}
