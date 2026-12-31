// =============================================================================
// @PROJECT@ - core/server_link.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - core/server_link.hpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
// The screen is one more client of EH3D-SERVER, like the desktop programs: it reads the fleet (every machine, its station, its job and how
// far it has got), sends the file of the microSD card as a job and starts, confirms or cancels a job. This file builds the requests and
// reads the answers; the sockets are the firmware's (main/server_link.cpp), so all of the rest is tested on a computer.
#pragma once

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <map>
#include <string>
#include <vector>

#include "rack.hpp"

namespace hmi {

// ---- a small JSON reader: objects, arrays, strings, numbers, booleans and null; enough for the answers of the server -------------------------

struct Json {
    enum class Type { Null, Bool, Number, String, Array, Object } type = Type::Null;
    bool b = false;
    double n = 0;
    std::string s;
    std::vector<Json> a;
    std::map<std::string, Json> o;

    const Json* get(const std::string& key) const {
        auto it = o.find(key);
        return it == o.end() ? nullptr : &it->second;
    }
    std::string str(const std::string& key, const std::string& fallback = "") const {
        const Json* v = get(key);
        return v && v->type == Type::String ? v->s : fallback;
    }
    double num(const std::string& key, double fallback = 0) const {
        const Json* v = get(key);
        return v && v->type == Type::Number ? v->n : fallback;
    }
    /// A whole number from `lo` to `hi`: the value of the server is brought into the range BEFORE it becomes an integer (a number out of range, 1e99 or infinite, is undefined behaviour
    /// when converted), and one that is not a number gives `fallback`.
    long int_in(const std::string& key, long lo, long hi, long fallback = 0) const {
        const double d = num(key, static_cast<double>(fallback));
        if (!(d == d)) return fallback;
        if (d <= static_cast<double>(lo)) return lo;
        if (d >= static_cast<double>(hi)) return hi;
        return static_cast<long>(d);
    }
};

namespace detail {

struct Reader {
    const std::string& t;
    std::size_t i = 0;
    int depth = 0;
    bool ok = true;

    void ws() {
        while (i < t.size() && (t[i] == ' ' || t[i] == '\t' || t[i] == '\n' || t[i] == '\r')) ++i;
    }
    bool lit(const char* w) {
        std::size_t n = std::char_traits<char>::length(w);
        if (t.compare(i, n, w) == 0) { i += n; return true; }
        return false;
    }
    std::string string() {
        std::string out;
        ++i;  // the opening quote
        while (i < t.size() && t[i] != '"') {
            char c = t[i++];
            if (c == '\\' && i < t.size()) {
                char e = t[i++];
                switch (e) {
                    case 'n': out += '\n'; break;
                    case 't': out += '\t'; break;
                    case 'r': out += '\r'; break;
                    case 'b': out += '\b'; break;
                    case 'f': out += '\f'; break;
                    case 'u': {
                        // a code point of the basic plane, written as UTF-8
                        if (i + 4 > t.size()) { ok = false; return out; }
                        unsigned cp = 0;
                        for (int k = 0; k < 4; ++k) {
                            char h = t[i++];
                            cp <<= 4;
                            if (h >= '0' && h <= '9') cp |= static_cast<unsigned>(h - '0');
                            else if (h >= 'a' && h <= 'f') cp |= static_cast<unsigned>(h - 'a' + 10);
                            else if (h >= 'A' && h <= 'F') cp |= static_cast<unsigned>(h - 'A' + 10);
                            else { ok = false; return out; }
                        }
                        if (cp < 0x80) out += static_cast<char>(cp);
                        else if (cp < 0x800) { out += static_cast<char>(0xC0 | (cp >> 6)); out += static_cast<char>(0x80 | (cp & 0x3F)); }
                        else { out += static_cast<char>(0xE0 | (cp >> 12)); out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F)); out += static_cast<char>(0x80 | (cp & 0x3F)); }
                        break;
                    }
                    default: out += e;  // `"`, `\` and `/`
                }
            } else {
                out += c;
            }
        }
        if (i >= t.size()) { ok = false; return out; }
        ++i;  // the closing quote
        return out;
    }
    Json value() {
        Json v;
        ws();
        if (i >= t.size() || ++depth > 32) { ok = false; return v; }
        char c = t[i];
        if (c == '{') {
            v.type = Json::Type::Object;
            ++i;
            ws();
            if (i < t.size() && t[i] == '}') { ++i; --depth; return v; }
            while (ok) {
                ws();
                if (i >= t.size() || t[i] != '"') { ok = false; break; }
                std::string k = string();
                ws();
                if (i >= t.size() || t[i] != ':') { ok = false; break; }
                ++i;
                v.o[k] = value();
                ws();
                if (i < t.size() && t[i] == ',') { ++i; continue; }
                if (i < t.size() && t[i] == '}') { ++i; break; }
                ok = false;
            }
        } else if (c == '[') {
            v.type = Json::Type::Array;
            ++i;
            ws();
            if (i < t.size() && t[i] == ']') { ++i; --depth; return v; }
            while (ok) {
                v.a.push_back(value());
                ws();
                if (i < t.size() && t[i] == ',') { ++i; continue; }
                if (i < t.size() && t[i] == ']') { ++i; break; }
                ok = false;
            }
        } else if (c == '"') {
            v.type = Json::Type::String;
            v.s = string();
        } else if (lit("true")) {
            v.type = Json::Type::Bool;
            v.b = true;
        } else if (lit("false")) {
            v.type = Json::Type::Bool;
        } else if (lit("null")) {
            v.type = Json::Type::Null;
        } else {
            std::size_t j = i;
            while (j < t.size() && (t[j] == '-' || t[j] == '+' || t[j] == '.' || t[j] == 'e' || t[j] == 'E' || (t[j] >= '0' && t[j] <= '9'))) ++j;
            if (j == i) { ok = false; return v; }
            v.type = Json::Type::Number;
            v.n = std::strtod(t.substr(i, j - i).c_str(), nullptr);
            i = j;
        }
        --depth;
        return v;
    }
};

}  // namespace detail

