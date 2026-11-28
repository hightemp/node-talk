//! Rust-side strings (tray, notifications) from the same catalogs as the
//! UI (`ui/messages/*.json`, embedded at compile time), FR-L5.

use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

const DEFAULT: &str = "en";
const CATALOGS: [(&str, &str); 2] = [
    ("en", include_str!("../../ui/messages/en.json")),
    ("ru", include_str!("../../ui/messages/ru.json")),
];

fn catalogs() -> &'static HashMap<&'static str, Map<String, Value>> {
    static CELL: OnceLock<HashMap<&'static str, Map<String, Value>>> = OnceLock::new();
    CELL.get_or_init(|| {
        CATALOGS
            .iter()
            .map(|(code, json)| {
                (
                    *code,
                    serde_json::from_str(json).expect("valid message catalog"),
                )
            })
            .collect()
    })
}

pub fn supported() -> Vec<&'static str> {
    CATALOGS.iter().map(|(c, _)| *c).collect()
}

/// Same rules as the UI: explicit supported code, or `system` matched by
/// language, otherwise English.
pub fn resolve(preference: Option<&str>, system: Option<&str>) -> &'static str {
    let find = |code: &str| supported().into_iter().find(|c| *c == code);
    match preference {
        Some("system") => system
            .and_then(|s| s.split(['-', '_']).next())
            .map(str::to_ascii_lowercase)
            .and_then(|base| find(&base))
            .unwrap_or(DEFAULT),
        Some(code) => find(code).unwrap_or(DEFAULT),
        None => DEFAULT,
    }
}

#[cfg_attr(test, allow(dead_code))]
pub fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// CLDR plural category for integer `n` (en, ru; others use `other`).
pub fn plural_category(locale: &str, n: u64) -> &'static str {
    match locale {
        "en" => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
        "ru" => {
            let (m10, m100) = (n % 10, n % 100);
            if m10 == 1 && m100 != 11 {
                "one"
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                "few"
            } else {
                "many"
            }
        }
        _ => "other",
    }
}

fn lookup(locale: &str, key: &str) -> Option<(&'static str, &'static Value)> {
    catalogs()
        .get_key_value(locale)
        .and_then(|(code, cat)| cat.get(key).map(|v| (*code, v)))
        .or_else(|| {
            catalogs()
                .get_key_value(DEFAULT)
                .and_then(|(code, cat)| cat.get(key).map(|v| (*code, v)))
        })
}

/// Translates `key`; `{name}` placeholders come from `params`, plural
/// messages pick their form from the `count` parameter.
pub fn tr(locale: &str, key: &str, params: &[(&str, String)]) -> String {
    let Some((found_in, value)) = lookup(locale, key) else {
        return key.to_owned();
    };
    let template = match value {
        Value::String(s) => s.as_str(),
        Value::Object(forms) => {
            let count = params
                .iter()
                .find(|(k, _)| *k == "count")
                .and_then(|(_, v)| v.parse().ok())
                .unwrap_or(0);
            let form = plural_category(found_in, count);
            forms
                .get(form)
                .or_else(|| forms.get("other"))
                .and_then(Value::as_str)
                .unwrap_or("")
        }
        _ => "",
    };
    params.iter().fold(template.to_owned(), |acc, (k, v)| {
        acc.replace(&format!("{{{k}}}"), v)
    })
}

/// UI locale from the saved preference (`i18n.language`).
#[cfg(not(test))]
pub async fn locale(state: &crate::state::AppState) -> &'static str {
    let pref = state.node.setting("i18n.language").await.ok().flatten();
    resolve(pref.as_deref(), system_locale().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_and_english_plurals() {
        let ru: Vec<_> = [1, 2, 5, 11, 21, 22, 25, 111]
            .iter()
            .map(|n| plural_category("ru", *n))
            .collect();
        assert_eq!(
            ru,
            ["one", "few", "many", "many", "one", "few", "many", "many"]
        );
        assert_eq!(plural_category("en", 1), "one");
        assert_eq!(plural_category("en", 0), "other");
    }

    #[test]
    fn translates_with_params_plurals_and_fallback() {
        assert_eq!(tr("ru", "tray.quit", &[]), "Выход");
        assert_eq!(
            tr("en", "notify.wants_to_connect", &[("name", "Bob".into())]),
            "Bob wants to connect"
        );
        assert_eq!(
            tr("ru", "tray.tooltip_unread", &[("count", "3".into())]),
            "NodeTalk — 3 непрочитанных"
        );
        assert_eq!(
            tr("de", "tray.quit", &[]),
            "Quit",
            "unknown locale falls back to English"
        );
        assert_eq!(tr("en", "no.such.key", &[]), "no.such.key");
    }

    #[test]
    fn resolves_preferences() {
        assert_eq!(resolve(Some("ru"), Some("en-US")), "ru");
        assert_eq!(resolve(Some("system"), Some("ru_RU.UTF-8")), "ru");
        assert_eq!(resolve(Some("system"), Some("de-DE")), "en");
        assert_eq!(
            resolve(None, Some("ru-RU")),
            "en",
            "English by default (FR-L1)"
        );
        assert_eq!(resolve(Some("fr"), None), "en");
    }
}
