// =============================================================================
// EH3D-COMMON - crates/tools/src/i18n.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The titles of the codes of the crate in the eight languages of the suite (en, es, de, fr, it, ja,
//! zh and pt, the last one of Portugal). The translations have not been reviewed by native speakers.

use eh3d_i18n::Lang;

use crate::error::ToolsCode;

/// The eight texts of a code, in the order of [`Lang::ALL`].
pub fn words(code: ToolsCode) -> [&'static str; 8] {
    match code {
        ToolsCode::Parse => [
            "Data file not valid",
            "Archivo de datos no válido",
            "Datendatei ungültig",
            "Fichier de données non valide",
            "File di dati non valido",
            "データファイルが無効です",
            "数据文件无效",
            "Ficheiro de dados inválido",
        ],
        ToolsCode::SchemaVersion => [
            "Schema version not supported",
            "Versión de esquema no admitida",
            "Schemaversion nicht unterstützt",
            "Version de schéma non prise en charge",
            "Versione dello schema non supportata",
            "未対応のスキーマバージョンです",
            "不支持的架构版本",
            "Versão do esquema não suportada",
        ],
        ToolsCode::DuplicateId => [
            "Duplicate identifier",
            "Identificador duplicado",
            "Doppelter Bezeichner",
            "Identifiant en double",
            "Identificatore duplicato",
            "識別子が重複しています",
            "标识符重复",
            "Identificador duplicado",
        ],
        ToolsCode::OutOfRange => [
            "Value out of range",
            "Valor fuera de rango",
            "Wert außerhalb des Bereichs",
            "Valeur hors plage",
            "Valore fuori intervallo",
            "値が範囲外です",
            "数值超出范围",
            "Valor fora do intervalo",
        ],
        ToolsCode::Text => [
            "Text not accepted",
            "Texto no admitido",
            "Text nicht zulässig",
            "Texte non accepté",
            "Testo non accettato",
            "受け付けられないテキストです",
            "文本不被接受",
            "Texto não aceite",
        ],
        ToolsCode::TooLarge => [
            "File too large",
            "Archivo demasiado grande",
            "Datei zu groß",
            "Fichier trop volumineux",
            "File troppo grande",
            "ファイルが大きすぎます",
            "文件过大",
            "Ficheiro demasiado grande",
        ],
        ToolsCode::Import => [
            "Line of the imported file refused",
            "Línea del archivo importado rechazada",
            "Zeile der importierten Datei abgelehnt",
            "Ligne du fichier importé refusée",
            "Riga del file importato rifiutata",
            "インポートしたファイルの行が拒否されました",
            "导入文件的某一行被拒绝",
            "Linha do ficheiro importado recusada",
        ],
        ToolsCode::Inconsistent => [
            "Values contradict each other",
            "Los valores se contradicen",
            "Werte widersprechen sich",
            "Les valeurs se contredisent",
            "I valori si contraddicono",
            "値が互いに矛盾しています",
            "数值相互矛盾",
            "Os valores contradizem-se",
        ],
    }
}

impl ToolsCode {
    /// The title of the code in a language.
    pub fn title_in(self, lang: Lang) -> &'static str {
        lang.pick(&words(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_has_its_eight_titles() {
        let table: Vec<[&str; 8]> = ToolsCode::ALL.iter().map(|c| words(*c)).collect();
        eh3d_i18n::check_table(&table).unwrap();
    }

    #[test]
    fn the_title_follows_the_language() {
        assert_eq!(
            ToolsCode::Parse.title_in(Lang::Es),
            "Archivo de datos no válido"
        );
        assert_eq!(
            ToolsCode::Parse.title_in(Lang::Pt),
            "Ficheiro de dados inválido"
        );
    }
}