/// Reads a JSON text; false when it is not one (or nests more than 32 levels).
inline bool parse_json(const std::string& text, Json& out) {
    detail::Reader r{text};
    Json v = r.value();
    r.ws();
    if (!r.ok || r.i != text.size()) return false;
    out = std::move(v);
    return true;
}

/// A string as JSON text, with its quotes.
inline std::string json_quote(const std::string& s) {
    std::string out = "\"";
    for (unsigned char c : s) {
        switch (c) {
            case '"': out += "\\\""; break;
            case '\\': out += "\\\\"; break;
            case '\n': out += "\\n"; break;
            case '\r': out += "\\r"; break;
            case '\t': out += "\\t"; break;
            default:
                if (c < 0x20) { char b[8]; std::snprintf(b, sizeof b, "\\u%04x", c); out += b; }
                else out += static_cast<char>(c);
        }
    }
    return out + "\"";
}

// ---- the requests and the answers ----------------------------------------------------------------------------------------------------------

struct Request {
    std::string method;
    std::string path;
    std::string body;  // JSON text, empty for none
};

struct Response {
    int status = 0;
    std::string body;
};

/// Whether a text is an entity tag the screen sends back or keeps: a quoted run of printable characters (`"abc"`, or weak `W/"abc"`), 3 to 100 characters, nothing that could end the line
/// of a header.
inline bool etag_ok(const std::string& t) {
    const std::size_t from = t.compare(0, 2, "W/") == 0 ? 2 : 0;
    if (t.size() < from + 3 || t.size() > 100 || t[from] != '"' || t.back() != '"') return false;
    for (std::size_t i = from + 1; i + 1 < t.size(); ++i)
        if (t[i] < 0x21 || t[i] > 0x7e || t[i] == '"') return false;
    return true;
}

/// Why a call to the server did not come back with an answer (the screen says it in the language of the operator: see status.hpp).
enum class CallError { None, NoServer, Client, TooLong, Broke, Send, NoAnswer };

/// Who the screen says it is in every request (`name/version`, for example `@project-@/0.0.5`): the server can tell the screens apart in its log.
inline std::string client_id(const std::string& name, const std::string& version) { return version.empty() ? name : name + "/" + version; }

/// The request as the text that goes on the wire; the token of the screen goes as a bearer token, and `client` (see `client_id`) as User-Agent and X-EH3D-Client. `if_none_match` is the ETag of
/// the answer the screen holds for a GET (`If-None-Match`; a `304` then comes back with no body); it goes only when it is a tag (`etag_ok`).
inline std::string wire(const Request& r, const std::string& host, const std::string& token, const std::string& client = "", const std::string& if_none_match = "") {
    std::string s = r.method + " " + r.path + " HTTP/1.1\r\nHost: " + host + "\r\nAuthorization: Bearer " + token + "\r\nConnection: close\r\n";
    if (!client.empty()) s += "User-Agent: " + client + "\r\nX-EH3D-Client: " + client + "\r\n";
    if (r.method == "GET" && etag_ok(if_none_match)) s += "If-None-Match: " + if_none_match + "\r\n";
    if (!r.body.empty()) s += "Content-Type: application/json\r\nContent-Length: " + std::to_string(r.body.size()) + "\r\n";
    return s + "\r\n" + r.body;
}

/// Reads the answer: the status and the body (cut at Content-Length when it is there). False while the answer is not whole yet.
inline bool parse_response(const std::string& raw, Response& out, std::string* etag = nullptr) {
    std::size_t split = raw.find("\r\n\r\n");
    if (split == std::string::npos || raw.compare(0, 5, "HTTP/") != 0) return false;
    std::size_t sp = raw.find(' ');
    if (sp == std::string::npos || sp + 4 > raw.size()) return false;
    int status = std::atoi(raw.substr(sp + 1, 3).c_str());
    if (status < 100 || status > 599) return false;
    std::string head = raw.substr(0, split);
    std::string body = raw.substr(split + 4);
    const std::string original_head = head;
    for (char& c : head)
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
    std::size_t cl = head.find("content-length:");
    if (cl != std::string::npos) {
        std::size_t want = static_cast<std::size_t>(std::strtoul(head.c_str() + cl + 15, nullptr, 10));
        if (body.size() < want) return false;
        body.resize(want);
    }
    out.status = status;
    out.body = body;
    if (etag != nullptr) etag->clear();
    const std::size_t et = head.find("\r\netag:");
    if (etag != nullptr && et != std::string::npos) {
        std::size_t from = et + 7, to = original_head.find("\r\n", from);
        if (to == std::string::npos) to = original_head.size();
        while (from < to && original_head[from] == ' ') ++from;
        while (to > from && original_head[to - 1] == ' ') --to;
        const std::string tag = original_head.substr(from, to - from);
        if (etag_ok(tag)) *etag = tag;
    }
    return true;
}

/// The error of the server as one line (`unauthorized: no token`), or the status when the body says nothing.
inline std::string error_line(const Response& r) {
    Json j;
    if (parse_json(r.body, j) && j.type == Json::Type::Object) {
        std::string e = j.str("error"), d = j.str("detail");
        if (!e.empty()) return d.empty() ? e : e + ": " + d;
    }
    return "HTTP " + std::to_string(r.status);
}

inline Request fleet_request() { return {"GET", "/api/v1/fleet", ""}; }

