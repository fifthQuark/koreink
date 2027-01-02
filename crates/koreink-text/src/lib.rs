// SPDX-License-Identifier: MIT OR Apache-2.0
//! Kore Ink's text for people (docs/15).
//!
//! Messages come from Fluent files, `locales/<language>/koreink.ftl`. Adding a language means adding
//! a file. Lookups fall back from the exact language to the general one to English, such as
//! `pt-BR`, `pt`, `en`, so a missing message shows English and never an id.
//!
//! Development builds also offer two made-up test languages generated from English:
//! `en-XA` (accented and about 40% longer) and `ar-XB` (English shown mirrored, right to left).
#![forbid(unsafe_code)]

pub mod problems;
mod pseudo;

use std::path::{Path, PathBuf};

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use unic_langid::{CharacterDirection, LanguageIdentifier, langid};

#[doc(hidden)]
pub use fluent_bundle as __fluent;

/// English, built into every program so that text never goes missing.
const ENGLISH: &str = include_str!("../../../locales/en/koreink.ftl");

/// The name of every message file.
pub const FILE_NAME: &str = "koreink.ftl";

/// Writing direction of the interface language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left. Layout must mirror (docs/15).
    Rtl,
}

/// The made-up test languages (docs/15).
pub const TEST_LANGUAGES: [&str; 2] = ["en-XA", "ar-XB"];

/// Translated text in one interface language, with its fallbacks.
pub struct Text {
    /// Most specific first. English is always last.
    bundles: Vec<FluentBundle<FluentResource>>,
    language: LanguageIdentifier,
    direction: Direction,
    problems: Vec<String>,
}

impl std::fmt::Debug for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Text")
            .field("language", &self.language)
            .field("direction", &self.direction)
            .field("bundles", &self.bundles.len())
            .finish()
    }
}

impl Text {
    /// Text in the language the environment asks for (`LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`),
    /// read from the standard folders.
    pub fn from_env() -> Text {
        let requested = requested_from_env(|name| std::env::var(name).ok());
        Text::new(&requested, &locale_dirs())
    }

    /// English only.
    pub fn english() -> Text {
        Text::new(&[], &[])
    }

    /// Text for the first of `requested` that has messages, looking for files in `dirs`.
    pub fn new(requested: &[LanguageIdentifier], dirs: &[PathBuf]) -> Text {
        let mut problems = Vec::new();
        let mut bundles = Vec::new();
        let mut language = None;
        for tag in fallback_chain(requested) {
            if tag == langid!("en") {
                break;
            }
            let bundle = if cfg!(debug_assertions) && pseudo::is_test_language(&tag) {
                Some(english_bundle(
                    tag.clone(),
                    pseudo::transform_for(&tag),
                    &mut problems,
                ))
            } else {
                load_bundle(&tag, dirs, &mut problems)
            };
            if let Some(bundle) = bundle {
                language.get_or_insert_with(|| tag.clone());
                bundles.push(bundle);
            }
        }
        bundles.push(english_bundle(langid!("en"), None, &mut problems));
        let language = language.unwrap_or_else(|| langid!("en"));
        let direction = match language.character_direction() {
            CharacterDirection::RTL => Direction::Rtl,
            _ => Direction::Ltr,
        };
        Text {
            bundles,
            language,
            direction,
            problems,
        }
    }

    /// The message `id`, with `args` filled in. Falls back through the chain to English.
    /// Inserted values are wrapped in Unicode isolation marks, so mixed scripts show correctly.
    pub fn get(&self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        for bundle in &self.bundles {
            let Some(pattern) = bundle.get_message(id).and_then(|m| m.value()) else {
                continue;
            };
            let mut errors = Vec::new();
            return bundle
                .format_pattern(pattern, args, &mut errors)
                .into_owned();
        }
        // Unreachable when `cargo xtask check` passes: every id used in code exists in English.
        id.to_owned()
    }

    /// The interface language actually used.
    pub fn language(&self) -> &LanguageIdentifier {
        &self.language
    }

    /// Writing direction of the interface language.
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Message files that could not be read or contained errors, for the log.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }
}

