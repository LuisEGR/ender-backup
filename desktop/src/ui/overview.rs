use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, ClipboardItem, Context, FontWeight, HighlightStyle, Hsla, InteractiveText, IntoElement,
    SharedString, StyledText, div, img, prelude::*, px, relative,
};

use super::theme::Palette;
use super::widgets::*;
use super::{MainView, View, scrolling};
use crate::api::{CopyCount, Device, MediaCount, Progress, RecentFile, State};
use crate::format::percent;

fn bold(weight: FontWeight) -> HighlightStyle {
    HighlightStyle { font_weight: Some(weight), ..Default::default() }
}

/// Text with some parts of it standing out.
fn with_strong(parts: &[(&str, bool)]) -> StyledText {
    let mut text = String::new();
    let mut strong = Vec::new();
    for (part, is_strong) in parts {
        let start = text.len();
        text.push_str(part);
        if *is_strong {
            strong.push((start..text.len(), bold(FontWeight::BOLD)));
        }
    }
    StyledText::new(text).with_highlights(strong)
}

fn is_video(name: &str) -> bool {
    let extension = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    matches!(extension.as_str(), "mov" | "mp4" | "m4v" | "3gp" | "avi" | "mkv")
}

/// Never backed up anything, has said nothing and isn't here now: folded into "N more".
fn is_quiet(d: &Device) -> bool {
    d.assets == 0 && d.library_total == 0 && d.phone.is_none() && d.is_away()
}

impl MainView {
    pub(super) fn overview(&mut self, width: f32, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = self.model.read(cx).state.clone().unwrap_or_default();
        let one_column = width <= 980.;
        let left = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(self.library(&s, one_column, p, cx))
            .child(self.phones(&s, p, cx))
            .child(self.recent(&s, p, cx));
        let right = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(self.compression(&s, p, cx))
            .child(self.add_a_phone(&s, p, cx));
        let columns = div().flex().gap(px(14.)).px(px(22.)).pb(px(18.));
        let content = if one_column {
            columns.flex_col().child(left).child(right)
        } else {
            columns
                .items_start()
                .child(left.flex_basis(relative(0.61)).flex_shrink(1.))
                .child(right.flex_basis(relative(0.39)).flex_shrink(1.))
        };
        scrolling("overview", content)
    }

