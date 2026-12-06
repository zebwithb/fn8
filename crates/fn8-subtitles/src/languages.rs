//! The languages of Parakeet TDT 0.6B v3 (the model card: 25 European languages), for the
//! select `Language` (`design/v2/spec.md` sections 18.9 and 18.11).

use serde::Serialize;

/// One language of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Language {
    /// The ISO 639-1 code, the value of `subtitles.language`.
    pub code: &'static str,
    /// The English name, for the select.
    pub name: &'static str,
}

const fn language(code: &'static str, name: &'static str) -> Language {
    Language { code, name }
}

/// The 25 languages of the model, A to Z by name.
pub const LANGUAGES: [Language; 25] = [
    language("bg", "Bulgarian"),
    language("hr", "Croatian"),
    language("cs", "Czech"),
    language("da", "Danish"),
    language("nl", "Dutch"),
    language("en", "English"),
    language("et", "Estonian"),
    language("fi", "Finnish"),
    language("fr", "French"),
    language("de", "German"),
    language("el", "Greek"),
    language("hu", "Hungarian"),
    language("it", "Italian"),
    language("lv", "Latvian"),
    language("lt", "Lithuanian"),
    language("mt", "Maltese"),
    language("pl", "Polish"),
    language("pt", "Portuguese"),
    language("ro", "Romanian"),
    language("ru", "Russian"),
    language("sk", "Slovak"),
    language("sl", "Slovenian"),
    language("es", "Spanish"),
    language("sv", "Swedish"),
    language("uk", "Ukrainian"),
];

/// True for [`fn8_types::edit::AUTO_LANGUAGE`] and each code of [`LANGUAGES`].
pub fn is_language(code: &str) -> bool {
    code == fn8_types::edit::AUTO_LANGUAGE || LANGUAGES.iter().any(|l| l.code == code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_sorted_by_name_and_unique() {
        for pair in LANGUAGES.windows(2) {
            assert!(pair[0].name < pair[1].name, "{pair:?}");
        }
        assert!(is_language("auto") && is_language("nl") && !is_language("ja"));
    }
}
