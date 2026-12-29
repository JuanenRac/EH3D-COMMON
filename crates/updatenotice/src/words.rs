// =============================================================================
// EH3D-COMMON - crates/updatenotice/src/words.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The words of the notice in the eight languages.

use eh3d_i18n::{fill, Lang};

/// The words of the switch that turns the notice on.
pub const SWITCH: [&str; 8] = [
    "Tell me about new versions",
    "Avisarme de versiones nuevas",
    "Über neue Versionen informieren",
    "M'informer des nouvelles versions",
    "Avvisami delle nuove versioni",
    "新しいバージョンを知らせる",
    "有新版本时通知我",
    "Avisar-me de novas versões",
];

/// What the switch does and what is sent.
pub const EXPLAIN: [&str; 8] = [
    "When on, the program asks GitHub for the latest published version and checks its signature. Nothing about you or your files is sent, and nothing is downloaded to install.",
    "Si está activo, el programa pregunta a GitHub cuál es la última versión publicada y comprueba su firma. No se envía nada sobre usted ni sobre sus archivos, y no se descarga nada para instalar.",
    "Wenn aktiv, fragt das Programm bei GitHub nach der neuesten veröffentlichten Version und prüft deren Signatur. Es wird nichts über Sie oder Ihre Dateien gesendet und nichts zum Installieren heruntergeladen.",
    "Lorsqu'elle est active, le programme demande à GitHub la dernière version publiée et vérifie sa signature. Rien sur vous ni sur vos fichiers n'est envoyé, et rien n'est téléchargé pour être installé.",
    "Se attivo, il programma chiede a GitHub l'ultima versione pubblicata e ne controlla la firma. Non viene inviato nulla su di voi o sui vostri file e non viene scaricato nulla da installare.",
    "有効にすると、GitHub に最新の公開バージョンを問い合わせ、その署名を確認します。利用者やファイルに関する情報は送信されず、インストール用のダウンロードもしません。",
    "启用后，程序向 GitHub 查询最新发布的版本并校验其签名。不会发送任何关于您或您的文件的信息，也不会下载任何安装内容。",
    "Quando ativo, o programa pergunta ao GitHub qual é a última versão publicada e verifica a sua assinatura. Não é enviado nada sobre si nem sobre os seus ficheiros, e nada é transferido para instalar.",
];

/// The notice itself; `{0}` is the version and `{1}` the address of the releases.
pub const AVAILABLE: [&str; 8] = [
    "Version {0} is available: {1}",
    "Está disponible la versión {0}: {1}",
    "Version {0} ist verfügbar: {1}",
    "La version {0} est disponible : {1}",
    "È disponibile la versione {0}: {1}",
    "バージョン {0} が公開されています: {1}",
    "版本 {0} 已发布：{1}",
    "Está disponível a versão {0}: {1}",
];

/// The words of the switch.
pub fn switch(lang: Lang) -> &'static str {
    lang.pick(&SWITCH)
}

/// The explanation of the switch.
pub fn explain(lang: Lang) -> &'static str {
    lang.pick(&EXPLAIN)
}

/// The notice of the version `version`, published at `page`.
pub fn available(lang: Lang, version: &str, page: &str) -> String {
    fill(lang.pick(&AVAILABLE), &[version, page])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_has_its_eight_languages() {
        assert_eq!(
            eh3d_i18n::check_table(&[SWITCH, EXPLAIN, AVAILABLE]),
            Ok(())
        );
        assert_eq!(
            available(Lang::En, "1.0.0", "p"),
            "Version 1.0.0 is available: p"
        );
    }
}
