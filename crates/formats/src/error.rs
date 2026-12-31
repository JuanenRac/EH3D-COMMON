// =============================================================================
// EH3D-COMMON - crates/formats/src/error.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The errors of the readers of the drill file, the plot and the drawing: each one has a stable code (`EH3D-FORMATS-NNN`), the line it is on, the
//! column when the problem is at a place of the line, and its words in the eight languages of the project. The codes do not change from one version to the
//! next; a new problem gets the next number.

use std::fmt;

/// The languages in which the words of a code are written (the eight of the project).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Es,
    It,
    De,
    Fr,
    Pt,
    Zh,
    Ja,
}

impl Language {
    /// The eight languages, in the order of the words of [`Code::message`].
    pub const ALL: [Language; 8] = [
        Language::En,
        Language::Es,
        Language::It,
        Language::De,
        Language::Fr,
        Language::Pt,
        Language::Zh,
        Language::Ja,
    ];

    /// The language of a code of two letters (`en`, `es`, `it`, `de`, `fr`, `pt`, `zh`, `ja`); a variant (`pt-br`, `fr-ca`) is read as its main language.
    pub fn from_code(code: &str) -> Option<Language> {
        let main = code.split(['-', '_']).next().unwrap_or("");
        Language::ALL
            .into_iter()
            .find(|l| l.code().eq_ignore_ascii_case(main))
    }

    /// The code of two letters.
    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Es => "es",
            Language::It => "it",
            Language::De => "de",
            Language::Fr => "fr",
            Language::Pt => "pt",
            Language::Zh => "zh",
            Language::Ja => "ja",
        }
    }

    fn index(self) -> usize {
        Language::ALL
            .iter()
            .position(|l| *l == self)
            .unwrap_or_default()
    }
}

/// The word "line" and the word "column" in each language, for the place of an error.
const PLACE: [(&str, &str); 8] = [
    ("line", "column"),
    ("línea", "columna"),
    ("riga", "colonna"),
    ("Zeile", "Spalte"),
    ("ligne", "colonne"),
    ("linha", "coluna"),
    ("行", "列"),
    ("行", "列"),
];

/// What cannot be read. The number of the code is part of the contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Code {
    /// 001: a line of the drill file that is neither a tool, a coordinate nor a command.
    NcdBadLine,
    /// 002: a coordinate before any tool was chosen.
    NcdHoleBeforeTool,
    /// 003: a drawing whose group code is not a number.
    DxfNotDxf,
    /// 004: a drawing file with nothing in it.
    DxfEmpty,
    /// 005: a drawing without a line, an arc or a circle.
    DxfNoDrawing,
    /// 006: a number of a plot command that cannot be read.
    HpglBadNumber,
    /// 007: a position command of a plot whose last coordinate has no pair.
    HpglOddCoordinates,
    /// 008: a Gerber outline without the format statement that says how its coordinates are written.
    GerberNoFormat,
    /// 009: a Gerber file with no outline (no line or arc drawn with the pen down).
    GerberNoOutline,
    /// 010: a coordinate of a Gerber outline that cannot be read.
    GerberBadCoordinate,
    /// 011: a file bigger than the limits of the readers (see `reader_limits.cfg`).
    FileTooLarge,
    /// 012: a plot command that changes what is cut and is not followed (a rotation, a window, a rectangle, a label).
    HpglUnsupportedGeometry,
    /// 013: a scaling of a plot (`SC`, `IP`) that cannot be applied as it is written.
    HpglScaling,
    /// 014: a drill file read by supposing something about how its coordinates are written.
    NcdFormatAssumed,
    /// 015: a Gerber statement that changes the outline and is not followed (a flash of a block aperture, a moved or mirrored image, an arc without a centre).
    GerberUnsupported,
    /// 016: a Gerber file that declares no unit (neither `MO` nor `G70` or `G71`).
    GerberNoUnits,
    /// 017: a drawing whose unit (`$INSUNITS`) is not one that is known.
    DxfUnit,
    /// 018: a measure of a drawing that is not a number.
    DxfBadNumber,
    /// 019: a drawing with geometry that is not followed (a spline, an ellipse, an old polyline, a block put in place).
    DxfUnsupported,
}

