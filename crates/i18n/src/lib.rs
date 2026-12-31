// =============================================================================
// EH3D-COMMON - crates/i18n/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The eight languages of the suite for a program that keeps its own words.
//!
//! Ten programs had each their own copy of the list of languages, of the way the language of the person is found from the system, of the
//! templates with places (`{0}`, `{1}`) and of the tests that every sentence has its eight texts. They are here once. The words stay in each
//! program: a table of words is a list of `[&str; 8]` in the order of [`Lang::ALL`], and [`check_table`] is the test every table must pass.
//!
//! The order of [`Lang`] is the one the programs have always used for their tables (English, Spanish, German, French, Italian, Japanese,
//! Chinese, Portuguese of Portugal), so `lang as usize` indexes a table. The shared panels of `eh3d-view` keep their own order (their `Lang`
//! is another type); a program that uses both converts through the code with [`Lang::from_code`].

/// The languages of a program, in the order the lists of words follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    /// English.
    En,
    /// Spanish.
    Es,
    /// German.
    De,
    /// French.
    Fr,
    /// Italian.
    It,
    /// Japanese.
    Ja,
    /// Chinese.
    Zh,
    /// Portuguese of Portugal.
    Pt,
}

/// How many languages every text has.
pub const COUNT: usize = 8;

/// The most places (`{0}` to `{N}`) a template may have; [`check_table`] counts the first this many.
pub const MAX_PLACES: usize = 8;

impl Lang {
    /// Every language, in the order of the lists of words.
    pub const ALL: [Lang; COUNT] = [
        Lang::En,
        Lang::Es,
        Lang::De,
        Lang::Fr,
        Lang::It,
        Lang::Ja,
        Lang::Zh,
        Lang::Pt,
    ];

    /// The two letters of the language (`en`, `es`, `de`, `fr`, `it`, `ja`, `zh`, `pt`).
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::It => "it",
            Lang::Ja => "ja",
            Lang::Zh => "zh",
            Lang::Pt => "pt",
        }
    }

    /// The name of the language in the language itself.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
            Lang::It => "Italiano",
            Lang::Ja => "日本語",
            Lang::Zh => "中文",
            Lang::Pt => "Português",
        }
    }

    /// The place of the language in a list of words.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The language of a code such as `es`, `es_ES.UTF-8` or `pt-PT`, in any case.
    pub fn from_code(code: &str) -> Option<Lang> {
        let two: String = code
            .chars()
            .take(2)
            .collect::<String>()
            .to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == two)
    }

    /// The language of the person from the variables of the system (`LC_ALL`, `LC_MESSAGES`, `LANG`, the first one that is set) and, when none is
    /// set, from the language of the user of Windows; English when it is none of the eight.
    pub fn from_env() -> Lang {
        let variables = ["LC_ALL", "LC_MESSAGES", "LANG"].map(|v| std::env::var(v).ok());
        Lang::from_settings(&variables, system_locale)
    }

    fn from_settings(
        variables: &[Option<String>],
        system: impl FnOnce() -> Option<String>,
    ) -> Lang {
        variables
            .iter()
            .flatten()
            .find(|value| !value.is_empty())
            .cloned()
            .or_else(system)
            .and_then(|code| Lang::from_code(&code))
            .unwrap_or(Lang::En)
    }

    /// The text of a table of words in this language.
    pub fn pick(self, words: &[&'static str; COUNT]) -> &'static str {
        words[self.index()]
    }
}

/// The name of the locale of the user (`es-ES`), which Windows keeps outside the environment.
#[cfg(windows)]
#[allow(unsafe_code)] // the only way to ask for it is one call of kernel32, which writes into a buffer of this function
fn system_locale() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, length: i32) -> i32;
    }
    // LOCALE_NAME_MAX_LENGTH
    let mut name = [0u16; 85];
    // SAFETY: the pointer and the length are those of `name`, and the call writes no more than that
    let written = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    // the count includes the final zero
    let length = usize::try_from(written).ok()?.checked_sub(1)?;
    name.get(..length).map(String::from_utf16_lossy)
}

#[cfg(not(windows))]
fn system_locale() -> Option<String> {
    None
}

