// =============================================================================
// EH3D-COMMON - crates/safepath/src/code.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The stable codes of the safe-path rule: `EH3D-SAFE-001` to `EH3D-SAFE-017`.
//!
//! A code never changes its meaning and is never reused; a new refusal takes the next number. Each code has its words in the
//! eight languages of the suite (`en`, `es`, `de`, `fr`, `it`, `ja`, `zh`, `pt`, the last one in European Portuguese) and English
//! for any other language.

use std::fmt;

/// One reason a path or a text file is refused. The number is the last part of the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SafeCode {
    /// 001: the path is empty.
    EmptyPath = 1,
    /// 002: the path, or one of its parts, is longer than its limit.
    PathTooLong = 2,
    /// 003: the path holds a control character (the NUL byte and the line breaks included).
    ControlCharacter = 3,
    /// 004: the path holds a backslash; the parts are told apart by `/` only.
    Backslash = 4,
    /// 005: the path holds a colon (a drive letter or an alternate data stream of Windows).
    Colon = 5,
    /// 006: the path starts with `/`; it must be relative.
    AbsolutePath = 6,
    /// 007: a part of the path is empty (`a//b` or a path that ends in `/`).
    EmptyPart = 7,
    /// 008: a part of the path is `.` or `..`.
    DotPart = 8,
    /// 009: a part holds one of the characters `< > " | ? *`.
    IllegalCharacter = 9,
    /// 010: a part ends in a dot or a space, which Windows takes away.
    TrailingDotOrSpace = 10,
    /// 011: a part is the name of a device of Windows (`NUL`, `CON`, `COM1`, `LPT1`... with or without an extension).
    ReservedName = 11,
    /// 012: a limit given by the caller is zero.
    InvalidLimit = 12,
    /// 013: what was asked to read is not a regular file (a folder, a device or a pipe).
    NotRegularFile = 13,
    /// 014: the file is larger than the limit.
    TooLarge = 14,
    /// 015: the bytes of the file are not UTF-8.
    NotUtf8 = 15,
    /// 016: the file could not be opened or read.
    Unreadable = 16,
    /// 017: a file name holds a `/`, so it is a path and not a name.
    SeparatorInName = 17,
}

/// The words of one code in the eight languages.
struct Words {
    en: &'static str,
    es: &'static str,
    de: &'static str,
    fr: &'static str,
    it: &'static str,
    ja: &'static str,
    zh: &'static str,
    pt: &'static str,
}

impl SafeCode {
    /// Every code, in order.
    pub const ALL: [SafeCode; 17] = [
        SafeCode::EmptyPath,
        SafeCode::PathTooLong,
        SafeCode::ControlCharacter,
        SafeCode::Backslash,
        SafeCode::Colon,
        SafeCode::AbsolutePath,
        SafeCode::EmptyPart,
        SafeCode::DotPart,
        SafeCode::IllegalCharacter,
        SafeCode::TrailingDotOrSpace,
        SafeCode::ReservedName,
        SafeCode::InvalidLimit,
        SafeCode::NotRegularFile,
        SafeCode::TooLarge,
        SafeCode::NotUtf8,
        SafeCode::Unreadable,
        SafeCode::SeparatorInName,
    ];

    /// The languages of the words, in the order of the suite.
    pub const LANGUAGES: [&'static str; 8] = ["en", "es", "de", "fr", "it", "ja", "zh", "pt"];

    /// The number part, 1 to 17.
    pub fn number(self) -> u8 {
        self as u8
    }

    /// The code as text, for example `EH3D-SAFE-011`.
    pub fn code(self) -> &'static str {
        match self {
            SafeCode::EmptyPath => "EH3D-SAFE-001",
            SafeCode::PathTooLong => "EH3D-SAFE-002",
            SafeCode::ControlCharacter => "EH3D-SAFE-003",
            SafeCode::Backslash => "EH3D-SAFE-004",
            SafeCode::Colon => "EH3D-SAFE-005",
            SafeCode::AbsolutePath => "EH3D-SAFE-006",
            SafeCode::EmptyPart => "EH3D-SAFE-007",
            SafeCode::DotPart => "EH3D-SAFE-008",
            SafeCode::IllegalCharacter => "EH3D-SAFE-009",
            SafeCode::TrailingDotOrSpace => "EH3D-SAFE-010",
            SafeCode::ReservedName => "EH3D-SAFE-011",
            SafeCode::InvalidLimit => "EH3D-SAFE-012",
            SafeCode::NotRegularFile => "EH3D-SAFE-013",
            SafeCode::TooLarge => "EH3D-SAFE-014",
            SafeCode::NotUtf8 => "EH3D-SAFE-015",
            SafeCode::Unreadable => "EH3D-SAFE-016",
            SafeCode::SeparatorInName => "EH3D-SAFE-017",
        }
    }