/// The health check of the server: open to anyone (no token is needed), so it is the first request after a start or after the link was lost.
inline Request health_request() { return {"GET", "/api/v1/health", ""}; }

/// Whether the token of the server goes with a request: every request except the health check, which is asked before anybody is known to be an EH3D server and must not hand the token to
/// whatever answers on that address, and the login, which is the way to get a token (it carries the name and the password instead).
inline bool request_carries_token(const Request& r) { return r.path != "/api/v1/health" && r.path != "/api/v1/auth/login"; }

/// What the health check says about whoever answered: nobody (`Silent`), something that is not an EH3D server (`NotEh3d`: another service on that address, a proxy page, a router), a server
/// that says it is not well (`Degraded`) or a server that is well (`Ok`). `reached` says whether any answer came.
enum class Health { Silent, NotEh3d, Degraded, Ok };

inline Health classify_health(bool reached, const Response& r) {
    if (!reached) return Health::Silent;
    Json j;
    if (r.status != 200 || !parse_json(r.body, j) || j.type != Json::Type::Object || j.str("name") != "eh3d-server") return Health::NotEh3d;
    return j.str("status") == "ok" ? Health::Ok : Health::Degraded;
}

/// Whether a request is the stop of a machine or the cancel of a job: the orders that are tried whoever answers on the address.
inline bool is_stop_order(const Request& r) {
    if (r.method != "POST") return false;
    auto ends = [&r](const std::string& tail) { return r.path.size() >= tail.size() && r.path.compare(r.path.size() - tail.size(), tail.size(), tail) == 0; };
    return ends("/stop") || ends("/cancel") || ends("/emergency-stop");
}

/// Whether a request is the emergency stop of a machine of a plugin of the server (`POST /work/machines/:id/emergency-stop`).
inline bool is_work_emergency_stop(const Request& r) {
    static const std::string tail = "/emergency-stop";
    return r.method == "POST" && r.path.size() > tail.size() && r.path.compare(r.path.size() - tail.size(), tail.size(), tail) == 0;
}