impl Code {
    /// Every code, in the order of their numbers.
    pub const ALL: [Code; 19] = [
        Code::NcdBadLine,
        Code::NcdHoleBeforeTool,
        Code::DxfNotDxf,
        Code::DxfEmpty,
        Code::DxfNoDrawing,
        Code::HpglBadNumber,
        Code::HpglOddCoordinates,
        Code::GerberNoFormat,
        Code::GerberNoOutline,
        Code::GerberBadCoordinate,
        Code::FileTooLarge,
        Code::HpglUnsupportedGeometry,
        Code::HpglScaling,
        Code::NcdFormatAssumed,
        Code::GerberUnsupported,
        Code::GerberNoUnits,
        Code::DxfUnit,
        Code::DxfBadNumber,
        Code::DxfUnsupported,
    ];

    /// The number of the code (1 to 19).
    pub fn number(self) -> u16 {
        match self {
            Code::NcdBadLine => 1,
            Code::NcdHoleBeforeTool => 2,
            Code::DxfNotDxf => 3,
            Code::DxfEmpty => 4,
            Code::DxfNoDrawing => 5,
            Code::HpglBadNumber => 6,
            Code::HpglOddCoordinates => 7,
            Code::GerberNoFormat => 8,
            Code::GerberNoOutline => 9,
            Code::GerberBadCoordinate => 10,
            Code::FileTooLarge => 11,
            Code::HpglUnsupportedGeometry => 12,
            Code::HpglScaling => 13,
            Code::NcdFormatAssumed => 14,
            Code::GerberUnsupported => 15,
            Code::GerberNoUnits => 16,
            Code::DxfUnit => 17,
            Code::DxfBadNumber => 18,
            Code::DxfUnsupported => 19,
        }
    }

    /// The stable code, `EH3D-FORMATS-001` and the like.
    pub fn id(self) -> String {
        format!("EH3D-FORMATS-{:03}", self.number())
    }

