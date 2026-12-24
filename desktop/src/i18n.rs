//! The app's texts. The code is written in English; assets/es.json has the Spanish ones,
//! keyed by the English text, with {name} placeholders. To add a language: a table here
//! and the server's own messages (server/i18n.go, ui.html).

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::paths;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Es,
}

static ES: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/es.json")).expect("es.json"));

/// A server text with parts that vary (a path, an error).
static DEST_WARNING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Can't use (.+): (.+)\. Saving to (.+) until it's available again\.$").unwrap()
});

impl Lang {
    /// "es-MX", "es_ES.UTF-8"… → Es; anything else is English.
    pub fn from_tag(tag: &str) -> Self {
        if tag.to_lowercase().starts_with("es") { Lang::Es } else { Lang::En }
    }

    /// Before the server answers: the language chosen in the settings, else the computer's.
    pub fn at_startup() -> Self {
        let chosen = std::fs::read_to_string(paths::server_config())
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("language")?.as_str().map(String::from))
            .filter(|l| !l.is_empty());
        Self::from_tag(&chosen.or_else(sys_locale::get_locale).unwrap_or_default())
    }

    pub fn name(code: &str) -> &str {
        match code {
            "en" => "English",
            "es" => "Español",
            other => other,
        }
    }

    pub fn t(self, text: &str) -> String {
        if self == Lang::En {
            return text.to_string();
        }
        if let Some(translated) = ES.get(text) {
            return translated.clone();
        }
        if let Some(c) = DEST_WARNING.captures(text) {
            return format!(
                "No se puede usar {}: {}. Guardando en {} hasta que vuelva a estar disponible.",
                &c[1], &c[2], &c[3]
            );
        }
        text.to_string()
    }

    /// `t` with its {placeholders} filled in.
    pub fn tv(self, text: &str, vars: &[(&str, &str)]) -> String {
        fill(&self.t(text), vars)
    }
}

/// Replaces each {key} once, left to right, so a value containing braces is left alone.
fn fill(text: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let var = rest.find('}').and_then(|close| {
            let key = &rest[1..close];
            vars.iter().find(|(k, _)| *k == key).map(|(_, v)| (close, *v))
        });
        match var {
            Some((close, value)) => {
                out.push_str(value);
                rest = &rest[close + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders() {
        assert_eq!(Lang::En.tv("{a} of {b}", &[("a", "{b}"), ("b", "2")]), "{b} of 2");
        assert_eq!(Lang::Es.tv("{a} of {b}", &[("a", "1"), ("b", "2")]), "1 de 2");
        assert_eq!(Lang::En.tv("{x} left", &[]), "{x} left");
    }

    #[test]
    fn warning_with_a_path() {
        let text = r"Can't use E:\Fotos: not found. Saving to C:\Fotos until it's available again.";
        assert_eq!(
            Lang::Es.t(text),
            r"No se puede usar E:\Fotos: not found. Guardando en C:\Fotos hasta que vuelva a estar disponible."
        );
    }

    #[test]
    fn language_tags() {
        assert_eq!(Lang::from_tag("es-MX"), Lang::Es);
        assert_eq!(Lang::from_tag("en_US.UTF-8"), Lang::En);
        assert_eq!(Lang::from_tag(""), Lang::En);
    }

    /// Every text the interface asks for has its translation.
    #[test]
    fn everything_is_translated() {
        let sources = [
            include_str!("main.rs"),
            include_str!("tray.rs"),
            include_str!("format.rs"),
            include_str!("model.rs"),
            include_str!("pairing.rs"),
            include_str!("ui/mod.rs"),
            include_str!("ui/overview.rs"),
            include_str!("ui/settings.rs"),
            include_str!("ui/logs.rs"),
        ];
        let call = Regex::new(r#"\b(?:tv?|count|confirm)\(\s*"((?:[^"\\]|\\.)*)""#).unwrap();
        let mut seen = 0;
        for source in sources {
            for c in call.captures_iter(source) {
                let text: String = serde_json::from_str(&format!("\"{}\"", &c[1])).unwrap();
                assert!(ES.contains_key(&text), "not in es.json: {text}");
                seen += 1;
            }
        }
        assert!(seen > 80, "only {seen} texts found: is the pattern still right?");
    }
}