/// Whether the link sends `r` while the last verdict of the health check is `verdict`. After `NotEh3d` (something else answers on the address) or `Silent` (nobody did) nothing that
/// carries the token or a body goes out to whatever may be there: only the health check, which carries neither, and the stop, which is always tried.
inline bool may_send(Health verdict, const Request& r) {
    if (verdict == Health::Ok || verdict == Health::Degraded) return true;
    return r.path == "/api/v1/health" || is_stop_order(r);
}
/// The id of a job or a machine as it goes into the path of a request: only letters, digits, `_`, `-` and `.` (64 at most) stay, so an id that comes from the server or from the settings cannot add a segment, a query or an escape to the path; an id made only of dots is empty.
inline std::string path_id(const std::string& id) {
    std::string safe;
    for (char c : id) {
        if (safe.size() >= 64) break;
        if ((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '-' || c == '_' || c == '.') safe += c;
    }
    if (safe.find_first_not_of('.') == std::string::npos) safe.clear();
    return safe;
}inline Request job_report_request(const std::string& id) { return {"GET", "/api/v1/jobs/" + path_id(id), ""}; }
inline Request job_start_request(const std::string& id) { return {"POST", "/api/v1/jobs/" + path_id(id) + "/start", "{}"}; }
inline Request job_cancel_request(const std::string& id) { return {"POST", "/api/v1/jobs/" + path_id(id) + "/cancel", "{}"}; }
/// Stops whatever job the server has on the machine (`POST /machines/:id/stop`); it needs no job id, so it works for a job another program started after the last reading of
/// the fleet. An old server has no such route (404 or 405).
inline Request machine_stop_request(const std::string& machine) { return {"POST", "/api/v1/machines/" + path_id(machine) + "/stop", "{}"}; }
/// The emergency stop of a machine of a plugin (`POST /work/machines/:id/emergency-stop`): a laser ends its job, a real controller gets the feed hold and the soft reset, and the machine
/// latches. It needs no job id and no body; a server from before a laser had that route answers 404 or 501.
inline Request work_emergency_stop_request(const std::string& machine) { return {"POST", "/api/v1/work/machines/" + path_id(machine) + "/emergency-stop", "{}"}; }
/// The cancel of the job of a machine of a plugin (`POST /work/jobs/:id/cancel`): the backup of the emergency stop for a server that has no such route.
inline Request work_job_cancel_request(const std::string& id) { return {"POST", "/api/v1/work/jobs/" + path_id(id) + "/cancel", "{}"}; }
/// Words of the server, cut to 200 bytes at a whole character.
inline void cut_words(std::string& words) {
    if (words.size() <= 200) return;
    std::size_t cut = 200;
    while (cut > 0 && (static_cast<unsigned char>(words[cut]) & 0xC0u) == 0x80u) --cut;  // never in the middle of a character
    words.resize(cut);
}
/// What the answer of an emergency stop says of the controller of the machine: true when it says the stop did NOT get there (`controller.sent` is false); `detail` then holds the words of the
/// server about why (cut to 200 bytes at a whole character, empty when it gives none). A 3D printer has no `controller`: it says it with `outcome` = `not_reached`, the word every kind of
/// machine shares. False when the answer says nothing of the kind (a plugin that does not tell, a server from before the
/// field, a text that is not JSON) or when the stop got there.
inline bool stop_not_delivered(const std::string& body, std::string& detail) {
    detail.clear();
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return false;
    const Json* controller = j.get("controller");
    const Json* sent = controller && controller->type == Json::Type::Object ? controller->get("sent") : nullptr;
    if (sent && sent->type == Json::Type::Bool && !sent->b) detail = controller->str("detail");
    else if (j.str("outcome") == "not_reached") detail = j.str("detail");
    else return false;
    cut_words(detail);
    return true;
}
/// What the answer of ONE stop request says of the order. `Taken` and `Stopped`: the server has it (only `Stopped` was read back from the machine). `Idle`: the server says there was nothing to
/// stop. `NotReached`: the server says the order did not arrive, or may not have. `NoRoute`: this server has no such order for this machine. `Refused`: it was not accepted and asking again
/// gives the same. `Again`: it was not accepted now (the login ran out, the server is in trouble) and is asked again.
enum class StopAnswer { Stopped, Taken, Idle, NotReached, NoRoute, Refused, Again };
/// Sorts the answer of a stop request (`r` sent, `status` and `body` answered). HTTP 200 only says that the server took the request: `outcome` says what became of it (`stopped`, `asked`,
/// `not_reached`, `error`, `no_answer`, `idle`); a server from before `outcome` says `stopped: false` when it had nothing to stop. `detail` holds the words of the server for `NotReached`.
inline StopAnswer stop_answer(const Request& r, int status, const std::string& body, std::string& detail) {
    detail.clear();
    if (status == 401 || status == 408 || status == 429 || (status >= 500 && status != 501)) return StopAnswer::Again;
    if (status == 404 || status == 405 || status == 501) return StopAnswer::NoRoute;
    if (status == 409) return is_work_emergency_stop(r) ? StopAnswer::Refused : StopAnswer::Idle;  // the cancel of a job that no longer runs
    if (status != 200 && status != 202) return StopAnswer::Refused;
    if (stop_not_delivered(body, detail)) return StopAnswer::NotReached;
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return StopAnswer::Taken;
    const std::string outcome = j.str("outcome");
    if (outcome == "stopped") return StopAnswer::Stopped;
    if (outcome == "error" || outcome == "no_answer") {
        detail = j.str("detail");
        cut_words(detail);
        return StopAnswer::NotReached;
    }
    if (outcome == "idle") return StopAnswer::Idle;
    const Json* stopped = j.get("stopped");
    if (outcome.empty() && stopped && stopped->type == Json::Type::Bool && !stopped->b) return StopAnswer::Idle;
    return StopAnswer::Taken;
}

/// What the screen may say of a round of stop requests.
enum class StopVerdict {
    Sent,        // the server has the order
    Idle,        // the server says there was nothing to stop
    NotReached,  // the server says the order did not reach the machine
    Unanswered,  // no answer, or not accepted for now: nothing says the order arrived
    Refused      // the server did not accept it
};
/// Gathers the answers of the requests of one round of a stop. A machine whose kind nobody has told is asked in two ways, so the way that is not its own (`NoRoute`) says nothing when another
/// request was answered.
class StopRound {
public:
    /// A request that got an answer.
    void answered(const Request& r, StopAnswer a) {
        switch (a) {
            case StopAnswer::Stopped:
            case StopAnswer::Taken: taken_ = true; emergency_taken_ = emergency_taken_ || is_work_emergency_stop(r); break;
            case StopAnswer::Idle: idle_ = true; break;
            case StopAnswer::NotReached: not_reached_ = true; break;
            case StopAnswer::NoRoute: break;  // says nothing by itself
            case StopAnswer::Refused: refused_ = true; break;
            case StopAnswer::Again: unanswered(r); break;
        }
    }
    /// A request that got no answer (or none that counts).
    void unanswered(const Request& r) {
        again_ = true;
        emergency_missed_ = emergency_missed_ || is_work_emergency_stop(r);
    }
    /// True when every order that could arrive did: false asks the round again.
    bool delivered() const { return !again_ && !not_reached_; }
    StopVerdict verdict() const {
        if (not_reached_) return StopVerdict::NotReached;
        if (again_ && (!taken_ || (emergency_missed_ && !emergency_taken_))) return StopVerdict::Unanswered;
        if (taken_) return StopVerdict::Sent;
        if (refused_) return StopVerdict::Refused;
        if (idle_) return StopVerdict::Idle;
        return StopVerdict::Refused;  // only routes the server does not have: nothing was stopped
    }

private:
    bool taken_ = false, emergency_taken_ = false, idle_ = false, not_reached_ = false, refused_ = false, again_ = false, emergency_missed_ = false;
};

/// The red line that stays while a stop is not known to have arrived. It goes away when the server has an order. When the line was said because the server did not take the order (no answer, a
/// refusal) it also goes away when the server then says there is nothing to stop; when the server said the order did not reach the MACHINE, only an order that is taken clears it.
class StopLine {
public:
    /// What to do with the line after a round that ended in `v`.
    enum class Do { Show, Clear, Keep };
    Do after(StopVerdict v) {
        switch (v) {
            case StopVerdict::Sent: machine_ = false; return Do::Clear;
            case StopVerdict::Idle: return machine_ ? Do::Keep : Do::Clear;
            case StopVerdict::NotReached: machine_ = true; return Do::Show;
            case StopVerdict::Unanswered:
            case StopVerdict::Refused: return machine_ ? Do::Keep : Do::Show;
        }
        return Do::Keep;
    }

private:
    bool machine_ = false;
};

/// The body of an answer: the identifier of the question the screen shows (`pause.question` of the job), so that the server refuses the answer (`409 question_changed`) when
/// the job asks something else by then. A server of an earlier version gives no identifier and gets none.
inline std::string answer_body(const std::string& question) { return question.empty() ? std::string("{}") : "{\"question\":" + json_quote(question) + "}"; }
inline Request job_confirm_request(const std::string& id, const std::string& question = {}) { return {"POST", "/api/v1/jobs/" + path_id(id) + "/confirm", answer_body(question)}; }
/// Holds a running job where it is (`POST /jobs/:id/pause`) and lets a held one go on (`POST /jobs/:id/resume`). A drilling or routing job holds at the end of a hole or path.
inline Request job_pause_request(const std::string& id) { return {"POST", "/api/v1/jobs/" + path_id(id) + "/pause", "{}"}; }
inline Request job_resume_request(const std::string& id, const std::string& question = {}) { return {"POST", "/api/v1/jobs/" + path_id(id) + "/resume", answer_body(question)}; }
/// Asks the server to make a new job, ready and not started, from the saved request of a stopped one (`POST /jobs/:id/resume-from`): it brings the `skip` forward
/// by itself, so no file is sent. An old server has no such route (404 or 405).
inline Request job_resume_from_request(const std::string& id) { return {"POST", "/api/v1/jobs/" + path_id(id) + "/resume-from", "{}"}; }

/// A drilling or routing job made of the text of the file of the card (and its tool table when there is one); the server plans it and keeps
/// it ready: nothing starts until `job_start_request` is sent, and that goes through the gate of the screen.
inline Request job_request(const std::string& machine, bool route, const std::string& name, const std::string& file_text, const std::string& tools_text,
                           const std::vector<int>& skip_tools = {}, int skip = 0, const RackPlan* rack = nullptr, const std::string& drill_format = {}) {
    std::string files = std::string("{") + json_quote(route ? "plt" : "ncd") + ":" + json_quote(file_text);
    if (!tools_text.empty()) files += std::string(",") + json_quote(route ? "rtd" : "dtd") + ":" + json_quote(tools_text);
    files += "}";
    std::string body = std::string("{\"kind\":") + json_quote(route ? "route" : "drill") + ",\"name\":" + json_quote(name) + ",\"files\":" + files;
    // the tools (the pens of a routing job) that are switched off: the server leaves their holes or paths out of the job and they need not be in the tool table
    if (!skip_tools.empty()) {
        body += ",\"skip_tools\":[";
        for (std::size_t i = 0; i < skip_tools.size(); ++i) body += (i ? "," : "") + std::to_string(skip_tools[i]);
        body += "]";
    }
    // the format of a drilling file that does not declare one goes only when it was chosen
    if (!route && !drill_format.empty()) body += ",\"drill_format\":" + json_quote(drill_format);
    // how many holes (or paths) are already done: a job that goes on after a stop does only the rest
    if (skip > 0) body += ",\"skip\":" + std::to_string(skip);
    // the bar of the tool changer (chaining and places of the tools): the request of the second version; without it the request is the one of the first version
    if (rack != nullptr && rack->present()) body += ",\"request_version\":2,\"rack\":" + rack_json(*rack);
    body += "}";
    return {"POST", "/api/v1/machines/" + path_id(machine) + "/jobs", body};
}

/// What the server answered about the bar of the job it made: `rack_applied` true when it planned the tool changes with the chaining and the places, false when it says it did not
/// or says nothing (a server that does not know the field).
inline bool parse_rack_applied(const std::string& body) {
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return false;
    const Json* v = j.get("rack_applied");
    return v && v->type == Json::Type::Bool && v->b;
}

/// A G-code job made of the text of a program of the card (`.nc`, `.gcode`, `.tap`): the server checks it against the machine (it refuses a machine that takes drilling and routing
/// jobs only, a program it cannot read, or a spindle order beyond the spindle), plans it and keeps it ready. `skip` is the number of lines already done, for a job that goes on.
inline Request job_gcode_request(const std::string& machine, const std::string& name, const std::string& program, int skip = 0) {
    std::string body = std::string("{\"kind\":\"gcode\",\"name\":") + json_quote(name) + ",\"gcode\":" + json_quote(program);
    if (skip > 0) body += ",\"skip\":" + std::to_string(skip);
    body += "}";
    return {"POST", "/api/v1/machines/" + path_id(machine) + "/jobs", body};
}

/// How a job ended, as `GET /jobs/:id` says it: its state (`done`, `cancelled`, `failed`, ...), why, and the holes (the paths of a routing job) it did of the ones it had.
struct JobReport {
    std::string state, message, kind;  // kind: `drill`, `route` or `gcode`
    int holes_done = 0;  // for a G-code job: the lines done (`items_done`), when the server gives no holes
    int holes_total = 0;
};

inline bool parse_job_report(const std::string& body, JobReport& out) {
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object || j.str("state").empty()) return false;
    JobReport r;
    r.state = j.str("state");
    r.message = j.str("message");
    r.kind = j.str("kind");
    r.holes_done = static_cast<int>(j.int_in("holes_done", -1000000000L, 1000000000L));
    r.holes_total = static_cast<int>(j.int_in("holes_total", -1000000000L, 1000000000L));
    if (r.kind == "gcode") {
        r.holes_done = static_cast<int>(j.int_in("items_done", -1000000000L, 1000000000L));
        r.holes_total = static_cast<int>(j.int_in("items_total", -1000000000L, 1000000000L));
    }
    if (r.holes_done < 0) r.holes_done = 0;
    if (r.holes_total < r.holes_done) r.holes_total = r.holes_done;
    out = std::move(r);
    return true;
}

