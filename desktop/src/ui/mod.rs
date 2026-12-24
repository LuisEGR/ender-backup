//! The window: a sidebar and one view at a time.

mod logs;
mod overview;
mod settings;
pub mod theme;
pub mod widgets;

use std::time::Duration;

use gpui::{
    AnyElement, Context, Entity, FocusHandle, FontWeight, IntoElement, KeyDownEvent, Render, SharedString,
    Subscription, Task, Window, div, prelude::*, px,
};
use gpui_component::Sizable as _;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::switch::Switch;

use crate::api::PairRequest;
use crate::i18n::Lang;
use crate::model::{Model, Phase};
use settings::Controls;
use theme::{Palette, palette};
use widgets::*;

const TITLE: &str = "Ender Backup";
const REFRESH: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Overview,
    Settings,
    Logs,
}

impl View {
    const ALL: [(View, Icon); 3] =
        [(View::Overview, Icon::Home), (View::Settings, Icon::Gear), (View::Logs, Icon::List)];

    fn title(self, l: Lang) -> String {
        match self {
            View::Overview => l.t("Overview"),
            View::Settings => l.t("Settings"),
            View::Logs => l.t("Logs"),
        }
    }
}

type Action = Box<dyn FnOnce(&mut Model, &mut Context<Model>)>;

/// Something to confirm before doing it.
struct Question {
    question: String,
    yes: String,
    then: Action,
}