/// Look up a message: `tr!(text, "id")` or `tr!(text, "id", name = value, ...)`.
///
/// Message ids must be string literals, so `cargo xtask check` can find every one.
#[macro_export]
macro_rules! tr {
    ($text:expr, $id:literal $(,)?) => {
        $text.get($id, None)
    };
    ($text:expr, $id:literal, $($name:ident = $value:expr),+ $(,)?) => {{
        let mut args = $crate::__fluent::FluentArgs::new();
        $(args.set(stringify!($name), $value);)+
        $text.get($id, Some(&args))
    }};
}

/// Folders that may hold `<language>/koreink.ftl`, most important first.
pub fn locale_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("KOREINK_LOCALE_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    let data = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    for dir in data.split(':').filter(|d| !d.is_empty()) {
        dirs.push(Path::new(dir).join("koreink/locales"));
    }
    dirs
}

/// Languages asked for by the environment, most wanted first.
pub fn requested_from_env(var: impl Fn(&str) -> Option<String>) -> Vec<LanguageIdentifier> {
    // LANGUAGE is a list, and is ignored when the locale is C, as in gettext.
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| var(name).filter(|v| !v.is_empty()));
    let mut out = Vec::new();
    let is_c = matches!(locale.as_deref(), Some("C" | "POSIX") | None);
    if !is_c && let Some(list) = var("LANGUAGE") {
        out.extend(list.split(':').filter_map(parse_posix_locale));
    }
    if let Some(locale) = locale {
        out.extend(parse_posix_locale(&locale));
    }
    out
}

/// `pt_BR.UTF-8@euro` becomes `pt-BR`. `C` and `POSIX` give nothing.
pub fn parse_posix_locale(value: &str) -> Option<LanguageIdentifier> {
    let base = value.split(['.', '@']).next().unwrap_or_default();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return None;
    }
    base.replace('_', "-").parse().ok()
}

/// `pt-BR`, `pt`, then the same for the next request, without repeats, then `en`.
pub fn fallback_chain(requested: &[LanguageIdentifier]) -> Vec<LanguageIdentifier> {
    let mut chain: Vec<LanguageIdentifier> = Vec::new();
    let mut push = |tag: LanguageIdentifier| {
        if !chain.contains(&tag) {
            chain.push(tag);
        }
    };
    for tag in requested {
        push(tag.clone());
        if pseudo::is_test_language(tag) {
            continue;
        }
        let general = LanguageIdentifier::from_parts(tag.language, None, None, &[]);
        push(general);
    }
    push(langid!("en"));
    chain
}

fn english_bundle(
    tag: LanguageIdentifier,
    transform: Option<fn(&str) -> std::borrow::Cow<'_, str>>,
    problems: &mut Vec<String>,
) -> FluentBundle<FluentResource> {
    let mut bundle = FluentBundle::new(vec![tag]);
    bundle.set_transform(transform);
    add_source(
        &mut bundle,
        ENGLISH.to_owned(),
        "built-in English",
        problems,
    );
    bundle
}

fn load_bundle(
    tag: &LanguageIdentifier,
    dirs: &[PathBuf],
    problems: &mut Vec<String>,
) -> Option<FluentBundle<FluentResource>> {
    let name = tag.to_string();
    for dir in dirs {
        let path = dir.join(&name).join(FILE_NAME);
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        let mut bundle = FluentBundle::new(vec![tag.clone()]);
        add_source(&mut bundle, source, &path.display().to_string(), problems);
        return Some(bundle);
    }
    None
}