/// The spindle of the machine and its limits (`GET /machines/:id/spindle`): which one it carries (`original` or `vfd`; empty when none is said), the slowest and
/// the fastest turns of the one in use, and the top speed the node of the machine is told to keep to (0 when none is known).
inline Request spindle_request(const std::string& machine) { return {"GET", "/api/v1/machines/" + path_id(machine) + "/spindle", ""}; }

struct SpindleView {
    bool known = false;
    std::string kind;
    int min_rpm = 0;
    int max_rpm = 0;
    int node_max_rpm = 0;
    std::string guard;  // `reject` or `warn`
};

inline bool parse_spindle(const std::string& body, SpindleView& out) {
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return false;
    SpindleView v;
    v.kind = j.str("spindle");
    v.guard = j.str("guard");
    v.node_max_rpm = static_cast<int>(j.int_in("node_max_rpm", -1000000000L, 1000000000L));
    const Json* active = j.get("active");
    if (active && active->type == Json::Type::Object) {
        v.min_rpm = static_cast<int>(active->int_in("min_rpm", -1000000000L, 1000000000L));
        v.max_rpm = static_cast<int>(active->int_in("max_rpm", -1000000000L, 1000000000L));
    }
    v.known = !v.kind.empty() && v.max_rpm > 0;
    out = std::move(v);
    return true;
}