    /// The code that has this text, if any.
    pub fn from_code(text: &str) -> Option<SafeCode> {
        SafeCode::ALL.into_iter().find(|c| c.code() == text)
    }

    /// The English words of the code.
    pub fn title(self) -> &'static str {
        self.message("en")
    }

    /// The words of the code in `lang`: `en`, `es`, `de`, `fr`, `it`, `ja`, `zh` or `pt` (European Portuguese). A region is
    /// ignored (`pt-PT`, `zh_CN`), the case too, and any other language gives English.
    pub fn message(self, lang: &str) -> &'static str {
        let words = self.words();
        let lang = lang.trim().to_ascii_lowercase();
        match lang.split(['-', '_']).next().unwrap_or("") {
            "es" => words.es,
            "de" => words.de,
            "fr" => words.fr,
            "it" => words.it,
            "ja" => words.ja,
            "zh" => words.zh,
            "pt" => words.pt,
            _ => words.en,
        }
    }

    fn words(self) -> Words {
        match self {
            SafeCode::EmptyPath => Words {
                en: "The path is empty",
                es: "La ruta está vacía",
                de: "Der Pfad ist leer",
                fr: "Le chemin est vide",
                it: "Il percorso è vuoto",
                ja: "パスが空です",
                zh: "路径为空",
                pt: "O caminho está vazio",
            },
            SafeCode::PathTooLong => Words {
                en: "The path or one of its parts is too long",
                es: "La ruta o una de sus partes es demasiado larga",
                de: "Der Pfad oder einer seiner Teile ist zu lang",
                fr: "Le chemin ou l'une de ses parties est trop long",
                it: "Il percorso o una sua parte è troppo lungo",
                ja: "パスまたはその一部が長すぎます",
                zh: "路径或其某一部分过长",
                pt: "O caminho ou uma das suas partes é demasiado longo",
            },
            SafeCode::ControlCharacter => Words {
                en: "The path has a control character",
                es: "La ruta contiene un carácter de control",
                de: "Der Pfad enthält ein Steuerzeichen",
                fr: "Le chemin contient un caractère de contrôle",
                it: "Il percorso contiene un carattere di controllo",
                ja: "パスに制御文字が含まれています",
                zh: "路径包含控制字符",
                pt: "O caminho contém um carácter de controlo",
            },
            SafeCode::Backslash => Words {
                en: "The path has a backslash; use / between folders",
                es: "La ruta contiene una barra invertida; use / entre carpetas",
                de: "Der Pfad enthält einen Backslash; verwenden Sie / zwischen Ordnern",
                fr: "Le chemin contient une barre oblique inverse ; utilisez / entre les dossiers",
                it: "Il percorso contiene una barra rovesciata; usare / tra le cartelle",
                ja: "パスにバックスラッシュが含まれています。フォルダーの区切りには / を使ってください",
                zh: "路径包含反斜杠；文件夹之间请使用 /",
                pt: "O caminho contém uma barra invertida; utilize / entre as pastas",
            },
            SafeCode::Colon => Words {
                en: "The path has a colon (a drive or a data stream)",
                es: "La ruta contiene dos puntos (una unidad o un flujo de datos)",
                de: "Der Pfad enthält einen Doppelpunkt (ein Laufwerk oder ein Datenstrom)",
                fr: "Le chemin contient deux-points (un lecteur ou un flux de données)",
                it: "Il percorso contiene i due punti (un'unità o un flusso di dati)",
                ja: "パスにコロンが含まれています（ドライブまたはデータストリーム）",
                zh: "路径包含冒号（驱动器或数据流）",
                pt: "O caminho contém dois pontos (uma unidade ou um fluxo de dados)",
            },
            SafeCode::AbsolutePath => Words {
                en: "The path is absolute; it must be relative",
                es: "La ruta es absoluta; debe ser relativa",
                de: "Der Pfad ist absolut; er muss relativ sein",
                fr: "Le chemin est absolu ; il doit être relatif",
                it: "Il percorso è assoluto; deve essere relativo",
                ja: "パスが絶対パスです。相対パスにしてください",
                zh: "路径是绝对路径；必须是相对路径",
                pt: "O caminho é absoluto; tem de ser relativo",
            },
            SafeCode::EmptyPart => Words {
                en: "The path has an empty part (a double or a final slash)",
                es: "La ruta tiene una parte vacía (una barra doble o final)",
                de: "Der Pfad hat einen leeren Teil (ein doppelter oder abschließender Schrägstrich)",
                fr: "Le chemin a une partie vide (une double barre oblique ou une barre finale)",
                it: "Il percorso ha una parte vuota (una doppia barra o una barra finale)",
                ja: "パスに空の部分があります（二重のスラッシュまたは末尾のスラッシュ）",
                zh: "路径含有空的部分（双斜杠或末尾斜杠）",
                pt: "O caminho tem uma parte vazia (uma barra dupla ou uma barra final)",
            },
            SafeCode::DotPart => Words {
                en: "The path has a part that is . or ..",
                es: "La ruta tiene una parte que es . o ..",
                de: "Der Pfad hat einen Teil, der . oder .. ist",
                fr: "Le chemin a une partie qui vaut . ou ..",
                it: "Il percorso ha una parte che è . o ..",
                ja: "パスに . または .. の部分があります",
                zh: "路径含有 . 或 .. 部分",
                pt: "O caminho tem uma parte que é . ou ..",
            },
            SafeCode::IllegalCharacter => Words {
                en: r#"The path has a character that no file name may hold: < > " | ? *"#,
                es: r#"La ruta contiene un carácter que ningún nombre de archivo admite: < > " | ? *"#,
                de: r#"Der Pfad enthält ein Zeichen, das kein Dateiname enthalten darf: < > " | ? *"#,
                fr: r#"Le chemin contient un caractère qu'aucun nom de fichier ne peut contenir : < > " | ? *"#,
                it: r#"Il percorso contiene un carattere che nessun nome di file può contenere: < > " | ? *"#,
                ja: r#"パスにファイル名に使えない文字が含まれています：< > " | ? *"#,
                zh: r#"路径包含文件名不能使用的字符：< > " | ? *"#,
                pt: r#"O caminho contém um carácter que nenhum nome de ficheiro pode ter: < > " | ? *"#,
            },
            SafeCode::TrailingDotOrSpace => Words {
                en: "A part of the path ends in a dot or a space",
                es: "Una parte de la ruta termina en punto o en espacio",
                de: "Ein Teil des Pfads endet mit einem Punkt oder einem Leerzeichen",
                fr: "Une partie du chemin se termine par un point ou une espace",
                it: "Una parte del percorso termina con un punto o uno spazio",
                ja: "パスの一部がピリオドまたは空白で終わっています",
                zh: "路径的某一部分以句点或空格结尾",
                pt: "Uma parte do caminho termina com um ponto ou um espaço",
            },
            SafeCode::ReservedName => Words {
                en: "A part of the path is the name of a Windows device (NUL, CON, COM1...)",
                es: "Una parte de la ruta es el nombre de un dispositivo de Windows (NUL, CON, COM1...)",
                de: "Ein Teil des Pfads ist der Name eines Windows-Geräts (NUL, CON, COM1 ...)",
                fr: "Une partie du chemin est le nom d'un périphérique Windows (NUL, CON, COM1...)",
                it: "Una parte del percorso è il nome di un dispositivo Windows (NUL, CON, COM1...)",
                ja: "パスの一部が Windows のデバイス名です（NUL、CON、COM1 など）",
                zh: "路径的某一部分是 Windows 设备名（NUL、CON、COM1 等）",
                pt: "Uma parte do caminho é o nome de um dispositivo do Windows (NUL, CON, COM1...)",
            },
            SafeCode::InvalidLimit => Words {
                en: "A limit is zero; it must be at least 1",
                es: "Un límite es cero; debe ser al menos 1",
                de: "Eine Grenze ist null; sie muss mindestens 1 sein",
                fr: "Une limite vaut zéro ; elle doit valoir au moins 1",
                it: "Un limite è zero; deve essere almeno 1",
                ja: "上限が 0 です。1 以上にしてください",
                zh: "限制值为 0；至少应为 1",
                pt: "Um limite é zero; tem de ser pelo menos 1",
            },
            SafeCode::NotRegularFile => Words {
                en: "It is not a regular file (a folder, a device or a pipe)",
                es: "No es un archivo normal (una carpeta, un dispositivo o una tubería)",
                de: "Das ist keine reguläre Datei (ein Ordner, ein Gerät oder eine Pipe)",
                fr: "Ce n'est pas un fichier ordinaire (un dossier, un périphérique ou un tube)",
                it: "Non è un file normale (una cartella, un dispositivo o una pipe)",
                ja: "通常のファイルではありません（フォルダー、デバイス、パイプ）",
                zh: "不是普通文件（文件夹、设备或管道）",
                pt: "Não é um ficheiro normal (uma pasta, um dispositivo ou um pipe)",
            },
            SafeCode::TooLarge => Words {
                en: "The file is larger than the limit",
                es: "El archivo supera el límite de tamaño",
                de: "Die Datei ist größer als die Grenze",
                fr: "Le fichier dépasse la limite de taille",
                it: "Il file supera il limite di dimensione",
                ja: "ファイルが上限サイズを超えています",
                zh: "文件超过大小限制",
                pt: "O ficheiro excede o limite de tamanho",
            },
            SafeCode::NotUtf8 => Words {
                en: "The file is not valid UTF-8",
                es: "El archivo no es UTF-8 válido",
                de: "Die Datei ist kein gültiges UTF-8",
                fr: "Le fichier n'est pas de l'UTF-8 valide",
                it: "Il file non è UTF-8 valido",
                ja: "ファイルは有効な UTF-8 ではありません",
                zh: "文件不是有效的 UTF-8",
                pt: "O ficheiro não é UTF-8 válido",
            },
            SafeCode::Unreadable => Words {
                en: "The file could not be opened or read",
                es: "No se pudo abrir o leer el archivo",
                de: "Die Datei konnte nicht geöffnet oder gelesen werden",
                fr: "Le fichier n'a pas pu être ouvert ou lu",
                it: "Impossibile aprire o leggere il file",
                ja: "ファイルを開けないか、読み取れませんでした",
                zh: "无法打开或读取该文件",
                pt: "Não foi possível abrir ou ler o ficheiro",
            },
            SafeCode::SeparatorInName => Words {
                en: "A file name cannot have a / in it",
                es: "Un nombre de archivo no puede contener /",
                de: "Ein Dateiname darf kein / enthalten",
                fr: "Un nom de fichier ne peut pas contenir /",
                it: "Un nome di file non può contenere /",
                ja: "ファイル名に / を含めることはできません",
                zh: "文件名不能包含 /",
                pt: "Um nome de ficheiro não pode conter /",
            },
        }
    }
}

impl fmt::Display for SafeCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// A path or a file refused for a reason that has a stable code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafeError {
    /// The code.
    pub code: SafeCode,
    /// What exactly was wrong, in English (a part, a size, a byte offset). Never holds the content of a file.
    pub detail: String,
}

impl SafeError {
    /// An error of `code` with a detail.
    pub fn new(code: SafeCode, detail: impl Into<String>) -> SafeError {
        SafeError {
            code,
            detail: detail.into(),
        }
    }

    /// The error as a program says it to a person: the code and its words in `lang`, without the detail.
    pub fn localized(&self, lang: &str) -> String {
        format!("{}: {}", self.code.code(), self.code.message(lang))
    }
}

impl fmt::Display for SafeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.code.title())?;
        if !self.detail.is_empty() {
            write!(f, " ({})", self.detail)?;
        }
        Ok(())
    }
}

impl std::error::Error for SafeError {}
