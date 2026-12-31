//! Interface text.
//!
//! Every string the user sees lives in `locales/<code>.toml`. Nested tables
//! are flattened into dotted keys, so
//!
//! ```toml
//! [sidebar]
//! albums = "Albums"
//! ```
//!
//! is looked up as `t("sidebar.albums")`. Placeholders use `{name}`.
//! Counted strings are tables with `one` and `other` entries and are read
//! with [`tn`].
//!
//! English ships inside the binary as a fallback, so a missing key in another
//! language shows English text instead of the raw key.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

const EMBEDDED_EN: &str = include_str!("../locales/en.toml");

pub struct Locale {
    pub code: String,
    pub name: String,
    strings: HashMap<String, String>,
}

struct State {
    active: Locale,
    fallback: Locale,
}

static STATE: OnceLock<RwLock<State>> = OnceLock::new();

fn parse(code: &str, src: &str) -> Result<Locale, String> {
    let value: toml::Table = src.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let mut strings = HashMap::new();
    flatten("", &toml::Value::Table(value), &mut strings);
    let name = strings
        .get("meta.name")
        .cloned()
        .unwrap_or_else(|| code.to_string());
    Ok(Locale {
        code: code.to_string(),
        name,
        strings,
    })
}

fn flatten(prefix: &str, v: &toml::Value, out: &mut HashMap<String, String>) {
    match v {
        toml::Value::Table(t) => {
            for (k, v) in t {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&key, v, out);
            }
        }
        toml::Value::String(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        other => {
            out.insert(prefix.to_string(), other.to_string());
        }
    }
}

fn load_from_disk(code: &str) -> Option<Locale> {
    for dir in crate::paths::resource_dirs("locales") {
        let file = dir.join(format!("{code}.toml"));
        if let Ok(src) = std::fs::read_to_string(&file) {
            match parse(code, &src) {
                Ok(l) => return Some(l),
                Err(e) => log::warn!("Could not read {}: {e}", file.display()),
            }
        }
    }
    None
}

/// Load a language by code (file name without `.toml`). Falls back to English.
pub fn init(code: &str) {
    let fallback = load_from_disk("en")
        .unwrap_or_else(|| parse("en", EMBEDDED_EN).expect("embedded en.toml is valid"));
    let active = if code == "en" {
        load_from_disk("en").unwrap_or_else(|| parse("en", EMBEDDED_EN).unwrap())
    } else {
        load_from_disk(code).unwrap_or_else(|| parse("en", EMBEDDED_EN).unwrap())
    };
    let state = State { active, fallback };
    match STATE.get() {
        Some(lock) => *lock.write().unwrap() = state,
        None => {
            let _ = STATE.set(RwLock::new(state));
        }
    }
}

/// Languages found in the `locales` folders: (code, display name).
pub fn available() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for dir in crate::paths::resource_dirs("locales") {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("toml") {
                continue;
            }
            let Some(code) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if found.iter().any(|(c, _)| c == code) {
                continue;
            }
            if let Ok(src) = std::fs::read_to_string(&p) {
                if let Ok(l) = parse(code, &src) {
                    found.push((l.code, l.name));
                }
            }
        }
    }
    if !found.iter().any(|(c, _)| c == "en") {
        found.push(("en".into(), "English".into()));
    }
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found
}

/// Set when the phone layout is used.
static PHONE: AtomicBool = AtomicBool::new(false);

/// Prefers `[phone.*]` text, for wording that differs on a touch screen: a
/// key `playlist.empty` is first looked up as `phone.playlist.empty`.
pub fn use_phone_text(on: bool) {
    PHONE.store(on, Ordering::Relaxed);
}

fn lookup(key: &str) -> Option<String> {
    let state = STATE.get()?.read().ok()?;
    let find = |l: &Locale| {
        let phone = PHONE.load(Ordering::Relaxed);
        phone
            .then(|| l.strings.get(&format!("phone.{key}")))
            .flatten()
            .or_else(|| l.strings.get(key))
            .cloned()
    };
    find(&state.active).or_else(|| find(&state.fallback))
}

/// Text for `key`. Shows the key itself if it is missing everywhere, so gaps
/// are easy to spot.
pub fn t(key: &str) -> String {
    lookup(key).unwrap_or_else(|| key.to_string())
}

/// Text for `key` with `{name}` placeholders filled in.
pub fn tf(key: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut s = t(key);
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), &value.to_string());
    }
    s
}

/// Counted text: reads `key.one` when `n == 1`, otherwise `key.other`.
/// `{count}` is replaced with `n`.
pub fn tn(key: &str, n: u64) -> String {
    let form = if n == 1 { "one" } else { "other" };
    let s = lookup(&format!("{key}.{form}"))
        .or_else(|| lookup(&format!("{key}.other")))
        .unwrap_or_else(|| key.to_string());
    s.replace("{count}", &n.to_string())
}

/// Raw lookup without the fallback-to-key behaviour (used by plugins).
pub fn try_t(key: &str) -> Option<String> {
    lookup(key)
}
