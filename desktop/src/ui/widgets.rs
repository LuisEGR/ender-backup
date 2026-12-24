//! The pieces the views are made of.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Div, ElementId, Hsla, PathBuilder, Pixels,
    SharedString, Stateful, Svg, Window, canvas, div, point, prelude::*, pulsating_between, px, relative,
    svg,
};
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::tooltip::Tooltip;

use super::theme::Palette;

macro_rules! icons {
    ($($name:ident: $file:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub enum Icon { $($name,)* }
        impl Icon {
            fn bytes(self) -> &'static [u8] {
                match self { $(Icon::$name => include_bytes!(concat!("../../assets/icons/", $file, ".svg")),)* }
            }
        }
    };
}

icons! {
    Home: "home"; Gear: "gear"; List: "list"; Photo: "photo"; Video: "video"; Disk: "disk";
    Squeeze: "squeeze"; Phone: "phone";
}

pub fn icon(icon: Icon, size: f32, color: Hsla) -> Svg {
    svg().data(icon.bytes()).size(px(size)).flex_none().text_color(color)
}

/// An icon on a rounded square.
pub fn icon_tile(which: Icon, size: f32, color: Hsla, background: Hsla) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(9.))
        .bg(background)
        .child(icon(which, if size > 32. { 18. } else { 16. }, color))
}

macro_rules! layers {
    ($width:expr, $height:expr, $($file:literal: $color:expr),*) => {
        div().relative().flex_none().w(px($width)).h(px($height))
            $(.child(svg().data(include_bytes!(concat!("../../assets/", $file, ".svg")))
                .absolute().top_0().left_0().size_full().text_color($color)))*
    };
}

/// The "ender." wordmark.
pub fn wordmark(width: f32, p: &Palette) -> Div {
    layers!(width, width * 89. / 326., "mark": p.ink, "mark-dot": p.dot)
}

pub fn sprig(width: f32, p: &Palette) -> Div {
    layers!(width, width * 1.5, "sprig-stem": p.stem, "sprig-leaf": p.leaf)
}

pub fn mushroom(width: f32, p: &Palette) -> Div {
    layers!(width, width * 1.1, "mushroom-stem": p.mushroom_stem, "mushroom-stem-edge": p.mushroom_edge,
        "mushroom-cap": p.cap, "mushroom-spots": p.spot)
}

pub fn panel(p: &Palette) -> Div {
    div().flex().flex_col().min_w_0().bg(p.panel).border_1().border_color(p.line).rounded(px(10.))
}

pub fn heading(text: String, p: &Palette) -> Div {
    div()
        .px(px(14.))
        .pt(px(11.))
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(p.muted)
        .child(text.to_uppercase())
}

pub fn small(text: impl Into<SharedString>, p: &Palette) -> Div {
    div().min_w_0().text_size(px(12.)).text_color(p.muted).child(text.into())
}

pub fn button(id: impl Into<ElementId>, label: String) -> Button {
    Button::new(id).label(label).outline().small().text_size(px(13.)).h(px(30.)).px(px(12.))
}

pub fn primary_button(id: impl Into<ElementId>, label: String) -> Button {
    Button::new(id).label(label).primary().small().text_size(px(13.)).h(px(30.)).px(px(14.))
}

pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

pub fn dot(color: Hsla) -> Div {
    div().size(px(7.)).flex_none().rounded_full().bg(color)
}

/// Draws attention while something is going on, fading to `faintest` and back.
pub fn pulsing(id: impl Into<ElementId>, faintest: f32, element: Div) -> AnyElement {
    element
        .with_animation(
            id,
            // Few frames, all pulsing at once: it can go on for hours, next to a video encoder.
            Animation::new(Duration::from_millis(1400))
                .repeat_synced()
                .with_max_fps(10.)
                .with_easing(pulsating_between(faintest, 1.)),
            |el, delta| el.opacity(delta),
        )
        .into_any_element()
}