    fn library(&self, s: &State, narrow: bool, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let (l, locale) = (model.lang(), model.locale);
        let size = |n: i64| locale.bytes(n as f64);
        let tile = |which: Icon, number: String, about: AnyElement| {
            div().flex().gap(px(10.)).min_w_0().child(icon_tile(which, 34., p.accent, p.tint)).child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(20.))
                            .line_height(px(23.))
                            .font_weight(FontWeight::BOLD)
                            .child(number),
                    )
                    .child(about),
            )
        };
        let media = |id: &'static str, which: Icon, name: String, m: &MediaCount| {
            let on_disk = l.tv("{size} on disk", &[("size", &size(m.bytes + m.copy_bytes))]);
            let split = l.tv(
                "{a} originals + {b} compressed copies",
                &[("a", &size(m.bytes)), ("b", &size(m.copy_bytes))],
            );
            let about = small(format!("{name} · {on_disk}"), p).id(id).tooltip(tooltip(split));
            tile(which, locale.num(m.count), about.into_any_element())
        };
        let free = if s.disk_total > 0 {
            l.tv("{size} free", &[("size", &locale.bytes(s.disk_free as f64))])
        } else {
            "—".into()
        };
        // Long paths lose their start, not the folder's name.
        let dest = div()
            .id("dest")
            .text_size(px(12.))
            .text_color(p.muted)
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis_start()
            .tooltip(tooltip(s.dest.clone()))
            .child(s.dest.clone());

        let lib = &s.library;
        let (photos, videos) = (lib.photos.bytes, lib.videos.bytes);
        let copies = lib.photos.copy_bytes + lib.videos.copy_bytes;
        let used = s.disk_total.saturating_sub(s.disk_free) as i64;
        let other = (used - photos - videos - copies).max(0);
        let part = |n: i64, color: Hsla| {
            let share = if s.disk_total > 0 { n as f32 / s.disk_total as f32 } else { 0. };
            div().h_full().flex_none().w(relative(share.clamp(0., 1.))).bg(color)
        };
        let key = |color: Option<Hsla>, text: String| {
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .when_some(color, |el, color| el.child(div().size(px(8.)).rounded(px(2.)).bg(color)))
                .child(text)
        };
        let legend = div()
            .flex()
            .flex_wrap()
            .gap_x(px(14.))
            .gap_y(px(4.))
            .px(px(14.))
            .pb(px(12.))
            .text_size(px(11.5))
            .text_color(p.muted)
            .when(s.disk_total > 0, |el| {
                el.child(key(Some(p.accent), l.tv("Photo originals {size}", &[("size", &size(photos))])))
                    .child(key(Some(p.video), l.tv("Video originals {size}", &[("size", &size(videos))])))
                    .when(copies > 0, |el| {
                        el.child(key(
                            Some(p.ok),
                            l.tv("Compressed copies {size}", &[("size", &size(copies))]),
                        ))
                    })
                    .child(key(Some(p.faint), l.tv("Other files {size}", &[("size", &size(other))])))
                    .child(key(None, l.tv("of {size}", &[("size", &locale.bytes(s.disk_total as f64))])))
            });

        panel(p)
            .child(heading(l.t("Backed up on this computer"), p))
            .child(
                div()
                    .grid()
                    .grid_cols(if narrow { 2 } else { 3 })
                    .gap(px(10.))
                    .px(px(14.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .child(media("photos", Icon::Photo, l.t("photos"), &lib.photos))
                    .child(media("videos", Icon::Video, l.t("videos"), &lib.videos))
                    .child(tile(Icon::Disk, free, dest.into_any_element()).when(narrow, |el| el.col_span(2))),
            )
            .child(
                div()
                    .flex()
                    .mx(px(14.))
                    .mt(px(10.))
                    .mb(px(6.))
                    .h(px(8.))
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(p.fill)
                    .child(part(photos, p.accent).rounded_l(px(4.)))
                    .child(part(videos, p.video))
                    .child(part(copies, p.ok))
                    .child(part(other, p.faint)),
            )
            .child(legend)
    }

    fn phones(&self, s: &State, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.model.read(cx).lang();
        let hidden = s.devices.iter().filter(|d| is_quiet(d)).count();
        let more = (hidden > 0).then(|| {
            let text = if self.all_phones {
                l.t("Show fewer")
            } else {
                let n = self.model.read(cx).locale.num(hidden as i64);
                l.tv("{n} more with nothing backed up", &[("n", &n)])
            };
            div()
                .id("more-phones")
                .px(px(14.))
                .py(px(8.))
                .border_t_1()
                .border_color(p.line)
                .text_size(px(12.))
                .text_color(p.muted)
                .cursor_pointer()
                .hover(|st| st.bg(p.fill).text_color(p.ink))
                .child(text)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.all_phones = !this.all_phones;
                    cx.notify();
                }))
        });
        let empty = s.devices.is_empty().then(|| {
            div()
                .px(px(14.))
                .py(px(22.))
                .text_center()
                .text_color(p.muted)
                .child(l.t("No phones yet — scan the code with the Ender app."))
        });
        let shown = s.devices.iter().filter(|d| self.all_phones || !is_quiet(d)).enumerate();
        let rows: Vec<_> = shown.map(|(i, d)| self.phone(i, d, p, cx)).collect();
        panel(p)
            .child(heading(l.t("Phones"), p))
            .children(empty)
            .child(div().id("phones").max_h(px(640.)).overflow_y_scroll().children(rows))
            .children(more)
    }

    fn phone(&self, i: usize, d: &Device, p: &Palette, cx: &Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let (l, locale) = (model.lang(), model.locale);
        let uploading = d.state == "uploading";
        let id = |what: &str| SharedString::from(format!("{what}-{i}"));
        let size = |n: i64| locale.bytes(n as f64);

        let (mark, state, color) = match d.state.as_str() {
            "uploading" => (pulsing(id("busy"), 0.35, dot(p.accent)), l.t("Backing up"), p.accent),
            "connected" => (dot(p.ok).into_any_element(), l.t("Connected"), p.ok),
            _ => (dot(p.faint).into_any_element(), locale.ago(d.last_seen_unix), p.muted),
        };
        let mut about = Vec::new();
        if uploading {
            about.push(l.tv("Receiving {name}", &[("name", &d.current)]));
            let speed = model.speed(&d.id);
            if speed > 0. {
                about.push(format!("{}/s", locale.bytes(speed)));
            }
            if d.session_items > 0 {
                about.push(l.tv("{n} this session", &[("n", &locale.num(d.session_items))]));
            }
        } else {
            about.push(l.tv("{size} on this computer", &[("size", &size(d.photo_bytes + d.video_bytes))]));
            if d.last_backup > 0 {
                about.push(l.tv("last backup {when}", &[("when", &locale.ago(d.last_backup))]));
            }
            if d.deleted > 0 {
                about.push(l.tv("{n} deleted on phone", &[("n", &locale.num(d.deleted))]));
            }
        }

        let share = d.backed_up();
        let title = share.map_or("—".into(), |s| format!("{}%", (100. * s).round()));
        let subtitle = if share.is_some() { l.t("backed up") } else { l.t("not checked") };
        let rim = if uploading { p.accent } else { p.jar_edge };

        // Counts with their size underneath; "—" when the phone hasn't said.
        let phone = d.phone.as_ref();
        let column = || div().flex().flex_col().items_end().flex_basis(relative(0.25)).min_w_0();
        let cell = |n: Option<i64>, bytes: Option<i64>, strong: bool| {
            column()
                .child(
                    div()
                        .when(strong, |el| el.font_weight(FontWeight::SEMIBOLD))
                        .child(n.map_or("—".into(), |n| locale.num(n))),
                )
                .children(bytes.map(|b| div().text_size(px(11.)).text_color(p.muted).child(size(b))))
        };
        let line = || div().flex().gap(px(8.)).text_size(px(12.5)).line_height(px(17.));
        let first = || div().flex_basis(relative(0.25)).min_w_0();
        let head = |text: String| column().child(div().max_w_full().truncate().child(text));
        let kind = |which: Icon, name: String, cells: [gpui::Div; 3]| {
            line()
                .py(px(3.))
                .border_t_1()
                .border_color(p.line)
                .child(
                    first()
                        .flex()
                        .gap(px(5.))
                        .text_color(p.muted)
                        .child(icon(which, 14., p.muted).mt(px(1.)))
                        .child(name),
                )
                .children(cells)
        };
        let counts = div()
            .child(
                line()
                    .pb(px(3.))
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(first())
                    .child(head(l.t("On the phone")))
                    .child(head(l.t("Backed up")))
                    .child(head(l.t("Compressed"))),
            )
            .child(kind(
                Icon::Photo,
                l.t("Photos"),
                [
                    cell(phone.map(|m| m.photos), phone.and_then(|m| m.photo_bytes), false),
                    cell(Some(d.photos), Some(d.photo_bytes), true),
                    cell(Some(d.compressed_photos), Some(d.compressed_photo_bytes), false),
                ],
            ))
            .child(kind(
                Icon::Video,
                l.t("Videos"),
                [
                    cell(phone.map(|m| m.videos), phone.and_then(|m| m.video_bytes), false),
                    cell(Some(d.videos), Some(d.video_bytes), true),
                    cell(Some(d.compressed_videos), Some(d.compressed_video_bytes), false),
                ],
            ));

        row(p, i == 0)
            .gap(px(18.))
            .px(px(18.))
            .py(px(16.))
            .child(jar(share.unwrap_or(0.), title, subtitle, rim, p))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(d.title().to_string()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color)
                                    .child(mark)
                                    .child(state),
                            ),
                    )
                    .child(counts)
                    .child(cut(id("about"), about.join(" · ")).text_size(px(12.)).text_color(p.muted)),
            )
            .into_any_element()
    }

    fn recent(&self, s: &State, p: &Palette, cx: &Context<Self>) -> gpui::Div {
        let model = self.model.read(cx);
        let (l, locale) = (model.lang(), model.locale);
        let file = |(i, f): (usize, &RecentFile)| {
            let which = if is_video(&f.name) { Icon::Video } else { Icon::Photo };
            let mut about = locale.bytes(f.size as f64);
            if !f.device.is_empty() {
                about = format!("{about} · {}", f.device);
            }
            row(p, i == 0)
                .py(px(8.))
                .gap(px(10.))
                .child(icon_tile(which, 30., p.accent, p.tint))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(cut(SharedString::from(format!("recent-{i}")), f.name.clone()))
                        .child(small(about, p).truncate()),
                )
                .child(small(locale.ago(f.at), p).flex_none())
        };
        panel(p).child(heading(l.t("Recently backed up"), p)).map(|el| {
            if s.recent.is_empty() {
                let text = l.t("Nothing yet. Files show up here as phones back up.");
                el.child(small(text, p).p(px(14.)))
            } else {
                el.children(s.recent.iter().enumerate().map(file))
            }
        })
    }

    fn compression(&self, s: &State, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let (l, locale) = (model.lang(), model.locale);
        let (settings, c, lib) = (&s.compress, &s.conversion, &s.library);
        let progress = c.progress.as_ref().filter(|r| r.active);
        let any_on = settings.compress || settings.compress_videos;
        let size = |n: i64| locale.bytes(n as f64);

        let kind = |id: &'static str, name: String, k: &CopyCount, on: bool, live: bool| {
            let line = || div().flex().justify_between().gap(px(8.));
            let block = div().px(px(14.)).pt(px(10.));
            let name = div().font_weight(FontWeight::BOLD).child(name);
            if k.count == 0 {
                let state = if on { l.t("none compressed yet") } else { l.t("off") };
                return block.child(line().child(name).child(small(state, p)));
            }
            let saved = k.before - k.after;
            let copies = l.tv(
                "{n} copies · {before} → {after}",
                &[("n", &locale.num(k.count)), ("before", &size(k.before)), ("after", &size(k.after))],
            );
            let share = if k.before > 0 { k.after as f32 / k.before as f32 } else { 0. };
            block
                .child(
                    line().child(name).child(
                        div()
                            .text_color(p.ok)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("−{}%", percent(saved, k.before))),
                    ),
                )
                .child(div().mt(px(6.)).mb(px(2.)).child(bar(id, 8., share, p.ok, on && live, p)))
                .child(
                    line()
                        .child(small(copies, p))
                        .child(small(l.tv("{size} saved", &[("size", &size(saved))]), p).flex_none()),
                )
                .when(k.removed > 0, |el| {
                    el.child(small(l.tv("{n} originals deleted", &[("n", &locale.num(k.removed))]), p))
                })
        };

        let content = if !any_on && lib.photo_copies.count == 0 && lib.video_copies.count == 0 {
            // The word "Settings" in it leads there.
            let text = l.t("Off. Turn it on in {settings} to keep a smaller copy of each photo and video.");
            let link = l.t("Settings");
            let start = text.find("{settings}").unwrap_or(0);
            let range = start..start + link.len();
            let text = StyledText::new(text.replace("{settings}", &link)).with_highlights([(
                range.clone(),
                HighlightStyle {
                    color: Some(p.link),
                    underline: Some(gpui::UnderlineStyle { thickness: px(1.), ..Default::default() }),
                    ..Default::default()
                },
            )]);
            let view = cx.entity();
            div().p(px(14.)).text_color(p.muted).child(
                InteractiveText::new("compression-off", text).on_click(vec![range], move |_, _, cx| {
                    view.update(cx, |v, cx| v.show(View::Settings, cx))
                }),
            )
        } else {
            let live = |video| progress.is_some_and(|r| r.items.iter().any(|it| it.is_video() == video));
            let count = |text: &str, n: i64| (n > 0).then(|| l.tv(text, &[("n", &locale.num(n))]));
            let waiting = if any_on && progress.is_none() { c.remaining } else { 0 };
            let extra: Vec<String> = [
                count("{n} waiting", waiting),
                count("{n} kept as they were", c.not_smaller),
                count("{n} couldn't be read", c.failed),
            ]
            .into_iter()
            .flatten()
            .collect();
            div()
                .pb(px(12.))
                .child(kind("photo-copies", l.t("Photos"), &lib.photo_copies, settings.compress, live(false)))
                .child(kind(
                    "video-copies",
                    l.t("Videos"),
                    &lib.video_copies,
                    settings.compress_videos,
                    live(true),
                ))
                .when(!extra.is_empty(), |el| el.child(small(extra.join(" · "), p).px(px(14.)).mt(px(8.))))
        };
        panel(p)
            .child(heading(l.t("Compression"), p))
            .child(content)
            .children(progress.map(|r| self.compressing(r, p, cx)))
    }

    /// What's being compressed right now.
    fn compressing(&self, r: &Progress, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let (l, locale) = (model.lang(), model.locale);
        let total = r.total.max(r.done);
        let (videos, photos): (Vec<_>, Vec<_>) = r.items.iter().partition(|it| it.is_video());
        // Items in progress count for their share.
        let partial = videos.iter().map(|it| it.percent / 100.).sum::<f32>() + 0.5 * photos.len() as f32;
        let fraction = if total > 0 { (r.done as f32 + partial) / total as f32 } else { 0. };
        let (i, n) = (locale.num((r.done + 1).min(total)), locale.num(total));
        let photos = (!photos.is_empty()).then(|| {
            let names: Vec<&str> = photos.iter().take(2).map(|it| it.name.as_str()).collect();
            let kind = if photos.len() == 1 { l.t("Photo") } else { l.t("Photos") };
            let rest = photos.len().saturating_sub(2);
            let more =
                if rest > 0 { l.tv(" and {n} more", &[("n", &rest.to_string())]) } else { String::new() };
            small(format!("{kind}: {}{more}", names.join(", ")), p).truncate()
        });
        let videos = videos.into_iter().enumerate().map(|(i, it)| {
            let phase = if it.phase.is_empty() { l.t("encoding") } else { l.t(&it.phase) };
            div()
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(small(format!("{} · {phase}", it.name), p).flex_1().truncate())
                        .child(small(format!("{}%", it.percent.floor()), p).flex_none()),
                )
                .child(
                    bar(SharedString::from(format!("video-{i}")), 3., it.percent / 100., p.accent, false, p)
                        .mt(px(4.)),
                )
        });
        div()
            .mx(px(14.))
            .mb(px(12.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(9.))
            .bg(p.tint)
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .font_weight(FontWeight::BOLD)
                            .child(icon(Icon::Squeeze, 16., p.accent))
                            .child(l.tv("Compressing {i} of {n}", &[("i", &i), ("n", &n)])),
                    )
                    .children(r.eta_seconds.map(|secs| small(locale.eta(secs), p).text_right())),
            )
            .child(bar("compressing", 6., fraction, p.accent, true, p))
            .children(videos)
            .children(photos)
    }

    fn add_a_phone(&self, s: &State, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let l = model.lang();
        let qr_size = if self.big_qr { 240. } else { 132. };
        let qr = div()
            .id("qr")
            .flex_none()
            .size(px(qr_size))
            .p(px(6.))
            .rounded(px(10.))
            .bg(p.qr_bg)
            .border_1()
            .border_color(p.line)
            .cursor_pointer()
            .tooltip(tooltip(l.t("Click to enlarge")))
            .children(model.qr.clone().map(|qr: Arc<_>| img(qr).size_full()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.big_qr = !this.big_qr;
                cx.notify();
            }));
        let (open, on_phone) = (l.t("Open the"), l.t("app on the iPhone."));
        let (pick, or_tap, scan) = (l.t("Pick"), l.t(", or tap"), l.t("Scan QR code"));
        let steps = [
            with_strong(&[(&open, false), (" ", false), ("Ender", true), (" ", false), (&on_phone, false)]),
            with_strong(&[
                (&pick, false),
                (" ", false),
                (&s.name, true),
                (&or_tap, false),
                (" ", false),
                (&scan, true),
                (".", false),
            ]),
            with_strong(&[(&l.t("Approve the request that shows up here."), false)]),
        ];
        let steps = steps.into_iter().enumerate().map(|(i, step)| {
            div()
                .flex()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(p.muted)
                .child(div().flex_none().child(format!("{}.", i + 1)))
                .child(div().flex_1().min_w_0().child(step))
        });
        let copy = if self.copied { l.t("Copied") } else { l.t("Copy link") };
        panel(p).child(heading(l.t("Add a phone"), p)).child(
            div()
                .flex()
                .gap(px(14.))
                .items_center()
                .px(px(14.))
                .py(px(12.))
                .when(self.big_qr, |el| el.flex_col())
                .child(qr)
                .child(
                    div()
                        .min_w_0()
                        .when(!self.big_qr, |el| el.flex_1())
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .children(steps)
                        .child(
                            div()
                                .mt(px(5.))
                                .flex()
                                .flex_wrap()
                                .gap(px(6.))
                                .child(button("copy-link", copy).on_click(cx.listener(|this, _, _, cx| this.copy_link(cx))))
                                .child(
                                    button("new-code", l.t("New code"))
                                        .tooltip(l.t("Phones already paired will have to scan again"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let l = this.model.read(cx).lang();
                                            this.confirm(
                                                "Create a new pairing code? Phones that are already paired will have to scan again.",
                                                l.t("Create code"),
                                                |m, cx| m.act("new-token", cx),
                                                window,
                                                cx,
                                            );
                                        })),
                                ),
                        )
                        .child(cut("pair-link", s.pair_url.clone()).mt(px(5.)).text_size(px(12.)).text_color(p.muted)),
                ),
        )
    }

    fn copy_link(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.model.read(cx).state.clone() else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(state.pair_url.clone()));
        self.copied = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let _ = this.update(cx, |this, cx| {
                this.copied = false;
                cx.notify();
            });
        })
        .detach();
    }
}
