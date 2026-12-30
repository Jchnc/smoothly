//! The two languages of the interface. Both texts stand side by side where they are used.
use smoothly_core::settings::Language;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set(l: Language) {
    ENGLISH.store(l == Language::En, Relaxed);
}
/// The Spanish or the English text.
pub fn t<T>(es: T, en: T) -> T {
    if ENGLISH.load(Relaxed) {
        en
    } else {
        es
    }
}

const MONTHS: [(&str, &str); 12] = [
    ("Enero", "January"),
    ("Febrero", "February"),
    ("Marzo", "March"),
    ("Abril", "April"),
    ("Mayo", "May"),
    ("Junio", "June"),
    ("Julio", "July"),
    ("Agosto", "August"),
    ("Septiembre", "September"),
    ("Octubre", "October"),
    ("Noviembre", "November"),
    ("Diciembre", "December"),
];
const DAYS: [(&str, &str); 7] = [("lunes", "Monday"), ("martes", "Tuesday"), ("miércoles", "Wednesday"), ("jueves", "Thursday"), ("viernes", "Friday"), ("sábado", "Saturday"), ("domingo", "Sunday")];

/// 1–12.
pub fn month(m: u8) -> &'static str {
    let (es, en) = MONTHS[(m as usize + 11) % 12];
    t(es, en)
}
/// 0 is Monday.
pub fn day(w: usize) -> &'static str {
    let (es, en) = DAYS[w % 7];
    t(es, en)
}
/// The first letters of a day, whole signs only.
pub fn day_short(w: usize, letters: usize) -> &'static str {
    let d = day(w);
    d.char_indices().nth(letters).map_or(d, |(i, _)| &d[..i])
}
/// `840 KB`, `12,4 MB`, `1,2 GB`.
pub fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    let s = match mb {
        m if m < 1.0 => format!("{:.0} KB", (m * 1000.0).max(1.0)),
        m if m < 100.0 => format!("{m:.1} MB"),
        m if m < 1000.0 => format!("{m:.0} MB"),
        m => format!("{:.1} GB", m / 1000.0),
    };
    t(s.replace('.', ","), s.clone())
}
/// `2 h 10 min`, `45 min`; less than a minute counts as one.
pub fn span(secs: i64) -> String {
    let m = ((secs + 59) / 60).max(1);
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, _) if h >= 48 => t(format!("{} días", h / 24), format!("{} days", h / 24)),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}
/// `3:07`.
pub fn clock(secs: i64) -> String {
    let s = secs.max(0);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
/// The time of day.
pub fn time(minute: i64, h24: bool) -> String {
    let (h, m) = (minute / 60 % 24, minute % 60);
    if h24 {
        format!("{h}:{m:02}")
    } else {
        format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times_read_well() {
        assert_eq!([0, 59, 60, 7800, 3600].map(span), ["1 min", "1 min", "1 min", "2 h 10 min", "1 h"]);
        assert_eq!([0, 65, 3725].map(clock), ["0:00", "1:05", "1:02:05"]);
        assert_eq!([(0, false), (725, false), (725, true), (785, false)].map(|(m, h)| time(m, h)), ["12:00 am", "12:05 pm", "12:05", "1:05 pm"]);
        assert_eq!((day_short(2, 3), day_short(5, 2)), ("mié", "sá"));
    }
}