fn add_source(
    bundle: &mut FluentBundle<FluentResource>,
    source: String,
    origin: &str,
    problems: &mut Vec<String>,
) {
    let resource = match FluentResource::try_new(source) {
        Ok(resource) => resource,
        Err((resource, errors)) => {
            for e in errors {
                problems.push(format!("{origin}: {e:?}"));
            }
            resource
        }
    };
    if let Err(errors) = bundle.add_resource(resource) {
        for e in errors {
            problems.push(format!("{origin}: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(list: &[&str]) -> Vec<LanguageIdentifier> {
        list.iter().map(|s| s.parse().unwrap()).collect()
    }

    #[test]
    fn chain_goes_from_exact_to_general_to_english() {
        assert_eq!(
            fallback_chain(&tags(&["pt-BR"])),
            tags(&["pt-BR", "pt", "en"])
        );
        assert_eq!(
            fallback_chain(&tags(&["de-AT", "de", "fr"])),
            tags(&["de-AT", "de", "fr", "en"])
        );
        assert_eq!(fallback_chain(&[]), tags(&["en"]));
    }

    #[test]
    fn posix_locales_parse() {
        assert_eq!(
            parse_posix_locale("pt_BR.UTF-8@euro"),
            Some(langid!("pt-BR"))
        );
        assert_eq!(parse_posix_locale("he_IL.UTF-8"), Some(langid!("he-IL")));
        assert_eq!(parse_posix_locale("C.UTF-8"), None);
        assert_eq!(parse_posix_locale("POSIX"), None);
    }

    #[test]
    fn environment_order() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert_eq!(
            requested_from_env(env(&[("LANGUAGE", "pt_BR:pt"), ("LANG", "en_US.UTF-8")])),
            tags(&["pt-BR", "pt", "en-US"])
        );
        assert_eq!(
            requested_from_env(env(&[("LANGUAGE", "de"), ("LANG", "C")])),
            tags(&[])
        );
        assert_eq!(
            requested_from_env(env(&[("LC_ALL", "he_IL.UTF-8"), ("LANG", "en_US")])),
            tags(&["he-IL"])
        );
    }

    fn temp_locales(files: &[(&str, &str)]) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "koreink-text-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        for (tag, body) in files {
            std::fs::create_dir_all(dir.join(tag)).unwrap();
            std::fs::write(dir.join(tag).join(FILE_NAME), body).unwrap();
        }
        dir
    }

    #[test]
    fn missing_message_falls_back_to_general_then_english() {
        let dir = temp_locales(&[
            ("pt-BR", "ctl-version = brasil { $version }\n"),
            ("pt", "shell-not-built = portugal\n"),
        ]);
        let text = Text::new(&tags(&["pt-BR"]), &[dir]);
        assert_eq!(text.language(), &langid!("pt-BR"));
        assert_eq!(
            tr!(text, "ctl-version", version = "1"),
            "brasil \u{2068}1\u{2069}"
        );
        assert_eq!(tr!(text, "shell-not-built"), "portugal");
        let english = Text::english();
        assert_eq!(tr!(text, "ctl-no-command"), tr!(english, "ctl-no-command"));
    }

    #[test]
    fn unknown_language_uses_english() {
        let text = Text::new(&tags(&["xx"]), &[]);
        assert_eq!(text.language(), &langid!("en"));
        assert_eq!(text.direction(), Direction::Ltr);
        assert!(!tr!(text, "ctl-no-command").is_empty());
    }

    #[test]
    fn broken_file_is_reported_and_partly_used() {
        let dir = temp_locales(&[("de", "shell-not-built = gut\n= kaputt\n")]);
        let text = Text::new(&tags(&["de"]), &[dir]);
        assert_eq!(tr!(text, "shell-not-built"), "gut");
        assert!(!text.problems().is_empty());
    }

    #[test]
    fn right_to_left_languages() {
        let dir = temp_locales(&[("he", "shell-not-built = עברית\n")]);
        assert_eq!(
            Text::new(&tags(&["he"]), &[dir]).direction(),
            Direction::Rtl
        );
    }

    #[test]
    fn english_messages_have_no_errors() {
        assert_eq!(Text::english().problems(), &[] as &[String]);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn test_languages_exist_in_development_builds() {
        let english = Text::english();
        let xa = Text::new(&tags(&["en-XA"]), &[]);
        let xb = Text::new(&tags(&["ar-XB"]), &[]);
        assert_eq!(xa.language(), &langid!("en-XA"));
        assert_eq!(xb.direction(), Direction::Rtl);
        let plain = tr!(english, "ctl-no-command");
        let long = tr!(xa, "ctl-no-command");
        assert!(
            long.chars().count() * 10 >= plain.chars().count() * 14,
            "{long}"
        );
        assert!(!long.contains('a'), "{long}");
        assert_ne!(tr!(xb, "ctl-no-command"), plain);
    }
}
