//! Numbers, sizes, dates and durations as people read them.

use std::time::{SystemTime, UNIX_EPOCH};

use jiff::{Timestamp, tz::TimeZone};

use crate::i18n::Lang;

/// Separators and date order. The computer's region decides when it speaks the chosen
/// language ("es-MX" writes 1,234.5; "es-ES" writes 1234,5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Locale {
    pub lang: Lang,
    group: char,
    decimal: char,
    /// Spanish outside the Americas only groups from five digits up.
    group_from: usize,
    month_first: bool,
}

impl Locale {
    pub fn new(lang: Lang, system: &str) -> Self {
        let mut parts = system.split(['-', '_', '.', '@']);
        let same_language = Lang::from_tag(parts.next().unwrap_or_default()) == lang;
        let region = parts.find(|p| p.len() == 2 || p.len() == 3).unwrap_or_default().to_uppercase();
        let region = if same_language { region.as_str() } else { "" };
        match lang {
            Lang::En => Locale {
                lang,
                group: ',',
                decimal: '.',
                group_from: 4,
                month_first: matches!(region, "" | "US" | "PH"),
            },
            Lang::Es => {
                let point = matches!(
                    region,
                    "MX" | "US" | "PR" | "GT" | "HN" | "NI" | "SV" | "PA" | "DO" | "PE" | "CU" | "419"
                );
                Locale {
                    lang,
                    group: if point { ',' } else { '.' },
                    decimal: if point { '.' } else { ',' },
                    group_from: if point { 4 } else { 5 },
                    month_first: matches!(region, "US" | "PR"),
                }
            }
        }
    }

    pub fn system(lang: Lang) -> Self {
        Self::new(lang, &sys_locale::get_locale().unwrap_or_default())
    }

    pub fn num(&self, n: i64) -> String {
        let digits = n.unsigned_abs().to_string();
        let mut out = String::new();
        if n < 0 {
            out.push('-');
        }
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && digits.len() >= self.group_from && (digits.len() - i).is_multiple_of(3) {
                out.push(self.group);
            }
            out.push(c);
        }
        out
    }

    pub fn bytes(&self, n: f64) -> String {
        const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
        let (mut n, mut unit) = (n, 0);
        while n >= 1000.0 && unit < UNITS.len() - 1 {
            n /= 1000.0;
            unit += 1;
        }
        let number = if n < 10.0 && unit > 0 {
            format!("{n:.1}").replace('.', &self.decimal.to_string())
        } else {
            self.num(n.round() as i64)
        };
        format!("{number} {}", UNITS[unit])
    }

    /// "5 min ago", "yesterday"… or the date once it's a month old.
    pub fn ago(&self, unix: i64) -> String {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        self.ago_from(unix, now)
    }

    fn ago_from(&self, unix: i64, now: i64) -> String {
        let l = self.lang;
        if unix == 0 {
            return l.t("never");
        }
        let secs = (now - unix) as f64;
        let n = |per: f64| (secs / per).round() as i64;
        if secs < 60.0 {
            l.t("just now")
        } else if secs < 3600.0 {
            l.tv("{n} min ago", &[("n", &n(60.0).to_string())])
        } else if secs < 86400.0 {
            l.tv("{n} h ago", &[("n", &n(3600.0).to_string())])
        } else if n(86400.0) == 1 {
            l.t("yesterday")
        } else if n(86400.0) < 30 {
            l.tv("{n} days ago", &[("n", &n(86400.0).to_string())])
        } else {
            let Ok(at) = Timestamp::from_second(unix) else { return l.t("never") };
            let d = at.to_zoned(TimeZone::system()).date();
            let (a, b) = if self.month_first { (d.month(), d.day()) } else { (d.day(), d.month()) };
            format!("{a}/{b}/{}", d.year())
        }
    }

    /// "about 3 h 20 min left": rough on purpose.
    pub fn eta(&self, secs: i64) -> String {
        let l = self.lang;
        if secs < 60 {
            return l.t("less than a minute left");
        }
        let m = (secs as f64 / 60.0).round() as i64;
        if m < 60 {
            return l.tv("about {m} min left", &[("m", &m.to_string())]);
        }
        let h = m / 60;
        if h >= 24 {
            let d = ((h as f64) / 24.0).round() as i64;
            let days = d.to_string();
            return if d == 1 {
                l.tv("about {d} day left", &[("d", &days)])
            } else {
                l.tv("about {d} days left", &[("d", &days)])
            };
        }
        let hours = |h: i64| l.tv("about {h} h left", &[("h", &h.to_string())]);
        if h >= 10 {
            return hours((m as f64 / 60.0).round() as i64);
        }
        match ((m % 60) as f64 / 10.0).round() as i64 * 10 {
            0 => hours(h),
            60 => hours(h + 1),
            r => l.tv("about {h} h {r} min left", &[("h", &h.to_string()), ("r", &r.to_string())]),
        }
    }
}

/// a as a whole percentage of b.
pub fn percent(a: i64, b: i64) -> i64 {
    if b == 0 { 0 } else { (100.0 * a as f64 / b as f64).round() as i64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> Locale {
        Locale::new(Lang::En, "en-US")
    }

    #[test]
    fn numbers_follow_the_region() {
        assert_eq!(en().num(1234567), "1,234,567");
        assert_eq!(en().num(-999), "-999");
        assert_eq!(Locale::new(Lang::Es, "es-MX").num(1234), "1,234");
        assert_eq!(Locale::new(Lang::Es, "es-ES").num(1234), "1234");
        assert_eq!(Locale::new(Lang::Es, "es_ES.UTF-8").num(12345), "12.345");
        // Spanish chosen on a computer in English: the region isn't used.
        assert_eq!(Locale::new(Lang::Es, "en-US").num(12345), "12.345");
    }

    #[test]
    fn sizes() {
        assert_eq!(en().bytes(0.0), "0 B");
        assert_eq!(en().bytes(1500.0), "1.5 KB");
        assert_eq!(en().bytes(48_300_000_000.0), "48 GB");
        assert_eq!(en().bytes(5e15), "5,000 TB");
        assert_eq!(Locale::new(Lang::Es, "es-ES").bytes(1_500_000.0), "1,5 MB");
    }

    #[test]
    fn times() {
        let now = 1_700_000_000;
        assert_eq!(en().ago_from(0, now), "never");
        assert_eq!(en().ago_from(now - 5, now), "just now");
        assert_eq!(en().ago_from(now - 300, now), "5 min ago");
        assert_eq!(en().ago_from(now - 90000, now), "yesterday");
        assert_eq!(en().ago_from(now - 5 * 86400, now), "5 days ago");
        assert!(en().ago_from(now - 90 * 86400, now).ends_with("/2023"));
    }

    #[test]
    fn time_left() {
        assert_eq!(en().eta(30), "less than a minute left");
        assert_eq!(en().eta(20 * 60), "about 20 min left");
        assert_eq!(en().eta(2 * 3600 + 58 * 60), "about 3 h left");
        assert_eq!(en().eta(3 * 3600 + 22 * 60), "about 3 h 20 min left");
        assert_eq!(en().eta(30 * 3600), "about 1 day left");
        assert_eq!(en().eta(72 * 3600), "about 3 days left");
    }
}