    /// The words of the code in a language.
    pub fn message(self, lang: Language) -> &'static str {
        let row: [&str; 8] = match self {
            Code::DxfUnit => [
                "the unit of the drawing is not one that is known",
                "la unidad del dibujo no es una de las conocidas",
                "l'unità del disegno non è tra quelle conosciute",
                "die Einheit der Zeichnung ist nicht bekannt",
                "l'unité du dessin n'est pas une unité connue",
                "a unidade do desenho não é uma das conhecidas",
                "图纸的单位无法识别",
                "図面の単位が認識できません",
            ],
            Code::DxfBadNumber => [
                "a measure of the drawing is not a number",
                "una medida del dibujo no es un número",
                "una misura del disegno non è un numero",
                "ein Maß der Zeichnung ist keine Zahl",
                "une cote du dessin n'est pas un nombre",
                "uma medida do desenho não é um número",
                "图纸中的某个尺寸不是数字",
                "図面の寸法が数値ではありません",
            ],
            Code::DxfUnsupported => [
                "the drawing has a shape that is not followed: change it into lines, arcs or light polylines",
                "el dibujo tiene una forma que no se sigue: conviértela en líneas, arcos o polilíneas ligeras",
                "il disegno ha una forma che non viene seguita: convertila in linee, archi o polilinee leggere",
                "die Zeichnung enthält eine Form, die nicht verarbeitet wird: in Linien, Bögen oder leichte Polylinien umwandeln",
                "le dessin contient une forme qui n'est pas suivie : convertissez-la en lignes, arcs ou polylignes légères",
                "o desenho tem uma forma que não é seguida: converta-a em linhas, arcos ou polilinhas leves",
                "图纸中含有无法处理的图形：请转换为直线、圆弧或轻量多段线",
                "図面に処理できない図形があります。線分・円弧・軽量ポリラインに変換してください",
            ],
            Code::NcdBadLine => [
                "a line of the drill file cannot be read",
                "no se puede leer una línea del archivo de taladros",
                "non si può leggere una riga del file di foratura",
                "eine Zeile der Bohrdatei kann nicht gelesen werden",
                "une ligne du fichier de perçage ne peut pas être lue",
                "não é possível ler uma linha do ficheiro de furação",
                "无法读取钻孔文件中的一行",
                "ドリルファイルの1行を読み取れません",
            ],
            Code::NcdHoleBeforeTool => [
                "a coordinate comes before any tool",
                "hay una coordenada antes de elegir una herramienta",
                "c'è una coordinata prima di qualsiasi utensile",
                "eine Koordinate steht vor jedem Werkzeug",
                "une coordonnée précède tout outil",
                "há uma coordenada antes de qualquer ferramenta",
                "坐标出现在任何刀具之前",
                "工具の指定より前に座標があります",
            ],
            Code::DxfNotDxf => [
                "not a DXF file: the group code is not a number",
                "no es un archivo DXF: el código de grupo no es un número",
                "non è un file DXF: il codice di gruppo non è un numero",
                "keine DXF-Datei: der Gruppencode ist keine Zahl",
                "ce n'est pas un fichier DXF : le code de groupe n'est pas un nombre",
                "não é um ficheiro DXF: o código de grupo não é um número",
                "不是 DXF 文件：组码不是数字",
                "DXF ファイルではありません：グループコードが数値ではありません",
            ],
            Code::DxfEmpty => [
                "the drawing file is empty",
                "el archivo del dibujo está vacío",
                "il file del disegno è vuoto",
                "die Zeichnungsdatei ist leer",
                "le fichier du dessin est vide",
                "o ficheiro do desenho está vazio",
                "图纸文件是空的",
                "図面ファイルが空です",
            ],
            Code::DxfNoDrawing => [
                "the drawing has no lines, arcs or circles",
                "el dibujo no tiene líneas, arcos ni círculos",
                "il disegno non ha linee, archi né cerchi",
                "die Zeichnung enthält keine Linien, Bögen oder Kreise",
                "le dessin n'a ni lignes, ni arcs, ni cercles",
                "o desenho não tem linhas, arcos nem círculos",
                "图纸中没有直线、圆弧或圆",
                "図面に線、円弧、円がありません",
            ],
            Code::HpglBadNumber => [
                "a number of the plot command cannot be read",
                "no se puede leer un número de la orden del trazado",
                "non si può leggere un numero del comando di tracciato",
                "eine Zahl des Plotbefehls kann nicht gelesen werden",
                "un nombre de la commande de tracé ne peut pas être lu",
                "não é possível ler um número do comando do traçado",
                "无法读取绘图命令中的一个数字",
                "プロットコマンドの数値を読み取れません",
            ],
            Code::HpglOddCoordinates => [
                "a position command ends with a coordinate that has no pair",
                "una orden de posición termina con una coordenada sin pareja",
                "un comando di posizione termina con una coordinata senza coppia",
                "ein Positionsbefehl endet mit einer Koordinate ohne Partner",
                "une commande de position se termine par une coordonnée sans paire",
                "um comando de posição termina com uma coordenada sem par",
                "位置命令的最后一个坐标没有配对",
                "位置コマンドの最後の座標に対となる値がありません",
            ],
            Code::GerberNoFormat => [
                "the Gerber file has no format statement (FS)",
                "el archivo Gerber no tiene la orden de formato (FS)",
                "il file Gerber non ha l'istruzione di formato (FS)",
                "die Gerber-Datei hat keine Formatangabe (FS)",
                "le fichier Gerber n'a pas d'instruction de format (FS)",
                "o ficheiro Gerber não tem a instrução de formato (FS)",
                "Gerber 文件没有格式语句 (FS)",
                "Gerber ファイルにフォーマット指定 (FS) がありません",
            ],
            Code::GerberNoOutline => [
                "the Gerber file has no outline",
                "el archivo Gerber no tiene contorno",
                "il file Gerber non ha il contorno",
                "die Gerber-Datei enthält keinen Umriss",
                "le fichier Gerber n'a pas de contour",
                "o ficheiro Gerber não tem contorno",
                "Gerber 文件中没有轮廓",
                "Gerber ファイルに外形がありません",
            ],
            Code::GerberBadCoordinate => [
                "a coordinate of the Gerber outline cannot be read",
                "no se puede leer una coordenada del contorno Gerber",
                "non si può leggere una coordinata del contorno Gerber",
                "eine Koordinate des Gerber-Umrisses kann nicht gelesen werden",
                "une coordonnée du contour Gerber ne peut pas être lue",
                "não é possível ler uma coordenada do contorno Gerber",
                "无法读取 Gerber 轮廓中的一个坐标",
                "Gerber 外形の座標を読み取れません",
            ],
            Code::FileTooLarge => [
                "the file is bigger than the limit of the readers",
                "el archivo supera el límite de los lectores",
                "il file supera il limite dei lettori",
                "die Datei überschreitet die Grenze der Leser",
                "le fichier dépasse la limite des lecteurs",
                "o ficheiro excede o limite dos leitores",
                "文件超过了读取器的限制",
                "ファイルがリーダーの上限を超えています",
            ],
            Code::HpglUnsupportedGeometry => [
                "a plot command that changes what is cut is not followed",
                "no se sigue una orden del trazado que cambia lo que se corta",
                "un comando del tracciato che cambia ciò che viene tagliato non è seguito",
                "ein Plotbefehl, der ändert, was geschnitten wird, wird nicht befolgt",
                "une commande de tracé qui change ce qui est découpé n'est pas suivie",
                "não é seguido um comando do traçado que muda o que é cortado",
                "未执行一个会改变切割内容的绘图命令",
                "切削内容を変えるプロットコマンドは実行されません",
            ],
            Code::HpglScaling => [
                "the scaling of the plot cannot be applied as it is written",
                "la escala del trazado no se puede aplicar como está escrita",
                "la scala del tracciato non può essere applicata come è scritta",
                "die Skalierung des Plots kann nicht wie angegeben angewendet werden",
                "la mise à l'échelle du tracé ne peut pas être appliquée telle qu'elle est écrite",
                "não é possível aplicar a escala do traçado tal como está escrita",
                "无法按照文件中的写法应用绘图缩放",
                "プロットの拡大縮小を記述どおりに適用できません",
            ],
            Code::NcdFormatAssumed => [
                "the format of the coordinates is supposed and the scale may be wrong",
                "el formato de las coordenadas se supone y la escala puede ser errónea",
                "il formato delle coordinate è presunto e la scala può essere errata",
                "das Koordinatenformat wird angenommen und der Maßstab kann falsch sein",
                "le format des coordonnées est supposé et l'échelle peut être fausse",
                "o formato das coordenadas é assumido e a escala pode estar errada",
                "坐标格式按假定读取，比例可能错误",
                "座標の形式は推定のため、縮尺が誤っている可能性があります",
            ],
            Code::GerberUnsupported => [
                "a Gerber statement that changes the outline is not followed",
                "no se sigue una instrucción Gerber que cambia el contorno",
                "un'istruzione Gerber che cambia il contorno non è seguita",
                "eine Gerber-Anweisung, die den Umriss ändert, wird nicht befolgt",
                "une instruction Gerber qui change le contour n'est pas suivie",
                "não é seguida uma instrução Gerber que muda o contorno",
                "未执行一条会改变外形的 Gerber 语句",
                "外形を変える Gerber の命令は実行されません",
            ],
            Code::GerberNoUnits => [
                "the Gerber file declares no unit (MO, G70 or G71)",
                "el archivo Gerber no declara ninguna unidad (MO, G70 o G71)",
                "il file Gerber non dichiara alcuna unità (MO, G70 o G71)",
                "die Gerber-Datei gibt keine Einheit an (MO, G70 oder G71)",
                "le fichier Gerber ne déclare aucune unité (MO, G70 ou G71)",
                "o ficheiro Gerber não declara nenhuma unidade (MO, G70 ou G71)",
                "Gerber 文件没有声明单位 (MO、G70 或 G71)",
                "Gerber ファイルに単位の宣言 (MO、G70、G71) がありません",
            ],
        };
        row[lang.index()]
    }
}

