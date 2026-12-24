use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, PathPromptOptions, SharedString, Subscription,
    Window, div, prelude::*, px,
};
use gpui_component::Disableable as _;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::searchable_list::SearchableListItem;
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::switch::Switch;

use super::theme::Palette;
use super::widgets::*;
use super::{MainView, scrolling};
use crate::api::{Level, Settings};
use crate::i18n::Lang;
use crate::model::Model;

/// An option of a list: what it stands for and how it reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    id: String,
    label: SharedString,
}

impl SearchableListItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &String {
        &self.id
    }
}

struct Picker {
    state: Entity<SelectState<Vec<Choice>>>,
    choices: Vec<Choice>,
    chosen: Option<String>,
}

impl Picker {
    fn new(window: &mut Window, cx: &mut Context<MainView>) -> Self {
        let state = cx.new(|cx| SelectState::new(Vec::new(), None, window, cx));
        Picker { state, choices: Vec::new(), chosen: None }
    }

    /// Runs `change` with each option picked.
    fn on_pick(
        &self,
        model: &Entity<Model>,
        cx: &mut Context<MainView>,
        change: impl Fn(&mut Model, String, &mut Context<Model>) + 'static,
    ) -> Subscription {
        let model = model.clone();
        cx.subscribe(&self.state, move |_, _, event: &SelectEvent<Vec<Choice>>, cx| {
            if let SelectEvent::Confirm(Some(id)) = event {
                model.update(cx, |m, cx| change(m, id.clone(), cx));
            }
        })
    }

    fn follow(
        &mut self,
        choices: Vec<Choice>,
        chosen: &str,
        window: &mut Window,
        cx: &mut Context<MainView>,
    ) {
        let new_choices = self.choices != choices;
        // Compared with what the list has, not with what was last put there: picking changes it.
        let shown = self.state.read(cx).selected_value().cloned();
        if !new_choices && shown.as_deref() == Some(chosen) && self.chosen.as_deref() == Some(chosen) {
            return;
        }
        self.state.update(cx, |state, cx| {
            if new_choices {
                state.set_items(choices.clone(), window, cx);
            }
            state.set_selected_value(&chosen.to_string(), window, cx);
        });
        self.choices = choices;
        self.chosen = Some(chosen.to_string());
    }
}

/// The window's text boxes and lists, kept in step with the model.
pub struct Controls {
    dest: Entity<InputState>,
    name: Entity<InputState>,
    pub(super) filter: Entity<InputState>,
    language: Picker,
    format: Picker,
    photo_level: Picker,
    video_level: Picker,
    lang: Option<Lang>,
}