/// The most turns the screen may ask of the spindle: what the settings allow, and not more than the spindle of the machine gives (0 = the screen never starts it).
inline int spindle_ceiling(int settings_max_rpm, const SpindleView& s) {
    if (settings_max_rpm <= 0) return 0;
    if (!s.known) return settings_max_rpm;
    return settings_max_rpm < s.max_rpm ? settings_max_rpm : s.max_rpm;
}

/// The machine as the server holds it (`GET /machines/:id`): its configuration file is where the table (the course of the machine) is written.
inline Request machine_request(const std::string& machine) { return {"GET", "/api/v1/machines/" + path_id(machine), ""}; }

/// The table of the machine in mm: the course of the machine less the offset of the work, which is what a board has to fit in (the server refuses a hole outside it with
/// `out_of_table`).
struct TableSize {
    double width = 0;
    double depth = 0;
    bool known() const { return width > 0 && depth > 0; }
};

namespace detail {
/// A data line of a configuration file is `value   * comment`; the comment starts at a `*` that follows a blank (or starts the line) and is followed by a blank.
inline std::string cfg_value(const std::string& raw) {
    std::string line = raw;
    bool prev_blank = true;
    for (std::size_t i = 0; i < line.size(); ++i) {
        const char c = line[i];
        if (c == '*' && prev_blank && (i + 1 >= line.size() || line[i + 1] == ' ' || line[i + 1] == '\t' || line[i + 1] == '\r')) {
            line.resize(i);
            break;
        }
        prev_blank = c == ' ' || c == '\t' || c == '\r';
    }
    std::size_t b = line.find_first_not_of(" \t\r");
    if (b == std::string::npos) return "";
    std::size_t e = line.find_last_not_of(" \t\r");
    return line.substr(b, e - b + 1);
}
}  // namespace detail

/// The table from the answer of `machine_request`: the data lines of its `cfg` are the serial number, the version, the directory and the extension, then the values in
/// order (scale 0-1, offset 2-3, course 4-5). False when the answer has no configuration or its lines are not those numbers.
inline bool parse_machine_table(const std::string& body, TableSize& out) {
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return false;
    const std::string cfg = j.str("cfg");
    std::vector<std::string> data;
    std::size_t pos = 0;
    while (pos <= cfg.size() && data.size() < 12) {
        std::size_t end = cfg.find('\n', pos);
        if (end == std::string::npos) end = cfg.size();
        const std::string v = detail::cfg_value(cfg.substr(pos, end - pos));
        if (!v.empty()) data.push_back(v);
        pos = end + 1;
    }
    if (data.size() < 4 + 6) return false;
    auto number = [&](std::size_t i, double& v) {
        char* e = nullptr;
        v = std::strtod(data[4 + i].c_str(), &e);
        return e != data[4 + i].c_str();
    };
    double ox = 0, oy = 0, cx = 0, cy = 0;
    if (!number(2, ox) || !number(3, oy) || !number(4, cx) || !number(5, cy)) return false;
    if (!(cx - ox > 0) || !(cy - oy > 0)) return false;
    out.width = cx - ox;
    out.depth = cy - oy;
    return true;
}

/// What the server says about a job it has just made that the operator should know and that does not stop it: what the job asks for beyond the spindle the machine carries
/// (when the machine's switch is on `warn`; on `reject` the job is refused instead). `code` is `rpm_above_max`, `rpm_below_min`, `feed_xy_above_max` or `feed_z_above_max`.
struct SpindleNote {
    std::string code;
    int tool = 0;
    long value = 0;
    long limit = 0;
};

/// The notes of the answer to the creation of a job (`view.spindle_warnings`); empty when there are none or the text is not an answer of the server.
inline std::vector<SpindleNote> parse_job_notes(const std::string& body) {
    std::vector<SpindleNote> out;
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return out;
    const Json* view = j.get("view");
    const Json* list = view && view->type == Json::Type::Object ? view->get("spindle_warnings") : j.get("spindle_warnings");
    if (!list || list->type != Json::Type::Array) return out;
    for (const Json& w : list->a) {
        if (w.type != Json::Type::Object || w.str("code").empty() || out.size() >= 16) continue;
        SpindleNote n;
        n.code = w.str("code");
        n.tool = static_cast<int>(w.int_in("tool", -1000000000L, 1000000000L));
        n.value = w.int_in("value", -2000000000L, 2000000000L);
        n.limit = w.int_in("limit", -2000000000L, 2000000000L);
        out.push_back(n);
    }
    return out;
}

/// One thing that looks wrong in the work the server planned (`view.warnings`): `tiny`, `too_big`, `far`, `scale` or `out_of_course`.
struct PlanWarning {
    std::string code;
    std::string axis;  // out_of_course: X, Y or Z
};

/// What the server says about the job it has just made (`view` of the answer to `POST /machines/:id/jobs`): how long the movements take, how many steps there are and what looks
/// wrong in the work. The operator sees it before the start.
struct PlanView {
    bool known = false;
    double estimate_s = 0;
    int items = 0;
    bool course_known = false;
    bool within_course = true;  // the dry run of the exact plan stays inside the course of every axis
    std::vector<PlanWarning> warnings;
};

