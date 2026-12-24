// =============================================================================
// @PROJECT@ - core/screen_net_text.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - core/screen_net_text.hpp: the texts of the network card of the settings page in the eight languages (the order of lang.hpp: en, es, it, de, fr, pt, zh, ja).
// Every character must be in the fonts of the screen (tools/make_locales.py --check).
#pragma once

#include <array>
#include <cstddef>
#include <string>

#include "lang.hpp"
#include "screen_net.hpp"

namespace hmi {
namespace net {

enum class N : unsigned { NoRadio, NotSet, Joining, Joined, Failed, SetUp, Name, Password, Save, Forget, Cancel, BadName, BadPassword, Count };

inline const Row& net_row(N n) {
    static const std::array<Row, static_cast<std::size_t>(N::Count)> rows = {{
        {"This firmware has no network.", "Este firmware no tiene red.", "Questo firmware non ha rete.", "Diese Firmware hat kein Netzwerk.", "Ce firmware n'a pas de réseau.", "Este firmware não tem rede.", "此固件没有网络。", "このファームウェアにはネットワークがありません。"},
        {"No network set.", "Sin red configurada.", "Nessuna rete impostata.", "Kein Netzwerk eingestellt.", "Aucun réseau réglé.", "Sem rede definida.", "未设置网络。", "ネットワーク未設定。"},
        {"Connecting", "Conectando", "Connessione in corso", "Verbindung wird aufgebaut", "Connexion en cours", "A ligar", "正在连接", "接続中"},
        {"Connected", "Conectado", "Connesso", "Verbunden", "Connecté", "Ligado", "已连接", "接続済み"},
        {"No connection", "Sin conexión", "Nessuna connessione", "Keine Verbindung", "Pas de connexion", "Sem ligação", "无连接", "接続なし"},
        {"Set up", "Configurar", "Imposta", "Einrichten", "Configurer", "Configurar", "设置", "設定"},
        {"Network name", "Nombre de la red", "Nome della rete", "Netzwerkname", "Nom du réseau", "Nome da rede", "网络名称", "ネットワーク名"},
        {"Password", "Contraseña", "Password", "Passwort", "Mot de passe", "Palavra-passe", "密码", "パスワード"},
        {"Save", "Guardar", "Salva", "Speichern", "Enregistrer", "Guardar", "保存", "保存"},
        {"Forget", "Olvidar", "Dimentica", "Vergessen", "Oublier", "Esquecer", "删除", "削除"},
        {"Cancel", "Cancelar", "Annulla", "Abbrechen", "Annuler", "Cancelar", "取消", "キャンセル"},
        {"Network name: 1 to 32 bytes.", "Nombre de la red: de 1 a 32 bytes.", "Nome della rete: da 1 a 32 byte.", "Netzwerkname: 1 bis 32 Byte.", "Nom du réseau : 1 à 32 octets.", "Nome da rede: de 1 a 32 bytes.", "网络名称：1 到 32 字节。", "ネットワーク名：1-32 バイト。"},
        {"Password: 8 to 63 characters, or none.", "Contraseña: de 8 a 63 caracteres, o ninguna.", "Password: da 8 a 63 caratteri, o nessuna.", "Passwort: 8 bis 63 Zeichen oder keines.", "Mot de passe : 8 à 63 caractères, ou aucun.", "Palavra-passe: de 8 a 63 caracteres, ou nenhuma.", "密码：8 到 63 个字符，或留空。", "パスワード：8-63 文字、または空欄。"},
    }};
    return rows[static_cast<std::size_t>(n)];
}

inline const char* net_text(N n, Lang l) { return pick(net_row(n), l); }

/// The line of the card: what the network is doing, with its name and the address when there is one.
inline std::string status_line(Status s, const std::string& name, const std::string& address, Lang l) {
    if (s == Status::NoRadio) return net_text(N::NoRadio, l);
    if (s == Status::NotSet) return net_text(N::NotSet, l);
    std::string out = net_text(s == Status::Joined ? N::Joined : s == Status::Joining ? N::Joining : N::Failed, l);
    out += ": " + name;
    if (s == Status::Joined && !address.empty()) out += "  " + address;
    return "Wi-Fi  " + out;
}

}  // namespace net
}  // namespace hmi
