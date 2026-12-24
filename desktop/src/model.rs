//! What the window shows and does, independent of whether a window is open.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{AppContext as _, Context, Image, ImageFormat, Task};

use crate::api::{Client, Settings, State};
use crate::format::Locale;
use crate::i18n::Lang;
use crate::prefs::Prefs;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    /// Waiting for the server to say where it answers.
    Starting,
    /// It couldn't start, or it stopped: why.
    Stopped(String),
    Running,
}

/// The line next to the Save button, when it isn't just "all saved" or "unsaved changes".
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub text: String,
    pub error: bool,
}

pub struct Model {
    pub phase: Phase,
    pub locale: Locale,
    pub prefs: Prefs,
    pub client: Option<Client>,
    /// The last answer; it stays while the server can't be reached.
    pub state: Option<Arc<State>>,
    pub online: bool,
    /// The settings as shown: the server's, until something is changed.
    pub form: Settings,
    pub dirty: bool,
    pub saving: bool,
    pub message: Option<Message>,
    pub qr: Option<Arc<Image>>,
    /// The pairing link and theme `qr` is for.
    qr_for: Option<(String, bool)>,
    speeds: HashMap<String, Speed>,
    refreshing: Option<Task<()>>,
}

#[derive(Default)]
struct Speed {
    bytes: i64,
    at: Option<Instant>,
    per_second: f64,
}

impl Model {
    pub fn new(prefs: Prefs) -> Self {
        Model {
            phase: Phase::Starting,
            locale: Locale::system(Lang::at_startup()),
            prefs,
            client: None,
            state: None,
            online: false,
            form: Settings::default(),
            dirty: false,
            saving: false,
            message: None,
            qr: None,
            qr_for: None,
            speeds: HashMap::new(),
            refreshing: None,
        }
    }

    pub fn lang(&self) -> Lang {
        self.locale.lang
    }

    pub fn starting(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Starting;
        self.client = None;
        cx.notify();
    }

    pub fn ready(&mut self, url: &str, cx: &mut Context<Self>) {
        self.client = Some(Client::new(url));
        self.refresh(cx);
    }

    pub fn stopped(&mut self, why: String, cx: &mut Context<Self>) {
        self.phase = Phase::Stopped(why);
        self.client = None;
        self.online = false;
        self.refreshing = None;
        cx.notify();
    }

