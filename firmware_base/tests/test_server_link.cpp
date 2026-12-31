// =============================================================================
// EH3D-COMMON - firmware_base/tests/test_server_link.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// Host tests of main/server_link.cpp: a request nobody answered, or answered by half, is not taken as answered, so a stop is asked again.
#include <cstdio>

#include "../main/server_link.cpp"

static int g_checks = 0;
static int g_failed = 0;
#define CHECK(c)                                                \
    do {                                                        \
        ++g_checks;                                             \
        if (!(c)) {                                             \
            ++g_failed;                                         \
            std::printf("FAILED line %d: %s\n", __LINE__, #c); \
        }                                                       \
    } while (0)

using namespace hmi;

static FakeAnswer quiet() {
    FakeAnswer a;
    a.headers = false;
    return a;
}

static FakeAnswer said(int status, const std::string& body, bool complete = true) {
    FakeAnswer a;
    a.status = status;
    a.body = body;
    a.complete = complete;
    return a;
}

static bool sends(const Settings& s, const Request& r, std::initializer_list<FakeAnswer> script, Response& out, CallError& error, int retries) {
    g_fake_answers = script;
    g_fake_requests = 0;
    return srvlink::call(s, r, out, error, 1500, retries);
}

int main() {
    Settings s;
    s.server_host = "192.168.0.10";
    Response out;
    CallError error = CallError::None;
    const Request stop = machine_stop_request("m1");

    // the server takes the connection and says nothing: the stop was not answered, so the caller asks it again
    CHECK(!sends(s, stop, {quiet()}, out, error, 0));
    CHECK(error == CallError::Broke && out.status == 0);
    int tries = 0;
    bool reached = false;
    g_fake_answers = {quiet(), quiet(), quiet()};
    g_fake_requests = 0;
    for (int attempt = 0; attempt < 3 && !reached; ++attempt, ++tries) reached = srvlink::call(s, stop, out, error, 1500, 0);
    CHECK(!reached && tries == 3 && g_fake_requests == 3);
    CHECK(sends(s, stop, {said(200, "{}")}, out, error, 0) && out.status == 200 && error == CallError::None);

    // an answer that stops before the announced end is no answer either
    CHECK(!sends(s, stop, {said(200, "{\"stop", false)}, out, error, 0));
    CHECK(error == CallError::Broke);
    // neither is one without a status of HTTP
    CHECK(!sends(s, stop, {said(0, "")}, out, error, 0));
    CHECK(error == CallError::Broke);

    srvlink::set_verdict(Health::Ok);
    // a reading that got no answer is asked again; an order that may have arrived is not sent twice by the link
    CHECK(sends(s, fleet_request(), {quiet(), said(200, "{}")}, out, error, 2) && g_fake_requests == 2);
    CHECK(!sends(s, job_start_request("j1"), {quiet(), said(200, "{}")}, out, error, 2) && g_fake_requests == 1);
    // an order given up (a stop was asked while it waited) is not sent at all, and one whose connection was not made is not tried again; both end without a reason
    {
        bool stop_asked = true;
        g_fake_answers = {said(200, "{}")};
        g_fake_requests = 0;
        CHECK(!srvlink::call(s, job_start_request("j1"), out, error, 1500, 2, "", nullptr, [&] { return stop_asked; }));
        CHECK(g_fake_requests == 0 && error == CallError::None);
        FakeAnswer refused;
        refused.connects = false;
        g_fake_answers = {refused, said(200, "{}")};
        g_fake_requests = 0;
        stop_asked = false;
        CHECK(!srvlink::call(s, job_start_request("j1"), out, error, 1500, 2, "", nullptr, [&] { const bool now = stop_asked; stop_asked = true; return now; }));
        CHECK(g_fake_requests == 1 && error == CallError::None);
        // an order that no stop touches goes, as before
        stop_asked = false;
        g_fake_answers = {said(200, "{}")};
        CHECK(srvlink::call(s, job_start_request("j1"), out, error, 1500, 0, "", nullptr, [&] { return stop_asked; }) && out.status == 200);
    }
    // the good answers stay good: with a body, and with none
    CHECK(sends(s, fleet_request(), {said(200, "{\"machines\":[]}")}, out, error, 0) && out.body == "{\"machines\":[]}");
    CHECK(sends(s, fleet_request(), {said(304, "")}, out, error, 0) && out.status == 304);

    std::printf("%d checks, %d failed\n", g_checks, g_failed);
    return g_failed ? 1 : 0;
}