/// A problem found when reading a file: its code, where it is and the piece of text it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError {
    pub code: Code,
    /// The line, counted from 1; `None` when the problem is about the whole file.
    pub line: Option<usize>,
    /// The column in characters, counted from 1; `None` when the problem is not at a place of the line.
    pub column: Option<usize>,
    /// The text the problem is about (the line, the field); empty when there is none.
    pub detail: String,
}

impl FormatError {
    /// The error with the words of a language: `EH3D-FORMATS-001 línea 3 columna 1: ...`.
    pub fn localized(&self, lang: Language) -> String {
        let (line_word, column_word) = PLACE[lang.index()];
        let mut out = self.code.id();
        if let Some(line) = self.line {
            out.push_str(&format!(" {line_word} {line}"));
            if let Some(column) = self.column {
                out.push_str(&format!(" {column_word} {column}"));
            }
        }
        out.push_str(": ");
        out.push_str(self.code.message(lang));
        if !self.detail.is_empty() {
            out.push_str(&format!(" {:?}", self.detail));
        }
        out
    }
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.localized(Language::En))
    }
}

impl std::error::Error for FormatError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_codes_keep_their_numbers() {
        let ids: Vec<String> = Code::ALL.iter().map(|c| c.id()).collect();
        assert_eq!(
            ids,
            [
                "EH3D-FORMATS-001",
                "EH3D-FORMATS-002",
                "EH3D-FORMATS-003",
                "EH3D-FORMATS-004",
                "EH3D-FORMATS-005",
                "EH3D-FORMATS-006",
                "EH3D-FORMATS-007",
                "EH3D-FORMATS-008",
                "EH3D-FORMATS-009",
                "EH3D-FORMATS-010",
                "EH3D-FORMATS-011",
                "EH3D-FORMATS-012",
                "EH3D-FORMATS-013",
                "EH3D-FORMATS-014",
                "EH3D-FORMATS-015",
                "EH3D-FORMATS-016",
                "EH3D-FORMATS-017",
                "EH3D-FORMATS-018",
                "EH3D-FORMATS-019"
            ]
        );
    }

    #[test]
    fn every_code_is_told_in_the_eight_languages() {
        for code in Code::ALL {
            let english = code.message(Language::En);
            for lang in Language::ALL {
                let words = code.message(lang);
                assert!(!words.trim().is_empty(), "{code:?} in {lang:?}");
                if lang != Language::En {
                    assert_ne!(words, english, "{code:?} in {lang:?}");
                }
            }
        }
        // the Portuguese of Portugal says ficheiro, not the Brazilian arquivo
        assert!(Code::NcdBadLine.message(Language::Pt).contains("ficheiro"));
    }

    #[test]
    fn the_place_and_the_words_are_written_in_the_language_asked() {
        let e = FormatError {
            code: Code::NcdBadLine,
            line: Some(3),
            column: Some(2),
            detail: "T1Cx".into(),
        };
        assert_eq!(
            e.to_string(),
            "EH3D-FORMATS-001 line 3 column 2: a line of the drill file cannot be read \"T1Cx\""
        );
        assert_eq!(
            e.localized(Language::Es),
            "EH3D-FORMATS-001 línea 3 columna 2: no se puede leer una línea del archivo de taladros \"T1Cx\""
        );
        let whole = FormatError {
            code: Code::DxfEmpty,
            line: None,
            column: None,
            detail: String::new(),
        };
        assert_eq!(
            whole.to_string(),
            "EH3D-FORMATS-004: the drawing file is empty"
        );
    }

    #[test]
    fn a_language_is_found_by_its_code_and_a_variant_by_its_main_language() {
        assert_eq!(Language::from_code("de"), Some(Language::De));
        assert_eq!(Language::from_code("pt-br"), Some(Language::Pt));
        assert_eq!(Language::from_code("FR_ca"), Some(Language::Fr));
        assert_eq!(Language::from_code("xx"), None);
    }
}