    /// Asks the server for its state, unless an answer is already on its way.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone().filter(|_| self.refreshing.is_none()) else { return };
        self.refreshing = Some(cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { client.state() }).await;
            let _ = this.update(cx, |this, cx| {
                this.refreshing = None;
                match result {
                    Ok(state) => this.received(state, cx),
                    Err(_) => this.online = false,
                }
                cx.notify();
            });
        }));
    }

    fn received(&mut self, state: State, cx: &mut Context<Self>) {
        self.online = true;
        self.phase = Phase::Running;
        if !state.language.is_empty() {
            let lang = Lang::from_tag(&state.language);
            if lang != self.lang() {
                self.locale = Locale::system(lang);
                self.message = None; // it's in the other language
            }
        }
        self.measure_speeds(&state);
        if !self.dirty && !self.saving {
            self.form = Settings::from(&state);
        } else if self.state.as_ref().is_some_and(|before| self.form.dest == before.dest) {
            // The folder changes by itself when its drive comes or goes: saving something
            // else mustn't bring back the one from before.
            self.form.dest = state.dest.clone();
        }
        self.state = Some(Arc::new(state));
        self.load_qr(cx);
    }

    fn measure_speeds(&mut self, state: &State) {
        let now = Instant::now();
        for d in &state.devices {
            let s = self.speeds.entry(d.id.clone()).or_default();
            if d.state != "uploading" {
                s.per_second = 0.0;
            } else if let Some(at) = s.at
                && d.session_bytes > s.bytes
            {
                let elapsed = now.duration_since(at).as_secs_f64();
                s.per_second = (d.session_bytes - s.bytes) as f64 / elapsed.max(0.001);
            }
            s.bytes = d.session_bytes;
            s.at = Some(now);
        }
    }

    /// How fast a phone is sending, in bytes per second (0: not known).
    pub fn speed(&self, device: &str) -> f64 {
        self.speeds.get(device).map_or(0.0, |s| s.per_second)
    }

    fn load_qr(&mut self, cx: &mut Context<Self>) {
        let (Some(state), Some(client)) = (&self.state, self.client.clone()) else { return };
        let wanted = (state.pair_url.clone(), self.prefs.dark);
        if self.qr_for.as_ref() == Some(&wanted) {
            return;
        }
        self.qr_for = Some(wanted.clone());
        cx.spawn(async move |this, cx| {
            let dark = wanted.1;
            let png = cx.background_spawn(async move { client.qr(dark) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.qr_for.as_ref() != Some(&wanted) {
                    return; // the code or the theme changed meanwhile
                }
                match png {
                    Ok(png) => this.qr = Some(Arc::new(Image::from_bytes(ImageFormat::Png, png))),
                    Err(_) => this.qr_for = None, // tried again at the next refresh
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.prefs.dark = dark;
        self.prefs.save();
        self.load_qr(cx);
        cx.notify();
    }

    pub fn set_advanced(&mut self, advanced: bool, cx: &mut Context<Self>) {
        self.prefs.advanced = advanced;
        self.prefs.save();
        cx.notify();
    }

    /// Changes the settings shown; they're sent with `save`.
    pub fn edit(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let before = self.form.clone();
        change(&mut self.form);
        if self.form != before {
            self.dirty = true;
            self.message = None;
            cx.notify();
        }
    }

    pub fn say(&mut self, text: String, cx: &mut Context<Self>) {
        self.message = Some(Message { text, error: false });
        cx.notify();
    }

    pub fn fail(&mut self, text: String, cx: &mut Context<Self>) {
        self.message = Some(Message { text, error: true });
        cx.notify();
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone().filter(|_| !self.saving) else { return };
        let sent = self.form.clone();
        self.saving = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let settings = sent.clone();
            let result = cx.background_spawn(async move { client.save(&settings) }).await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(()) => {
                        this.dirty = this.form != sent; // changed again while saving
                        let saved = this.lang().t("Saved.");
                        this.message = (!this.dirty).then_some(Message { text: saved, error: false });
                        // One already on its way may have the settings from before.
                        this.refreshing = None;
                        this.refresh(cx);
                        cx.notify();
                    }
                    Err(e) => this.fail(e, cx),
                }
            });
        })
        .detach();
    }

    /// Runs a call to the server in the background, then `done` with its answer. Errors
    /// go to the message line.
    pub fn call<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        call: impl FnOnce(Client) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let Some(client) = self.client.clone() else { return };
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { call(client) }).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(answer) => done(this, answer, cx),
                    Err(e) => this.fail(e, cx),
                }
                this.refreshing = None;
                this.refresh(cx);
            });
        })
        .detach();
    }

    pub fn act(&mut self, action: &'static str, cx: &mut Context<Self>) {
        self.call(cx, move |c| c.act(action), |_, _, _| {});
    }

    pub fn decide_pair(&mut self, id: String, approve: bool, cx: &mut Context<Self>) {
        if let Some(state) = &mut self.state {
            // Gone from the window at once; the next refresh confirms it.
            Arc::make_mut(state).pair_requests.retain(|r| r.id != id);
            cx.notify();
        }
        self.call(cx, move |c| c.decide_pair(&id, approve), |_, _, _| {});
    }

    /// Makes a phone save to a folder of its own, or to the default one (`dest` empty).
    pub fn set_device_folder(&mut self, id: String, name: String, dest: String, cx: &mut Context<Self>) {
        let own = !dest.is_empty();
        self.call(
            cx,
            move |c| c.set_device_folder(&id, &dest),
            move |this, _, cx| {
                let (l, name) = (this.lang(), [("name", name.as_str())]);
                let text = if own {
                    l.tv(
                        "{name} now saves to its own folder. It will check again what's backed up there.",
                        &name,
                    )
                } else {
                    l.tv("{name} now saves to the default folder.", &name)
                };
                this.say(text, cx);
            },
        );
    }

    pub fn restore_originals(&mut self, cx: &mut Context<Self>) {
        self.call(
            cx,
            |c| c.restore_originals(),
            |this, r, cx| {
                let (n, size) = (this.locale.num(r.count), this.locale.bytes(r.bytes as f64));
                let text = this.lang().tv(
                    "{n} originals ({size}) will come back as the phones back up.",
                    &[("n", &n), ("size", &size)],
                );
                this.say(text, cx);
            },
        );
    }
}