/// Puts the values in the places `{0}`, `{1}`... of a text. The template is read once: a value that holds `{1}` (a file name can) is never filled again,
/// and a place with no value stays as it was written.
pub fn fill(template: &str, values: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let place = from
            .strip_prefix('{')
            .and_then(|r| r.split_once('}'))
            .map(|(digits, _)| digits)
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<usize>().ok().map(|k| (k, digits.len() + 2)))
            .and_then(|(k, len)| values.get(k).map(|v| (*v, len)));
        match place {
            Some((value, len)) => {
                out.push_str(value);
                rest = &from[len..];
            }
            None => {
                out.push('{');
                rest = &from[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Which of the places `{0}` to `{7}` a text has, as a list of flags.
pub fn places(text: &str) -> [bool; MAX_PLACES] {
    let mut found = [false; MAX_PLACES];
    for (k, flag) in found.iter_mut().enumerate() {
        *flag = text.contains(&format!("{{{k}}}"));
    }
    found
}

/// The test every table of words must pass: each text has its eight languages (none empty or only spaces), a text has the same places in every language,
/// and no text is listed twice. The answer for a mistake says which text and which language, so that a test can print it.
pub fn check_table(table: &[[&str; COUNT]]) -> Result<(), String> {
    for (n, words) in table.iter().enumerate() {
        for lang in Lang::ALL {
            if words[lang.index()].trim().is_empty() {
                return Err(format!(
                    "text {n} ({:?}) is empty in {}",
                    words[0],
                    lang.code()
                ));
            }
        }
        let english = places(words[0]);
        for lang in Lang::ALL {
            if places(words[lang.index()]) != english {
                return Err(format!(
                    "text {n} ({:?}) has other places in {} than in English",
                    words[0],
                    lang.code()
                ));
            }
        }
        if table[n + 1..].contains(words) {
            return Err(format!("text {n} ({:?}) is listed twice", words[0]));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_of_the_languages_matches_the_lists() {
        for (k, l) in Lang::ALL.into_iter().enumerate() {
            assert_eq!(l.index(), k);
        }
        let words = [
            "Cancel",
            "Cancelar",
            "Abbrechen",
            "Annuler",
            "Annulla",
            "キャンセル",
            "取消",
            "Cancelar",
        ];
        assert_eq!(Lang::De.pick(&words), "Abbrechen");
        assert_eq!(Lang::Pt.pick(&words), "Cancelar");
        assert_eq!(Lang::Ja.pick(&words), "キャンセル");
    }

    #[test]
    fn a_language_is_found_from_the_code_of_the_system() {
        assert_eq!(Lang::from_code("es_ES.UTF-8"), Some(Lang::Es));
        assert_eq!(Lang::from_code("PT-pt"), Some(Lang::Pt));
        assert_eq!(Lang::from_code("ja"), Some(Lang::Ja));
        assert_eq!(Lang::from_code("xx"), None);
        assert_eq!(Lang::from_code(""), None);
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), Some(l));
            assert!(!l.name().is_empty());
        }
    }

    #[test]
    fn the_places_of_a_template_are_filled() {
        assert_eq!(fill("{1} and {0}", &["a", "b"]), "b and a");
        assert_eq!(fill("none", &["a"]), "none");
        assert_eq!(
            places("{0} of {2}"),
            [true, false, true, false, false, false, false, false]
        );
    }

    #[test]
    fn a_value_that_holds_a_place_is_never_filled_again() {
        assert_eq!(fill("{0} and {1}", &["{1}", "b"]), "{1} and b");
        assert_eq!(fill("{2} {0} {x} {", &["a"]), "{2} a {x} {");
        assert_eq!(fill("日本{0}語", &["の"]), "日本の語");
    }

    #[test]
    fn a_table_with_eight_texts_each_and_the_same_places_passes() {
        let ok = [
            [
                "Open", "Abrir", "Öffnen", "Ouvrir", "Apri", "開く", "打开", "Abrir",
            ],
            [
                "{0} files",
                "{0} archivos",
                "{0} Dateien",
                "{0} fichiers",
                "{0} file",
                "{0} 個のファイル",
                "{0} 个文件",
                "{0} ficheiros",
            ],
        ];
        assert_eq!(check_table(&ok), Ok(()));
    }

    #[test]
    fn a_table_with_an_empty_text_other_places_or_a_repeat_is_refused() {
        let empty = [[
            "Open", "Abrir", "Öffnen", "Ouvrir", "Apri", "開く", " ", "Abrir",
        ]];
        assert!(check_table(&empty).unwrap_err().contains("empty in zh"));
        let other = [[
            "{0} a", "{0} b", "{0} c", "{0} d", "{0} e", "f", "{0} g", "{0} h",
        ]];
        assert!(check_table(&other).unwrap_err().contains("places in ja"));
        let row = [
            "Open", "Abrir", "Öffnen", "Ouvrir", "Apri", "開く", "打开", "Abrir",
        ];
        assert!(check_table(&[row, row])
            .unwrap_err()
            .contains("listed twice"));
    }

    #[test]
    fn the_language_of_the_system_is_used_when_no_variable_is_set() {
        let none = [None, Some(String::new()), None];
        let spanish = || Some("es-ES".to_string());
        assert_eq!(Lang::from_settings(&none, spanish), Lang::Es);
        assert_eq!(Lang::from_settings(&none, || None), Lang::En);
        // a variable that is set says it, whatever the system says
        let german = [None, None, Some("de_DE.UTF-8".to_string())];
        assert_eq!(Lang::from_settings(&german, spanish), Lang::De);
    }
}
