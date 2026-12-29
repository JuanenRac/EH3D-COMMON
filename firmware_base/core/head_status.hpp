// =============================================================================
// @PROJECT@ - core/head_status.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - core/head_status.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
// The head of a pick and place machine as EH3D-SERVER reports it, READ ONLY: the health of the head node (`GET /api/v1/pnp/nodes`), its paste dispenser and its actuators
// (`GET /api/v1/pnp/nodes/:id/outputs`, only while the server has `pnp_head_outputs_enabled`). The screen only reads: there is no request here that switches anything on or off.
#pragma once

#include <cstdio>
#include <string>
#include <vector>

#include "lang.hpp"
#include "server_link.hpp"

namespace hmi {

inline Request pnp_nodes_request() { return {"GET", "/api/v1/pnp/nodes", ""}; }
inline Request head_outputs_request(const std::string& node) { return {"GET", "/api/v1/pnp/nodes/" + path_id(node) + "/outputs", ""}; }

struct HeadActuator {
    int id = 0;
    int percent = 0;
};

struct HeadOutputs {
    bool known = false;  // the server gave them (it does not while its switch is off)
    bool dispenser_configured = false;
    std::string phase;  // `idle`, `pulsing`, `retracting` or `priming`
    long pulses = 0;
    std::vector<HeadActuator> actuators;  // only the ones the node has set up
};

struct HeadView {
    bool known = false;  // the machine has a head node
    std::string id, name, health;
    bool ready = false;
    HeadOutputs outputs;
};

/// The head node of `machine` in the answer of `pnp_nodes_request` (the first one that is switched on); false when the text is not that list or the machine has none.
inline bool parse_head_node(const std::string& body, const std::string& machine, HeadView& out) {
    Json j;
    if (machine.empty() || !parse_json(body, j) || j.type != Json::Type::Object) return false;
    const Json* list = j.get("nodes");
    if (!list || list->type != Json::Type::Array) return false;
    for (const Json& n : list->a) {
        if (n.type != Json::Type::Object || n.str("kind") != "head" || n.str("machine") != machine || n.str("id").empty()) continue;
        const Json* enabled = n.get("enabled");
        if (enabled && enabled->type == Json::Type::Bool && !enabled->b) continue;
        HeadView v;
        v.known = true;
        v.id = n.str("id");
        for (const char c : n.str("name")) {
            if (static_cast<unsigned char>(c) >= 0x20) v.name += c;
        }
        if (v.name.size() > 24) {
            std::size_t cut = 24;
            while (cut > 0 && (static_cast<unsigned char>(v.name[cut]) & 0xC0) == 0x80) --cut;  // no half character at the cut
            v.name.resize(cut);
        }
        v.health = n.str("health");
        const Json* ready = n.get("ready");
        v.ready = ready && ready->type == Json::Type::Bool && ready->b;
        out = std::move(v);
        return true;
    }
    return false;
}

/// The answer of `head_outputs_request`; false when it is not that (nothing is half understood).
inline bool parse_head_outputs(const std::string& body, HeadOutputs& out) {
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return false;
    const Json* d = j.get("dispenser");
    const Json* a = j.get("actuators");
    if (!d || d->type != Json::Type::Object || !a || a->type != Json::Type::Array) return false;
    const Json* configured = d->get("configured");
    if (!configured || configured->type != Json::Type::Bool) return false;
    HeadOutputs o;
    o.known = true;
    o.dispenser_configured = configured->b;
    o.phase = d->str("phase");
    o.pulses = d->int_in("pulses", 0, 1000000000L);
    for (const Json& x : a->a) {
        if (x.type != Json::Type::Object || o.actuators.size() >= 4) continue;
        const Json* on = x.get("configured");
        const long id = x.int_in("id", 0, 100);
        if (!on || on->type != Json::Type::Bool || !on->b || id < 1 || id > 4) continue;
        o.actuators.push_back({static_cast<int>(id), static_cast<int>(x.int_in("percent", 0, 100))});
    }
    out = std::move(o);
    return true;
}

// The words, in the order of lang.hpp: en, es, it, de, fr, pt, zh, ja.
enum class HeadWord : unsigned {
    Head, Dispenser, Actuators, Pulses, NotSetUp, Idle, Pulsing, Retracting, Priming,
    Ready, Warning, Fault, SafeState, Unknown, Silent, Unreachable, Refused, Off,
    Count
};

inline const Row& head_row(HeadWord w) {
    static const std::array<Row, static_cast<std::size_t>(HeadWord::Count)> rows = {{
        {"Head", "Cabezal", "Testa", "Kopf", "Tête", "Cabeça", "刀头", "ヘッド"},
        {"Dispenser", "Dosificador", "Dosatore", "Dosierer", "Doseur", "Doseador", "点胶器", "ディスペンサー"},
        {"Actuators", "Actuadores", "Attuatori", "Aktoren", "Actionneurs", "Atuadores", "执行器", "アクチュエーター"},
        {"pulses", "pulsos", "impulsi", "Impulse", "impulsions", "impulsos", "次数", "回数"},
        {"not set up", "sin configurar", "non configurato", "nicht eingerichtet", "non configuré", "por configurar", "未配置", "未設定"},
        {"idle", "en reposo", "fermo", "in Ruhe", "au repos", "em repouso", "空闲", "待機中"},
        {"dosing", "dosificando", "in erogazione", "dosiert", "dosage en cours", "a dosear", "点胶中", "塗布中"},
        {"retracting", "retrayendo", "in ritrazione", "Rückzug", "en rétraction", "a retrair", "回抽中", "引き戻し中"},
        {"priming", "cebando", "in adescamento", "Entlüften", "amorçage en cours", "a escorvar", "排气中", "充填中"},
        {"ready", "listo", "pronta", "bereit", "prête", "pronta", "就绪", "準備完了"},
        {"warning", "aviso", "avviso", "Warnung", "avertissement", "aviso", "警告", "警告"},
        {"fault", "fallo", "guasto", "Fehler", "défaut", "falha", "故障", "故障"},
        {"safe state", "en estado seguro", "in stato sicuro", "sicherer Zustand", "en état sûr", "em estado seguro", "安全状态", "安全状態"},
        {"unknown", "desconocido", "sconosciuto", "unbekannt", "inconnu", "desconhecido", "未知", "不明"},
        {"no answer", "no responde", "non risponde", "antwortet nicht", "ne répond pas", "não responde", "无响应", "応答なし"},
        {"unreachable", "inalcanzable", "irraggiungibile", "nicht erreichbar", "injoignable", "inacessível", "无法连接", "接続不可"},
        {"refused", "rechazado", "rifiutato", "abgelehnt", "refusé", "recusado", "被拒绝", "拒否"},
        {"off", "desactivado", "disattivato", "aus", "désactivé", "desligado", "已停用", "無効"},
    }};
    return rows[static_cast<std::size_t>(w)];
}

inline const char* head_word(HeadWord w, Lang l) { return pick(head_row(w), l); }

/// The word of the health of a node as the server says it; a word the screen does not know reads as unknown (never as ready).
inline HeadWord head_health_word(const std::string& health) {
    if (health == "ok") return HeadWord::Ready;
    if (health == "warn") return HeadWord::Warning;
    if (health == "fail") return HeadWord::Fault;
    if (health == "safe") return HeadWord::SafeState;
    if (health == "silent") return HeadWord::Silent;
    if (health == "unreachable") return HeadWord::Unreachable;
    if (health == "refused") return HeadWord::Refused;
    if (health == "disabled") return HeadWord::Off;
    return HeadWord::Unknown;
}

inline HeadWord head_phase_word(const std::string& phase) {
    if (phase == "idle") return HeadWord::Idle;
    if (phase == "pulsing") return HeadWord::Pulsing;
    if (phase == "retracting") return HeadWord::Retracting;
    if (phase == "priming") return HeadWord::Priming;
    return HeadWord::Unknown;
}

/// The lines of the head for the machine page; empty when the machine has no head node.
inline std::string head_text(const HeadView& v, Lang l) {
    if (!v.known) return "";
    std::string text = head_word(HeadWord::Head, l);
    if (!v.name.empty()) text += " " + v.name;
    text += std::string(": ") + head_word(head_health_word(v.health), l);
    if (!v.outputs.known) return text;
    text += std::string("\n") + head_word(HeadWord::Dispenser, l) + ": ";
    if (!v.outputs.dispenser_configured) {
        text += head_word(HeadWord::NotSetUp, l);
    } else {
        text += std::string(head_word(head_phase_word(v.outputs.phase), l)) + " (" + head_word(HeadWord::Pulses, l) + " " + std::to_string(v.outputs.pulses) + ")";
    }
    if (!v.outputs.actuators.empty()) {
        text += std::string("\n") + head_word(HeadWord::Actuators, l) + ":";
        for (const HeadActuator& a : v.outputs.actuators) {
            char part[24];
            std::snprintf(part, sizeof part, " %d=%d%%", a.id, a.percent);
            text += part;
        }
    }
    return text;
}

}  // namespace hmi
