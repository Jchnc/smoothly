//! An island that shows what a file or a program of the user's says, as JSON:
//! `{"text": "3 open", "detail": "Tickets", "value": 0.4, "hot": false, "open": "https://…"}`. Only `text` is needed.
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Custom {
    pub text: String,
    pub detail: String,
    /// How full a small gauge beside it is.
    pub value: Option<f32>,
    /// Worth a look.
    pub hot: bool,
    /// Where a click leads.
    pub open: String,
}
/// Longer texts would push everything else off the bar.
const MOST: usize = 24;

pub fn parse(text: &str) -> Option<Custom> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).ok()?;
    let word = |k: &str| match &v[k] {
        Value::String(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    let short = |s: String| if s.chars().count() > MOST { s.chars().take(MOST - 1).chain(['…']).collect() } else { s };
    let c =
        Custom { text: short(word("text")), detail: short(word("detail")), value: v["value"].as_f64().map(|v| v.clamp(0.0, 1.0) as f32), hot: v["hot"].as_bool().unwrap_or(false), open: word("open") };
    (!c.text.is_empty()).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_takes_what_it_understands() {
        let c = parse(r#"{"text": 12, "detail": "a  b", "value": 7, "hot": "yes"}"#).unwrap();
        assert_eq!(c, Custom { text: "12".into(), detail: "a b".into(), value: Some(1.0), hot: false, open: String::new() });
        assert_eq!(parse(&format!(r#"{{"text": "{}"}}"#, "ñ".repeat(99))).unwrap().text.chars().count(), MOST);
    }
    #[test]
    fn rubbish_is_nothing() {
        for bad in ["", "[]", "7", "{", r#"{"text": ""}"#, r#"{"text": {}}"#, "\u{0}"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