impl Controls {
    pub fn new(
        model: &Entity<Model>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<MainView>,
    ) -> Self {
        let controls = Controls {
            dest: cx.new(|cx| InputState::new(window, cx)),
            name: cx.new(|cx| InputState::new(window, cx)),
            filter: cx.new(|cx| InputState::new(window, cx)),
            language: Picker::new(window, cx),
            format: Picker::new(window, cx),
            photo_level: Picker::new(window, cx),
            video_level: Picker::new(window, cx),
            lang: None,
        };
        let mut typed = |input: &Entity<InputState>, set: fn(&mut Settings, String)| {
            let model = model.clone();
            subscriptions.push(cx.subscribe(input, move |_, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    model.update(cx, |m, cx| m.edit(|s| set(s, text), cx));
                }
            }));
        };
        typed(&controls.dest, |s, text| s.dest = text);
        typed(&controls.name, |s, text| s.name = text);
        subscriptions.push(cx.subscribe(&controls.filter, |_, _, _: &InputEvent, cx| cx.notify()));
        subscriptions.extend([
            controls.format.on_pick(model, cx, |m, id, cx| m.edit(|s| s.format = id, cx)),
            controls.photo_level.on_pick(model, cx, |m, id, cx| m.edit(|s| s.photo_level = id, cx)),
            controls.video_level.on_pick(model, cx, |m, id, cx| m.edit(|s| s.video_level = id, cx)),
            // The language applies at once, without Save.
            controls
                .language
                .on_pick(model, cx, |m, id, cx| m.call(cx, move |c| c.set_language(&id), |_, _, _| {})),
        ]);
        controls
    }

    pub fn follow(&mut self, model: &Entity<Model>, window: &mut Window, cx: &mut Context<MainView>) {
        let model = model.read(cx);
        let Some(state) = model.state.clone() else { return };
        let (l, form) = (model.lang(), model.form.clone());

        for (input, value) in [(&self.dest, &form.dest), (&self.name, &form.name)] {
            if input.read(cx).value() != *value {
                input.update(cx, |input, cx| input.set_value(value.clone(), window, cx));
            }
        }
        if self.lang != Some(l) {
            self.lang = Some(l);
            self.filter.update(cx, |input, cx| input.set_placeholder(l.t("Filter…"), window, cx));
        }

        let system = Lang::name(if state.system_language.is_empty() { "en" } else { &state.system_language });
        let mut languages =
            vec![Choice { id: String::new(), label: l.tv("System ({name})", &[("name", system)]).into() }];
        languages.extend(
            state.languages.iter().map(|c| Choice { id: c.clone(), label: Lang::name(c).to_string().into() }),
        );
        let levels = |levels: &[Level]| -> Vec<Choice> {
            levels.iter().map(|v| Choice { id: v.id.clone(), label: l.t(&v.label).into() }).collect()
        };
        self.language.follow(languages, &state.language_setting, window, cx);
        self.format.follow(
            vec![Choice { id: "avif".into(), label: "AVIF".into() }],
            &form.format,
            window,
            cx,
        );
        self.photo_level.follow(levels(&state.photo_levels), &form.photo_level, window, cx);
        self.video_level.follow(levels(&state.video_levels), &form.video_level, window, cx);
    }
}

fn hint_of(levels: &[Level], id: &str, video: bool, l: Lang) -> String {
    let Some(level) = levels.iter().find(|v| v.id == id) else { return String::new() };
    let description = l.t(&level.description);
    let more = if !video {
        let size = &level.typical_size;
        l.tv(
            "Typical size: HEIC {heic}%, JPEG {jpeg}%, screenshots {png}% of the original (SSIMULACRA 2 ≈ {s}).",
            &[
                ("heic", &size.heic.to_string()),
                ("jpeg", &size.jpeg.to_string()),
                ("png", &size.png.to_string()),
                ("s", &level.ssimulacra2.to_string()),
            ],
        )
    } else if level.by_camera {
        l.t("A copy that wouldn't save 10% isn't kept.")
    } else {
        l.t("The encoder setting is searched per video to reach it (slower); a copy that wouldn't save 10% isn't kept.")
    };
    format!("{description} {more}")
}

impl MainView {
    pub(super) fn settings(&mut self, width: f32, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let columns = if width <= 980. { 1 } else { 2 };
        let content = div()
            .grid()
            .grid_cols(columns)
            .items_start()
            .gap(px(14.))
            .px(px(22.))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(self.saving_to(p, cx))
                    .child(self.this_computer(p, cx)),
            )
            .child(self.compression_settings(p, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(scrolling("settings", content)))
            .child(div().flex_none().px(px(22.)).pt(px(14.)).pb(px(18.)).child(self.save_bar(p, cx)))
            .into_any_element()
    }

    /// A switch for one of the settings, sent with Save.
    fn setting_switch(
        &self,
        id: &'static str,
        label: String,
        value: fn(&mut Settings) -> &mut bool,
        p: &Palette,
        cx: &Context<Self>,
    ) -> Switch {
        let checked = *value(&mut self.model.read(cx).form.clone());
        Switch::new(id).checked(checked).color(p.toggle).accessibility_label(label).on_change(cx.listener(
            move |this, on: &bool, _, cx| {
                let on = *on;
                this.model.update(cx, |m, cx| m.edit(|s| *value(s) = on, cx));
            },
        ))
    }