inline PlanView parse_plan_view(const std::string& body) {
    PlanView p;
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return p;
    const Json* view = j.get("view");
    if (!view || view->type != Json::Type::Object) return p;
    p.known = true;
    p.estimate_s = view->num("estimate_s");
    if (!(p.estimate_s > 0)) p.estimate_s = 0;
    p.items = static_cast<int>(view->int_in("items", -1000000000L, 1000000000L));
    const Json* dry = view->get("dry_run");
    if (dry && dry->type == Json::Type::Object) {
        const Json* within = dry->get("within_course");
        if (within && within->type == Json::Type::Bool) {
            p.course_known = true;
            p.within_course = within->b;
        }
    }
    const Json* list = view->get("warnings");
    if (list && list->type == Json::Type::Array) {
        for (const Json& w : list->a) {
            if (w.type != Json::Type::Object || w.str("code").empty() || p.warnings.size() >= 8) continue;
            p.warnings.push_back({w.str("code"), w.str("axis")});
        }
    }
    return p;
}

/// A machine of a plugin of the server (`GET /work/machines`: a laser, a printer, a pick and place machine...), with what its `detail` says. The words are the server's own.
struct WorkMachine {
    std::string id, name, plugin, state;
    std::string job;      // the id of the job it is working on, empty when none
    std::string detail;   // the plain entries of `detail` as `key value` (up to 4, the ones that raise an alarm first)
    bool attention = false;  // `latched`, `estop_latched` or `alarm` is on: the row is drawn in red
};

/// The machines of every plugin; they need the scope `machines:view`, and an older server has no such route.
inline Request work_machines_request() { return {"GET", "/api/v1/work/machines", ""}; }

namespace detail {
/// Whether a value of `detail` says that something is wrong: true, a number that is not 0, or a text that is not empty, `none`, `ok` or `false`.
inline bool alarm_on(const Json& v) {
    switch (v.type) {
        case Json::Type::Bool: return v.b;
        case Json::Type::Number: return v.n != 0;
        case Json::Type::String: return !v.s.empty() && v.s != "none" && v.s != "ok" && v.s != "false";
        default: return false;
    }
}
inline bool alarm_key(const std::string& k) { return k == "latched" || k == "estop_latched" || k == "alarm"; }
/// A plain value of `detail` as text; empty for an object, an array, null or a text that is too long to show.
inline std::string plain_value(const Json& v) {
    switch (v.type) {
        case Json::Type::Bool: return v.b ? "true" : "false";
        case Json::Type::Number: {
            char b[32];
            std::snprintf(b, sizeof b, "%.6g", v.n);
            return b;
        }
        case Json::Type::String: return v.s.size() <= 24 ? v.s : "";
        default: return "";
    }
}
}  // namespace detail

/// The machines of the answer of `GET /work/machines` (`{"machines": [...]}`); false when the text is not that. A machine with no id is left out.
inline bool parse_work_machines(const std::string& body, std::vector<WorkMachine>& out) {
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return false;
    const Json* list = j.get("machines");
    if (!list || list->type != Json::Type::Array) return false;
    std::vector<WorkMachine> rows;
    for (const Json& m : list->a) {
        if (m.type != Json::Type::Object || m.str("id").empty() || rows.size() >= 32) continue;
        WorkMachine w;
        w.id = m.str("id");
        w.name = m.str("name", w.id);
        w.plugin = m.str("plugin");
        w.state = m.str("state");
        w.job = m.str("job");
        const Json* d = m.get("detail");
        if (d && d->type == Json::Type::Object) {
            // two passes: the entries that raise an alarm come first, then the rest, up to four in all
            int count = 0;
            for (int pass = 0; pass < 2; ++pass) {
                for (const auto& kv : d->o) {
                    if (kv.first == "evidence" || kv.first == "simulator_only") continue;
                    const bool alarm = detail::alarm_key(kv.first);
                    if (pass == 0 && alarm && detail::alarm_on(kv.second)) w.attention = true;
                    if (alarm != (pass == 0)) continue;
                    const std::string shown = detail::plain_value(kv.second);
                    if (shown.empty() || count >= 4) continue;
                    ++count;
                    if (!w.detail.empty()) w.detail += "   ";
                    w.detail += kv.first + " " + shown;
                }
            }
        }
        rows.push_back(std::move(w));
    }
    out = std::move(rows);
    return true;
}

struct MachineRow {
    std::string id, name, station, state;  // state: idle, busy or waiting
    std::string model;                     // what the machine is, as the server holds it (`ccd-mtc`, `ccd-atc`...); empty when it says none
    std::string job_name, job_id;
    int percent = -1;                      // -1: no job
    int ready = 0;
    std::string pause_kind;                // `tool_change` while a job waits for the operator
    int pause_tool = 0;                    // the tool the job waits for at a tool change (0 when the server does not say it)
    std::string pause_question;            // the identifier of what the job asks now (empty when the server does not say it)
    bool pause_power_on = false;           // the job waits before the server switches the spindle or the laser on again (`pause.power_on`)
    bool pause_plunge = false;             // the job waits before the server takes the tool down into the work again (`pause.plunge`)
    int steps_done = 0, steps_total = 0;   // the holes (paths) of the job done and in all; the lines of a G-code program
    double estimate_s = 0;                 // how long the movements of the job take, as the server estimated it (0: not said)
    // what the server may say about the head and the tool while the job runs (every one is optional: an answer without them leaves the card with dashes)
    bool pos_known = false;                // `job.position` {x, y, z} in mm (z positive downwards)
    double pos_x = 0, pos_y = 0, pos_z = 0;
    double feed_mm_min = 0;                // `job.feed`
    double spindle_rpm = 0;                // `job.spindle_rpm`
    int tool_changes = -1;                 // `job.tool_changes`, -1: not said
    double elapsed_s = -1;                 // `job.elapsed_s`, -1: not said
    double depth_mm = -1;                  // `job.depth_mm`: how deep the stroke is, -1: not said
    double routed_mm = -1;                 // `job.routed_mm`: the length cut so far, -1: not said
    int tool_slot = 0;                     // `job.tool_slot`: the place in the bar of the tool at work, 0: not said
};