pub struct MainView {
    model: Entity<Model>,
    controls: Controls,
    view: View,
    focus: FocusHandle,
    all_phones: bool,
    big_qr: bool,
    copied: bool,
    asking: Option<Question>,
    title: String,
    retry: Box<dyn Fn(&mut gpui::App)>,
    _refresh: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl MainView {
    /// `retry` starts the server again after it stopped.
    pub fn new(
        model: Entity<Model>,
        retry: impl Fn(&mut gpui::App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        let controls = Controls::new(&model, &mut subscriptions, window, cx);
        subscriptions.push(cx.observe_in(&model, window, |this, _, window, cx| {
            this.model_changed(window, cx);
            cx.notify();
        }));
        // Only while there's a window: nobody is looking otherwise.
        let refresh = cx.spawn({
            let model = model.clone();
            async move |_, cx| {
                loop {
                    model.update(cx, |m, cx| m.refresh(cx));
                    cx.background_executor().timer(REFRESH).await;
                }
            }
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = MainView {
            model,
            controls,
            view: View::Overview,
            focus,
            all_phones: false,
            big_qr: false,
            copied: false,
            asking: None,
            title: String::new(),
            retry: Box::new(retry),
            _refresh: refresh,
            _subscriptions: subscriptions,
        };
        this.model_changed(window, cx);
        this
    }

    fn model_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.controls.follow(&self.model, window, cx);
        let model = self.model.read(cx);
        let waiting = model.state.as_ref().map_or(0, |s| s.pair_requests.len());
        let title = if waiting > 0 {
            format!("({waiting}) {TITLE} — {}", model.lang().t("pairing request"))
        } else {
            TITLE.to_string()
        };
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    fn show(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    /// Asks before something that can't be undone; `then` runs if the answer is yes.
    fn confirm(
        &mut self,
        question: &str,
        yes: String,
        then: impl FnOnce(&mut Model, &mut Context<Model>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let question = self.model.read(cx).lang().t(question);
        self.asking = Some(Question { question, yes, then: Box::new(then) });
        self.focus.focus(window, cx); // for Escape
        cx.notify();
    }

    fn answer(&mut self, yes: bool, cx: &mut Context<Self>) {
        let Some(asked) = self.asking.take() else { return };
        if yes {
            self.model.update(cx, asked.then);
        }
        cx.notify();
    }

    fn question(&self, asked: &Question, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let (message, detail) = asked.question.split_once("\n\n").unwrap_or((&asked.question, ""));
        let cancel = self.model.read(cx).lang().t("Cancel");
        div()
            .id("question")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(0.4))
            .child(
                panel(p)
                    .w(px(380.))
                    .mx(px(20.))
                    .p(px(18.))
                    .gap(px(8.))
                    .shadow_lg()
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(message.to_string()),
                    )
                    .when(!detail.is_empty(), |el| {
                        el.child(div().text_color(p.muted).child(detail.to_string()))
                    })
                    .child(
                        div()
                            .mt(px(8.))
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                button("question-no", cancel)
                                    .on_click(cx.listener(|this, _, _, cx| this.answer(false, cx))),
                            )
                            .child(
                                primary_button("question-yes", asked.yes.clone())
                                    .on_click(cx.listener(|this, _, _, cx| this.answer(true, cx))),
                            ),
                    ),
            )
    }

    fn sidebar(&self, narrow: bool, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let l = model.lang();
        let state = model.state.clone().unwrap_or_default();
        let waiting = state.pair_requests.len();
        let nav = View::ALL.map(|(view, which)| {
            let on = view == self.view;
            div()
                .id(SharedString::from(format!("nav-{view:?}")))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(10.))
                .py(px(7.))
                .when(narrow, |el| el.justify_center().px(px(9.)).py(px(9.)))
                .rounded(px(7.))
                .border_1()
                .border_color(gpui::transparent_black())
                .cursor_pointer()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .map(|el| {
                    if on {
                        el.bg(p.panel).border_color(p.line).text_color(p.ink)
                    } else {
                        el.hover(|s| s.bg(p.fill).text_color(p.ink))
                    }
                })
                .child(icon(which, 16., if on { p.accent } else { p.muted }))
                .when(narrow, |el| el.tooltip(tooltip(view.title(l))))
                .when(!narrow, |el| {
                    el.child(view.title(l)).when(view == View::Overview && waiting > 0, |el| {
                        el.child(
                            div()
                                .ml_auto()
                                .px(px(6.))
                                .rounded(px(9.))
                                .bg(p.accent)
                                .text_color(p.button_ink)
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(waiting.to_string()),
                        )
                    })
                })
                .on_click(cx.listener(move |this, _, _, cx| this.show(view, cx)))
        });

        let status = if model.online {
            l.tv("Running · port {port}", &[("port", &state.port.to_string())])
        } else {
            l.t("Server not running")
        };
        let side = div().flex().flex_col().flex_none().h_full().bg(p.side).border_r_1().border_color(p.line);
        if narrow {
            return side.w(px(52.)).px(px(6.)).py(px(14.)).gap(px(2.)).children(nav);
        }
        side.w(px(210.))
            .px(px(10.))
            .pt(px(18.))
            .pb(px(12.))
            .child(div().px(px(10.)).pb(px(18.)).child(wordmark(104., p)).child(
                div().mt(px(8.)).text_size(px(11.5)).text_color(p.muted).child(l.t("Photo & video backup")),
            ))
            .child(div().flex().flex_col().gap(px(2.)).children(nav))
            .child(
                div()
                    .mt_auto()
                    .mx(px(14.))
                    .h(px(60.))
                    .flex()
                    .items_end()
                    .child(sprig(36., p))
                    .child(mushroom(27., p).ml(px(-8.))),
            )
            .child(
                div()
                    .mt(px(8.))
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .text_size(px(11.5))
                    .text_color(p.muted)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(dot(if model.online { p.ok } else { p.danger }))
                            .child(status),
                    )
                    .when(!state.version.is_empty(), |el| el.child(format!("{TITLE} {}", state.version)))
                    .child(
                        div()
                            .mt(px(8.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(l.t("Dark mode"))
                            .child(self.dark_switch(model.prefs.dark, p, cx)),
                    ),
            )
    }

    fn dark_switch(&self, dark: bool, p: &Palette, cx: &Context<Self>) -> Switch {
        let label = self.model.read(cx).lang().t("Dark mode");
        Switch::new("dark").checked(dark).color(p.toggle).accessibility_label(label).small().on_change(
            cx.listener(|this, dark: &bool, _, cx| {
                theme::apply(*dark, cx);
                this.model.update(cx, |m, cx| m.set_dark(*dark, cx));
            }),
        )
    }

    fn header(&self, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let l = model.lang();
        let state = model.state.clone().unwrap_or_default();
        let phones = model.locale.num(state.devices.len() as i64);
        let vars = [("name", state.name.as_str()), ("n", phones.as_str())];
        let subtitle = match self.view {
            View::Overview if state.devices.len() == 1 => l.tv("“{name}” · {n} phone", &vars),
            View::Overview => l.tv("“{name}” · {n} phones", &vars),
            View::Settings => String::new(),
            View::Logs => l.t("Recent activity on this computer"),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .px(px(22.))
            .pt(px(16.))
            .pb(px(12.))
            .child(
                div().flex_none().text_size(px(18.)).font_weight(FontWeight::BOLD).child(self.view.title(l)),
            )
            .child(div().min_w_0().truncate().text_color(p.muted).child(subtitle))
    }

    /// Shown on every view: a phone that wants to pair, a folder that can't be used.
    fn banners(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let model = self.model.read(cx);
        let l = model.lang();
        let Some(state) = model.state.clone() else { return Vec::new() };
        let banner = || {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(9.))
                .bg(p.panel)
                .border_1()
                .border_color(p.line)
        };
        let mut all: Vec<AnyElement> =
            state.pair_requests.iter().map(|r| self.pair_request(banner(), r, l, p, cx)).collect();
        if !state.warning.is_empty() {
            let text = div().flex_1().min_w_0().child(l.t(&state.warning));
            all.push(banner().text_color(p.warn).child(text).into_any_element());
        }
        all
    }

    fn pair_request(
        &self,
        banner: gpui::Div,
        request: &PairRequest,
        l: Lang,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let decide = |approve: bool| {
            let id = request.id.clone();
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                this.model.update(cx, |m, cx| m.decide_pair(id.clone(), approve, cx))
            })
        };
        let id = |action: &str| SharedString::from(format!("{action}-{}", request.id));
        banner
            .bg(p.tint)
            .border_color(p.accent)
            .child(icon(Icon::Phone, 16., p.accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(l.tv("{name} wants to pair.", &[("name", &request.device_name)])),
                    )
                    .child(l.t("Only approve if you just picked this computer in the Ender app.")),
            )
            .child(button(id("deny"), l.t("Deny")).on_click(decide(false)))
            .child(primary_button(id("approve"), l.t("Approve")).on_click(decide(true)))
            .into_any_element()
    }

    /// Until the server answers, and if it stops.
    fn starting(&self, phase: &Phase, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let l = self.model.read(cx).lang();
        let page = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .text_size(px(14.))
            .text_color(p.muted)
            .child(wordmark(200., p))
            .child(div().mt(px(8.)).child(l.t("Photo & video backup")));
        match phase {
            Phase::Stopped(why) => page
                .child(
                    div()
                        .mt(px(34.))
                        .max_w(px(420.))
                        .text_center()
                        .text_color(p.danger)
                        .child(format!("{} {why}", l.t("The backup server stopped:"))),
                )
                .child(
                    div().mt(px(16.)).child(
                        button("retry", l.t("Try again"))
                            .on_click(cx.listener(|this, _, _, cx| (this.retry)(cx))),
                    ),
                ),
            _ => page.child(
                div()
                    .mt(px(34.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(pulsing("starting", 0.35, dot(p.accent)))
                    .child(l.t("Starting…")),
            ),
        }
        .into_any_element()
    }
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let width = f32::from(window.viewport_size().width);
        let phase = self.model.read(cx).phase.clone();
        let page = div()
            .size_full()
            .track_focus(&self.focus)
            .bg(p.bg)
            .text_color(p.ink)
            .text_size(px(13.))
            .line_height(px(19.));
        let content = if phase == Phase::Running {
            let banners = self.banners(&p, cx);
            let view = match self.view {
                View::Overview => self.overview(width, &p, cx),
                View::Settings => self.settings(width, &p, cx),
                View::Logs => self.logs(&p, cx),
            };
            div()
                .size_full()
                .flex()
                .child(self.sidebar(width <= 720., &p, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(self.header(&p, cx))
                        .when(!banners.is_empty(), |el| {
                            el.child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .flex_col()
                                    .gap(px(8.))
                                    .px(px(22.))
                                    .pb(px(10.))
                                    .children(banners),
                            )
                        })
                        .child(div().flex_1().min_h_0().child(view)),
                )
                .into_any_element()
        } else {
            self.starting(&phase, &p, cx)
        };
        let asking = self.asking.as_ref().map(|q| self.question(q, &p, cx).into_any_element());
        page.relative()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.answer(false, cx);
                }
            }))
            .child(content)
            .children(asking)
    }
}

/// A view's content, scrolling when it doesn't fit.
fn scrolling(id: &'static str, content: impl IntoElement) -> AnyElement {
    div().size_full().child(div().id(id).size_full().overflow_y_scrollbar().child(content)).into_any_element()
}