    fn saving_to(&self, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let (l, locale, advanced) = (model.lang(), model.locale, model.prefs.advanced);
        let state = model.state.clone().unwrap_or_default();
        let (n, f) = (locale.num(state.indexed), locale.num(state.favorites));
        let indexed = if state.indexing {
            l.tv("Looking for photos already in this folder… {n} files so far", &[("n", &n)])
        } else if state.favorites > 0 {
            l.tv(
                "{n} files in this folder are recognised by the app, {f} of them favorites.",
                &[("n", &n), ("f", &f)],
            )
        } else {
            l.tv("{n} files in this folder are recognised by the app.", &[("n", &n)])
        };
        let drive = &state.drive;
        let mut about: Vec<String> =
            [&drive.name, &drive.connection].into_iter().filter(|s| !s.is_empty()).cloned().collect();
        if drive.testing {
            about.push(l.t("testing write speed…"));
        } else if drive.write_speed > 0. {
            about.push(l.tv("writes {speed}/s", &[("speed", &locale.bytes(drive.write_speed))]));
        }
        if state.folder_bytes > 0 {
            about
                .push(l.tv("this folder uses {size}", &[("size", &locale.bytes(state.folder_bytes as f64))]));
        }
        let about =
            if about.is_empty() { l.t("Test how fast this drive writes") } else { about.join(" · ") };

        let each_phone = l.t("Separate folder for each phone");
        let each_album = l.t("Folder for each album");
        panel(p)
            .child(heading(l.t("Saving to"), p))
            .child(
                div()
                    .px(px(14.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.controls.dest).aria_label(l.t("Backup folder")),
                                ),
                            )
                            .child(
                                button("choose", l.t("Choose…"))
                                    .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx))),
                            )
                            .child(button("open-folder", l.t("Open")).on_click(cx.listener(|this, _, _, cx| {
                                this.model.update(cx, |m, cx| m.act("open-folder", cx))
                            }))),
                    )
                    .child(small(l.t("New phones save here. Each phone below can have a folder of its own."), p))
                    .child(small(indexed, p)),
            )
            .children(self.phone_folders(p, cx))
            .child(
                row(p, false)
                    .child(row_text(
                        each_phone.clone(),
                        Some(l.t("Off: everything goes straight into the folder above.")),
                        p,
                    ))
                    .child(self.setting_switch("device-folders", each_phone, |s| &mut s.device_folders, p, cx)),
            )
            .child(
                row(p, false)
                    .child(row_text(
                        each_album.clone(),
                        Some(l.t("Photos in an album (e.g. WhatsApp) go in a folder named after it; a photo in several albums is hard-linked into each.")),
                        p,
                    ))
                    .child(self.setting_switch("album-folders", each_album, |s| &mut s.album_folders, p, cx)),
            )
            .when(advanced, |el| {
                el.child(
                    row(p, false)
                        .child(row_text(
                            l.t("Rescan the folder"),
                            Some(l.t("Look again for photos already here, so they aren't sent twice.")),
                            p,
                        ))
                        .child(button("rescan", l.t("Rescan")).disabled(state.indexing).on_click(cx.listener(
                            |this, _, _, cx| this.model.update(cx, |m, cx| m.act("rescan", cx)),
                        ))),
                )
                .child(row(p, false).child(row_text(l.t("Drive"), Some(about), p)).child(
                    button("speedtest", l.t("Test speed")).disabled(drive.testing).on_click(cx.listener(
                        |this, _, _, cx| this.model.update(cx, |m, cx| m.act("speedtest", cx)),
                    )),
                ))
            })
    }

    /// Each phone's folder: the default one, or its own.
    fn phone_folders(&self, p: &Palette, cx: &Context<Self>) -> Vec<AnyElement> {
        let model = self.model.read(cx);
        let l = model.lang();
        let Some(state) = model.state.clone() else { return Vec::new() };
        let listed = state.devices.iter().filter(|d| d.assets > 0 || d.own_dest || !d.is_away());
        listed
            .map(|d| {
                let id = |what: &str| SharedString::from(format!("{what}-{}", d.id));
                let (device, name, dest) = (d.id.clone(), d.title().to_string(), d.dest.clone());
                let (reset_device, reset_name) = (device.clone(), name.clone());
                let line = row(p, false)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name.clone()))
                            .when(!d.own_dest, |el| el.child(small(l.t("Default folder"), p)))
                            // Cut at the start: the folder's own name, at the end, tells them apart.
                            .child(
                                small(dest.clone(), p)
                                    .id(id("folder"))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis_start()
                                    .tooltip(tooltip(dest.clone())),
                            ),
                    )
                    .child(button(id("change-folder"), l.t("Change…")).on_click(cx.listener(
                        move |this, _, _, cx| {
                            let (device, name) = (device.clone(), name.clone());
                            let l = this.model.read(cx).lang();
                            let hint = l.tv(
                                "Choose the folder for {name} in the window that just opened…",
                                &[("name", &name)],
                            );
                            this.pick_folder(hint, dest.clone(), cx, move |m, folder, cx| {
                                m.set_device_folder(device, name, folder, cx)
                            });
                        },
                    )))
                    .when(d.own_dest, |el| {
                        el.child(button(id("default-folder"), l.t("Use default")).on_click(cx.listener(
                            move |this, _, _, cx| {
                                let (device, name) = (reset_device.clone(), reset_name.clone());
                                this.model
                                    .update(cx, |m, cx| m.set_device_folder(device, name, String::new(), cx));
                            },
                        )))
                    });
                let warning = (!d.dest_warning.is_empty())
                    .then(|| small(l.t(&d.dest_warning), p).px(px(14.)).pb(px(10.)).text_color(p.warn));
                div().child(line).children(warning).into_any_element()
            })
            .collect()
    }

    fn this_computer(&self, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let l = model.lang();
        let state = model.state.clone().unwrap_or_default();
        let mut network =
            vec![l.tv("Port {port}", &[("port", &state.port.to_string())]), state.hosts.join(", ")];
        network.push(state.os.clone());
        network.retain(|s| !s.is_empty());
        let fact = |title: String, text: String| {
            row(p, false).flex_col().items_stretch().gap(px(6.)).child(row_text(title, Some(text), p))
        };
        panel(p)
            .child(heading(l.t("This computer"), p))
            .child(
                row(p, true).child(row_text(l.t("Name in the app"), None, p)).child(
                    div()
                        .w(gpui::relative(0.5))
                        .child(Input::new(&self.controls.name).aria_label(l.t("Name in the app"))),
                ),
            )
            .child(
                row(p, false)
                    .child(row_text(
                        l.t("Language"),
                        Some(l.t("Of this window and the dialogs on this computer.")),
                        p,
                    ))
                    .child(picker(&self.controls.language, l.t("Language"), false)),
            )
            .when(model.prefs.advanced, |el| {
                el.child(fact(l.t("Network"), network.join(" · ")))
                    .child(fact(l.t("Settings file"), state.config_path.clone()))
            })
    }

    fn compression_settings(&self, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let (l, advanced, form) = (model.lang(), model.prefs.advanced, model.form.clone());
        let state = model.state.clone().unwrap_or_default();
        let choice = |title: String, control: &Picker, off: bool, hint: String| {
            row(p, false)
                .flex_col()
                .items_stretch()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(title.clone()))
                        .child(picker(control, title, off)),
                )
                .when(!hint.is_empty(), |el| el.child(small(hint, p)))
        };
        let delete_label = l.t("Delete originals after compressing");
        let wanted = if state.originals_wanted > 0 {
            let n = model.locale.num(state.originals_wanted);
            let size = model.locale.bytes(state.originals_wanted_bytes as f64);
            l.tv("Waiting for {n} originals ({size}) from the phones.", &[("n", &n), ("size", &size)])
        } else {
            l.t("Phones send the originals again for items whose original was deleted after compressing. The compressed copies stay.")
        };
        panel(p)
            .child(heading(l.t("Compression"), p))
            .child(
                row(p, true)
                    .child(row_text(
                        l.t("Compress photos"),
                        Some(l.t("A smaller copy of each JPEG, PNG and HEIC, next to the original.")),
                        p,
                    ))
                    .child(self.setting_switch("compress", l.t("Compress photos"), |s| &mut s.compress, p, cx)),
            )
            .when(advanced, |el| {
                el.child(choice(l.t("Photo format"), &self.controls.format, !form.compress, String::new())).child(
                    choice(
                        l.t("Photo quality"),
                        &self.controls.photo_level,
                        !form.compress,
                        hint_of(&state.photo_levels, &form.photo_level, false, l),
                    ),
                )
            })
            .child(
                row(p, false)
                    .child(row_text(
                        l.t("Compress videos"),
                        Some(l.t("An AV1 copy of each video (Name.av1.mp4), keeping HDR, Dolby Vision and sound.")),
                        p,
                    ))
                    .child(self.setting_switch(
                        "compress-videos",
                        l.t("Compress videos"),
                        |s| &mut s.compress_videos,
                        p,
                        cx,
                    )),
            )
            .when(!state.video_reason.is_empty(), |el| {
                el.child(row(p, false).child(small(l.t(&state.video_reason), p).text_color(p.warn)))
            })
            .when(advanced, |el| {
                el.child(choice(
                    l.t("Video quality"),
                    &self.controls.video_level,
                    !form.compress_videos,
                    hint_of(&state.video_levels, &form.video_level, true, l),
                ))
            })
            .child(
                row(p, false)
                    .child(row_text(
                        delete_label.clone(),
                        Some(l.t("Off: both files are kept so you can compare. On: each original is deleted once its copy is saved. Can't be undone.")),
                        p,
                    ))
                    .child(
                        Switch::new("remove-originals")
                            .checked(form.remove_originals)
                            .disabled(!form.compress && !form.compress_videos)
                            .color(p.danger)
                            .accessibility_label(delete_label)
                            .on_change(cx.listener(|this, on: &bool, window, cx| {
                                this.set_remove_originals(*on, window, cx)
                            })),
                    ),
            )
            .when(advanced, |el| {
                el.child(row(p, false).child(row_text(l.t("Get deleted originals back"), Some(wanted), p)).child(
                    button("restore-originals", l.t("Get them back")).on_click(cx.listener(|this, _, window, cx| {
                        let l = this.model.read(cx).lang();
                        this.confirm(
                            "Ask the phones to send the deleted originals again?\n\nOnly items still on a phone can come back. Make sure there's enough free space.",
                            l.t("Get them back"),
                            |m, cx| m.restore_originals(cx),
                            window,
                            cx,
                        );
                    })),
                ))
            })
            .child(row(p, false).child(small(self.compressed_so_far(cx), p)))
    }

    fn set_remove_originals(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !on {
            self.model.update(cx, |m, cx| m.edit(|s| s.remove_originals = false, cx));
            return;
        }
        let l = self.model.read(cx).lang();
        self.confirm(
            "Delete each original photo and video once its compressed copy is saved?\n\nThe originals can't be recovered afterwards.",
            l.t("Delete originals"),
            |m, cx| m.edit(|s| s.remove_originals = true, cx),
            window,
            cx,
        );
    }

    fn compressed_so_far(&self, cx: &App) -> String {
        let model = self.model.read(cx);
        let (l, locale) = (model.lang(), model.locale);
        let state = model.state.clone().unwrap_or_default();
        let c = &state.conversion;
        let count = |text: &str, n: i64| (n > 0).then(|| l.tv(text, &[("n", &locale.num(n))]));
        let converted = (c.converted > 0).then(|| {
            let size = locale.bytes(c.saved_bytes as f64);
            let done =
                l.tv("{n} compressed, {size} saved", &[("n", &locale.num(c.converted)), ("size", &size)]);
            let share = crate::format::percent(c.saved_bytes, c.src_bytes);
            if c.src_bytes > 0 { format!("{done} ({share}%)") } else { done }
        });
        let on = state.compress.compress || state.compress.compress_videos;
        let parts: Vec<String> = [
            converted,
            count("{n} to go", if on { c.remaining } else { 0 }),
            count("{n} originals deleted", c.removed),
            count("{n} originals always kept (their copy can't hold everything)", c.kept_full),
            count("{n} kept as they were (no space to gain)", c.not_smaller),
            count("{n} couldn't be read", c.failed),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() { l.t("Nothing compressed yet.") } else { parts.join(" · ") }
    }

    fn save_bar(&self, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let l = model.lang();
        let message = div().flex_1().min_w_0();
        let message = match &model.message {
            Some(m) if m.error => message.text_color(p.danger).child(l.t(&m.text)),
            Some(m) => message.text_color(p.muted).child(m.text.clone()),
            None if model.dirty => {
                message.font_weight(FontWeight::MEDIUM).child(l.t("You have unsaved changes"))
            }
            None => message.text_color(p.muted).child(l.t("All changes saved")),
        };
        panel(p)
            .flex_row()
            .items_center()
            .gap(px(12.))
            .px(px(14.))
            .py(px(10.))
            .child(
                Switch::new("advanced")
                    .checked(model.prefs.advanced)
                    .color(p.toggle)
                    .label(l.t("Advanced"))
                    .on_change(cx.listener(|this, on: &bool, _, cx| {
                        this.model.update(cx, |m, cx| m.set_advanced(*on, cx));
                    })),
            )
            .child(message)
            .child(
                primary_button("save", l.t("Save"))
                    .disabled(!model.dirty || model.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.model.update(cx, |m, cx| m.save(cx)))),
            )
    }

    /// The folder picked is saved at once.
    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let hint = model.lang().t("Choose a folder in the window that just opened…");
        let start = model.form.dest.clone();
        self.pick_folder(hint, start, cx, |m, folder, cx| {
            m.edit(|s| s.dest = folder, cx);
            m.save(cx);
        });
    }

    /// The system's folder dialog; `then` gets the folder picked, if one is. `hint` is shown
    /// meanwhile.
    fn pick_folder(
        &mut self,
        hint: String,
        start: String,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Model, String, &mut Context<Model>) + 'static,
    ) {
        let l = self.model.read(cx).lang();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(l.t("Choose where to save photos and videos").into()),
        });
        let model = self.model.clone();
        model.update(cx, |m, cx| m.say(hint, cx));
        cx.spawn(async move |_, cx| {
            let use_folder = |m: &mut Model, folder: Option<String>, cx: &mut Context<Model>| {
                m.message = None;
                if let Some(folder) = folder {
                    then(m, folder, cx);
                }
                cx.notify();
            };
            match picked.await {
                Ok(Ok(paths)) => {
                    let folder = paths.and_then(|p| p.into_iter().next());
                    let folder = folder.map(|p| p.to_string_lossy().into_owned());
                    model.update(cx, |m, cx| use_folder(m, folder, cx));
                }
                // No file chooser on this desktop (Linux without a portal): the server's.
                _ => model.update(cx, |m, cx| m.call(cx, move |c| c.pick_folder(&start), use_folder)),
            }
        })
        .detach();
    }
}

fn picker(picker: &Picker, label: String, off: bool) -> impl IntoElement {
    div().w(px(230.)).flex_none().child(Select::new(&picker.state).disabled(off).accessibility_label(label))
}
