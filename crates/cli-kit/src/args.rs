// =============================================================================
// EH3D-COMMON - crates/cli-kit/src/args.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Taking the options out of the arguments of a command. What is left is the command and its files.

use eh3d_i18n::{fill, Lang};
use std::fmt;

/// A wrong use of the command line. The program ends with [`crate::exit::USAGE`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Usage {
    /// An option that needs a value came last or was followed by another option.
    MissingValue(String),
    /// An option that is given twice.
    Repeated(String),
    /// An option the command does not have.
    Unknown(String),
}

/// What each wrong use says, in the order of [`Lang::ALL`]; `{0}` is the option.
pub const TEXTS: [[&str; 8]; 3] = [
    [
        "the option {0} needs a value",
        "la opción {0} necesita un valor",
        "die Option {0} braucht einen Wert",
        "l'option {0} demande une valeur",
        "l'opzione {0} richiede un valore",
        "オプション {0} には値が必要です",
        "选项 {0} 需要一个值",
        "a opção {0} precisa de um valor",
    ],
    [
        "the option {0} is given twice",
        "la opción {0} está repetida",
        "die Option {0} ist doppelt angegeben",
        "l'option {0} est donnée deux fois",
        "l'opzione {0} è indicata due volte",
        "オプション {0} が重複しています",
        "选项 {0} 重复出现",
        "a opção {0} está repetida",
    ],
    [
        "the option {0} does not exist",
        "la opción {0} no existe",
        "die Option {0} gibt es nicht",
        "l'option {0} n'existe pas",
        "l'opzione {0} non esiste",
        "オプション {0} は存在しません",
        "选项 {0} 不存在",
        "a opção {0} não existe",
    ],
];

impl Usage {
    /// The option the wrong use is about.
    pub fn option(&self) -> &str {
        match self {
            Usage::MissingValue(o) | Usage::Repeated(o) | Usage::Unknown(o) => o,
        }
    }

    /// What is wrong, in a language.
    pub fn message(&self, lang: Lang) -> String {
        let n = match self {
            Usage::MissingValue(_) => 0,
            Usage::Repeated(_) => 1,
            Usage::Unknown(_) => 2,
        };
        fill(TEXTS[n][lang.index()], &[self.option()])
    }
}

impl fmt::Display for Usage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message(Lang::En))
    }
}

impl std::error::Error for Usage {}

/// Takes the switch `name` (such as `--strict`) out of the arguments and says whether it was there. A switch given twice is a wrong use.
pub fn take_flag(args: &mut Vec<String>, name: &str) -> Result<bool, Usage> {
    let found = args.iter().filter(|a| a.as_str() == name).count();
    if found > 1 {
        return Err(Usage::Repeated(name.to_owned()));
    }
    args.retain(|a| a != name);
    Ok(found == 1)
}

/// Takes the option `name` with its value (`--config FILE`) out of the arguments. A value that starts with `--` is the next option, so the value is
/// missing; an option given twice is a wrong use.
pub fn take_value(args: &mut Vec<String>, name: &str) -> Result<Option<String>, Usage> {
    let Some(at) = args.iter().position(|a| a == name) else {
        return Ok(None);
    };
    if args[at + 1..].iter().any(|a| a == name) {
        return Err(Usage::Repeated(name.to_owned()));
    }
    match args.get(at + 1) {
        Some(value) if !value.starts_with("--") => {
            let value = value.clone();
            args.drain(at..=at + 1);
            Ok(Some(value))
        }
        _ => Err(Usage::MissingValue(name.to_owned())),
    }
}

/// Refuses an option that was not taken: after every option of the command was taken, any argument that starts with `--` is one the command does not
/// have. A single `-` and a negative number are not options.
pub fn refuse_unknown(args: &[String]) -> Result<(), Usage> {
    match args.iter().find(|a| a.starts_with("--")) {
        Some(option) => Err(Usage::Unknown(option.clone())),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_switch_is_taken_and_the_rest_stays_in_order() {
        let mut args = list(&["check", "--strict", "a.json"]);
        assert_eq!(take_flag(&mut args, "--strict"), Ok(true));
        assert_eq!(args, list(&["check", "a.json"]));
        assert_eq!(take_flag(&mut args, "--strict"), Ok(false));
    }

    #[test]
    fn a_switch_given_twice_is_a_wrong_use() {
        let mut args = list(&["--strict", "x", "--strict"]);
        assert_eq!(
            take_flag(&mut args, "--strict"),
            Err(Usage::Repeated("--strict".to_owned()))
        );
    }

    #[test]
    fn an_option_is_taken_with_its_value() {
        let mut args = list(&["--config", "c.cfg", "check", "a.json"]);
        assert_eq!(
            take_value(&mut args, "--config"),
            Ok(Some("c.cfg".to_owned()))
        );
        assert_eq!(args, list(&["check", "a.json"]));
        assert_eq!(take_value(&mut args, "--config"), Ok(None));
    }

    #[test]
    fn an_option_without_a_value_or_twice_is_a_wrong_use() {
        let mut last = list(&["check", "--config"]);
        assert_eq!(
            take_value(&mut last, "--config"),
            Err(Usage::MissingValue("--config".to_owned()))
        );
        let mut next = list(&["--config", "--strict"]);
        assert!(matches!(
            take_value(&mut next, "--config"),
            Err(Usage::MissingValue(_))
        ));
        let mut twice = list(&["--config", "a", "--config", "b"]);
        assert!(matches!(
            take_value(&mut twice, "--config"),
            Err(Usage::Repeated(_))
        ));
    }

    #[test]
    fn an_option_that_was_not_taken_is_refused() {
        assert_eq!(
            refuse_unknown(&list(&["check", "-", "-5", "a.json"])),
            Ok(())
        );
        let error = refuse_unknown(&list(&["check", "--bogus"])).unwrap_err();
        assert_eq!(error, Usage::Unknown("--bogus".to_owned()));
        assert_eq!(error.to_string(), "the option --bogus does not exist");
    }

    #[test]
    fn every_wrong_use_is_said_in_eight_languages() {
        assert_eq!(eh3d_i18n::check_table(&TEXTS), Ok(()));
        let error = Usage::Unknown("--x".to_owned());
        assert_eq!(error.message(Lang::Es), "la opción --x no existe");
        assert_eq!(error.message(Lang::Pt), "a opção --x não existe");
        assert!(error.message(Lang::Ja).contains("--x"));
    }
}