/// A progress bar, `fraction` full; `live` while it's moving.
pub fn bar(
    id: impl Into<ElementId>,
    height: f32,
    fraction: f32,
    color: Hsla,
    live: bool,
    p: &Palette,
) -> Div {
    let filled = div().h_full().w(relative(fraction.clamp(0., 1.))).rounded(px(height / 2.)).bg(color);
    div().w_full().h(px(height)).rounded(px(height / 2.)).bg(p.fill).child(if live {
        pulsing(id, 0.65, filled)
    } else {
        filled.into_any_element()
    })
}

/// The jar (as on the iPhone): how much of a phone is backed up. Its rim is `rim`.
pub fn jar(fraction: f32, title: String, subtitle: String, rim: Hsla, p: &Palette) -> Div {
    let p = *p;
    let text = if fraction >= 0.55 { p.on_liquid } else { p.ink };
    div()
        .relative()
        .flex_none()
        .size(px(92.))
        .m(px(6.))
        .child(
            div().absolute().inset(px(-5.)).rounded_full().bg(rim).shadow_md().p(px(1.)).child(
                div().size_full().rounded_full().bg(p.jar_rim).p(px(4.)).child(
                    div().size_full().rounded_full().bg(p.jar).child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| paint_liquid(bounds, fraction, &p, window),
                        )
                        .size_full(),
                    ),
                ),
            ),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_color(text)
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(26.))
                        .font_weight(gpui::FontWeight::BLACK)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .line_height(px(13.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(subtitle),
                ),
        )
}

/// Fills a circle up to `fraction` of its height, with the surface seen slightly from above.
fn paint_liquid(bounds: Bounds<Pixels>, fraction: f32, p: &Palette, window: &mut Window) {
    if fraction <= 0. {
        return; // no surface showing at the bottom of an empty jar
    }
    let radius = f32::from(bounds.size.width) / 2.;
    let center = bounds.center();
    let at = |x: f32, y: f32| point(center.x + px(x), center.y + px(y));
    let level = radius - 2. * radius * fraction.min(1.);
    let half = |y: f32| (radius * radius - y * y).max(0.).sqrt();

    const STEPS: usize = 48;
    // Along the wall from the surface on the right, under the liquid, to the left.
    let start = (level / radius).clamp(-1., 1.).asin();
    let mut body = PathBuilder::fill();
    body.move_to(at(half(level), level));
    for i in 1..=STEPS {
        let angle = start + (std::f32::consts::PI - 2. * start) * i as f32 / STEPS as f32;
        body.line_to(at(radius * angle.cos(), radius * angle.sin()));
    }
    body.close();
    if let Ok(path) = body.build() {
        window.paint_path(path, p.liquid);
    }

    // The surface: an ellipse kept inside the wall.
    let depth = 4_f32.min(radius - level.abs());
    let width = half(level.abs() + depth / 2.);
    if width > 0. && depth > 0. {
        let mut surface = PathBuilder::fill();
        for i in 0..STEPS {
            let angle = std::f32::consts::TAU * i as f32 / STEPS as f32;
            let to = at(width * angle.cos(), level + depth * angle.sin());
            if i == 0 { surface.move_to(to) } else { surface.line_to(to) }
        }
        surface.close();
        if let Ok(path) = surface.build() {
            window.paint_path(path, p.liquid_top);
        }
    }
}

/// A settings row: a title, what it does, and its control.
pub fn row(p: &Palette, first: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(14.))
        .py(px(10.))
        .when(!first, |el| el.border_t_1().border_color(p.line))
}

pub fn row_text(title: String, hint: Option<String>, p: &Palette) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(div().font_weight(gpui::FontWeight::MEDIUM).child(title))
        .when_some(hint, |el, hint| el.child(small(hint, p)))
}

/// Text cut with an ellipsis, whole in a tooltip.
pub fn cut(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div().id(id).min_w_0().truncate().tooltip(tooltip(text.clone())).child(text)
}