struct FleetView {
    std::vector<MachineRow> machines;
    std::vector<WorkMachine> work;  // the machines of the plugins (`GET /work/machines`), read less often than the fleet; empty when the server does not give them
    long server_time_s = 0;  // `time_s`: the clock of the server in seconds since 1970, when the answer says it (0: it does not); the chip has no clock of its own
};

/// Whether the machines of the plugins are read at this round of the link: every fifth, and every round when the machine of the screen is not one of the main list (`listed`), because it is then
/// a machine of a plugin and its job is what a stop cancels.
inline bool work_machines_due(unsigned round, const std::vector<MachineRow>& listed, const std::string& machine) {
    if (round % 5 == 0) return true;
    if (machine.empty()) return false;
    for (const MachineRow& m : listed)
        if (m.id == machine) return false;
    return true;
}
/// The machines of the plugins the screen holds after a reading of them: a list that came replaces the one held; a server that does not give them (403, 404) empties it; a reading that failed
/// (no answer, a 401, a 5xx, a text that is not the list) keeps it, so that a stop still knows the job it must cancel.
inline void hold_work_machines(std::vector<WorkMachine>& held, bool answered, int status, const std::string& body) {
    if (!answered) return;
    if (status == 403 || status == 404) held.clear();
    std::vector<WorkMachine> found;
    if (status == 200 && parse_work_machines(body, found)) held = found;
}

/// The fleet of the answer of `GET /fleet`; false when the text is not an answer of the server.
inline bool parse_fleet(const std::string& body, FleetView& out) {
    Json j;
    if (!parse_json(body, j) || j.type != Json::Type::Object) return false;
    const Json* machines = j.get("machines");
    if (!machines || machines->type != Json::Type::Array) return false;
    FleetView v;
    for (const Json& m : machines->a) {
        if (m.type != Json::Type::Object || m.str("id").empty()) return false;
        MachineRow r;
        r.id = m.str("id");
        r.name = m.str("name", r.id);
        r.station = m.str("station");
        r.state = m.str("state", "idle");
        r.model = m.str("model");
        r.ready = static_cast<int>(m.int_in("ready", -1000000000L, 1000000000L));
        const Json* job = m.get("job");
        if (job && job->type == Json::Type::Object) {
            r.job_id = job->str("id");
            r.job_name = job->str("name");
            r.percent = static_cast<int>(job->int_in("percent", -1000000000L, 1000000000L));
            if (r.percent < 0) r.percent = 0;
            if (r.percent > 100) r.percent = 100;
            const Json* pause = job->get("pause");
            if (pause && pause->type == Json::Type::Object) {
                r.pause_kind = pause->str("kind");
                r.pause_question = pause->str("question");
                const Json* power = pause->get("power_on");
                r.pause_power_on = power && power->type == Json::Type::Bool && power->b;
                const Json* plunge = pause->get("plunge");
                r.pause_plunge = plunge && plunge->type == Json::Type::Bool && plunge->b;
                r.pause_tool = static_cast<int>(pause->int_in("tool", -1000000000L, 1000000000L));
            }
            const bool lines = job->str("kind") == "gcode";
            r.steps_done = static_cast<int>(job->int_in(lines ? "items_done" : "holes_done", -1000000000L, 1000000000L));
            r.steps_total = static_cast<int>(job->int_in(lines ? "items_total" : "holes_total", -1000000000L, 1000000000L));
            if (r.steps_done < 0) r.steps_done = 0;
            if (r.steps_total < r.steps_done) r.steps_total = r.steps_done;
            r.estimate_s = job->num("estimate_s");
            if (!(r.estimate_s > 0)) r.estimate_s = 0;
            const Json* pos = job->get("position");
            if (pos && pos->type == Json::Type::Object && pos->get("x") && pos->get("y")) {
                r.pos_known = true;
                r.pos_x = pos->num("x");
                r.pos_y = pos->num("y");
                r.pos_z = pos->num("z");
            }
            r.feed_mm_min = job->num("feed");
            if (!(r.feed_mm_min > 0)) r.feed_mm_min = 0;
            r.spindle_rpm = job->num("spindle_rpm");
            if (!(r.spindle_rpm > 0)) r.spindle_rpm = 0;
            r.tool_changes = job->get("tool_changes") ? static_cast<int>(job->int_in("tool_changes", -1000000000L, 1000000000L)) : -1;
            r.elapsed_s = job->get("elapsed_s") ? job->num("elapsed_s") : -1;
            r.depth_mm = job->get("depth_mm") ? job->num("depth_mm") : -1;
            r.routed_mm = job->get("routed_mm") ? job->num("routed_mm") : -1;
            r.tool_slot = static_cast<int>(job->int_in("tool_slot", -1000000000L, 1000000000L));
            if (r.tool_slot < 0 || r.tool_slot > 15) r.tool_slot = 0;
        }
        v.machines.push_back(std::move(r));
    }
    v.server_time_s = j.int_in("time_s", -2000000000L, 2000000000L);
    if (v.server_time_s < 0) v.server_time_s = 0;
    out = std::move(v);
    return true;
}

}  // namespace hmi
