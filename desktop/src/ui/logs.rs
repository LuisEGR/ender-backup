use gpui::{AnyElement, Context, IntoElement, SharedString, div, prelude::*, px};
use gpui_base::SelectableText;
use gpui_component::input::Input;

use super::theme::Palette;
use super::widgets::*;
use super::{MainView, scrolling};

impl MainView {
    pub(super) fn logs(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let (l, locale) = (model.lang(), model.locale);
        let state = model.state.clone().unwrap_or_default();
        let filter = self.controls.filter.read(cx).value().trim().to_lowercase();
        let total = state.events.len();
        let shown: Vec<_> = state
            .events
            .iter()
            .rev()
            .filter(|e| filter.is_empty() || e.text.to_lowercase().contains(&filter))
            .collect();
        let count = if filter.is_empty() {
            l.tv("{n} entries", &[("n", &locale.num(total as i64))])
        } else {
            let (a, b) = (locale.num(shown.len() as i64), locale.num(total as i64));
            l.tv("{a} of {b}", &[("a", &a), ("b", &b)])
        };
        let empty = shown.is_empty().then(|| {
            let text = if total > 0 { l.t("Nothing matches.") } else { l.t("Nothing yet.") };
            div().py(px(22.)).text_center().text_color(p.muted).child(text)
        });
        let rows = shown.into_iter().map(|e| {
            div()
                .flex()
                .gap(px(10.))
                .px(px(14.))
                .py(px(3.))
                .hover(|s| s.bg(p.fill))
                .child(div().w(px(64.)).flex_none().text_color(p.faint).child(e.time.clone()))
                .child(div().flex_1().min_w_0().child(SelectableText::new(
                    SharedString::from(format!("event-{}", e.seq)),
                    e.text.clone(),
                )))
        });
        let list = div().flex().flex_col().py(px(4.)).children(empty).children(rows);
        div()
            .size_full()
            .px(px(22.))
            .pb(px(18.))
            .child(
                panel(p)
                    .size_full()
                    .child(
                        row(p, true)
                            .border_b_1()
                            .border_color(p.line)
                            .child(div().flex_1().child(Input::new(&self.controls.filter)))
                            .child(small(count, p)),
                    )
                    .child(div().flex_1().min_h_0().child(scrolling("events", list))),
            )
            .into_any_element()
    }
}
