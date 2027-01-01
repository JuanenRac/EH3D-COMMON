// =============================================================================
// @PROJECT@ - tests/test_workflow.cpp
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// @PROJECT@ - host tests of the orientation, the files of the microSD card and the client of the server.
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "../core/hmi_config.hpp"
#include "../core/job_memory.hpp"
#include "../core/orientation.hpp"
#include "../core/sdfiles.hpp"
#include "../core/server_errors.hpp"
#include "../core/server_link.hpp"
#include "../core/workflow.hpp"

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

static void orientation_rules() {
    Orientation o;
    CHECK(orientation_from_text("portrait", o) && o == Orientation::Portrait);
    CHECK(!orientation_from_text("sideways", o));
    CHECK(std::string(orientation_text(Orientation::Auto)) == "auto");
    Layout land = layout_for(Orientation::Landscape, true);  // the setting wins over the way the module is mounted
    CHECK(!land.portrait && land.width == 1280 && land.height == 800 && land.columns == 3 && land.rotation == 90);
    Layout port = layout_for(Orientation::Portrait, false);
    CHECK(port.portrait && port.width == 800 && port.height == 1280 && port.columns == 1 && port.rotation == 0);
    CHECK(layout_for(Orientation::Auto, true).portrait);
    CHECK(!layout_for(Orientation::Auto, false).portrait);
    CHECK(column_width(land, 14) == (1280 - 14 * 4) / 3);
    // a touch lands where the screen is touched
    int x = -1, y = -1;
    touch_to_screen(port, 5, 7, x, y);
    CHECK(x == 5 && y == 7);
    touch_to_screen(land, 0, 0, x, y);
    CHECK(x == 0 && y == 799);
    touch_to_screen(land, 799, 1279, x, y);
    CHECK(x == 1279 && y == 0);

    std::vector<Problem> p;
    Settings s = parse_settings("orientation = portrait\npoll_s = 10\n", p);
    CHECK(p.empty() && s.orientation == Orientation::Portrait && s.poll_s == 10);
    p.clear();
    s = parse_settings("orientation = diagonal\npoll_s = 0\n", p);
    CHECK(p.size() == 2 && s.orientation == Orientation::Auto && s.poll_s == 3);
}

static void sd_files() {
    CHECK(kind_of_file("BOARD.NCD") == FileKind::Drill);
    CHECK(kind_of_file("outline.plt") == FileKind::Route);
    CHECK(kind_of_file("top.GKO") == FileKind::Gerber);
    CHECK(kind_of_file("drawing.dxf") == FileKind::Dxf);
    CHECK(kind_of_file("panel.zip") == FileKind::Archive);
    CHECK(kind_of_file("cut.nc") == FileKind::Gcode);
    CHECK(kind_of_file("hmi.cfg") == FileKind::Settings && !is_job_file("hmi.cfg"));
    CHECK(kind_of_file("notes.txt") == FileKind::Other && !is_job_file("notes.txt"));
    CHECK(kind_of_file("noext") == FileKind::Other && kind_of_file(".ncd") == FileKind::Other);
    CHECK(is_job_file("a.ncd"));

    // the screen writes only plain names inside the card
    CHECK(safe_file_name("report-1.txt"));
    for (const char* bad : {"", ".hidden", "../x", "a/b", "a\\b", "c:x", "a*b", "a?b", "a|b", "ends.", "tab\tname"}) CHECK(!safe_file_name(bad));
    CHECK(!safe_file_name(std::string(65, 'a')));
    CHECK(sd_path("a.ncd") == "/sdcard/a.ncd");
    CHECK(sd_path("../etc/passwd").empty());

    std::vector<Entry> list = {{"b.ncd", false, 10}, {"Zeta", true, 0}, {"a.plt", false, 5}, {"..", true, 0}, {"alpha", true, 0}, {"A.ncd", false, 1}};
    list = sorted_listing(list);
    CHECK(list.size() == 5 && list[0].name == "alpha" && list[1].name == "Zeta");
    CHECK(list[2].name == "A.ncd" && list[3].name == "a.plt" && list[4].name == "b.ncd");
    CHECK(size_text(812) == "812 B" && size_text(12698) == "12.4 KB" && size_text(3250586) == "3.1 MB");
    CHECK(free_name("report", "txt", [](const std::string&) { return false; }) == "report.txt");
    CHECK(free_name("report", "txt", [](const std::string& n) { return n != "report-3.txt"; }) == "report-3.txt");
}

static const char* kFleet =
    "{\"stations\":[{\"id\":\"bench\",\"machines\":[\"m1\",\"m2\"]}],\"machines\":["
    "{\"id\":\"m1\",\"name\":\"M\\u00e1quina 1\",\"station\":\"bench\",\"state\":\"waiting\","
    "\"job\":{\"id\":\"j9\",\"name\":\"board\",\"percent\":82,\"pause\":{\"kind\":\"tool_change\",\"tool\":3}},\"ready\":0},"
    "{\"id\":\"m2\",\"name\":\"M2\",\"station\":\"bench\",\"state\":\"idle\",\"job\":null,\"ready\":2}],"
    "\"summary\":{\"machines\":2}}";

static void server_client() {
    // the JSON reader
    Json j;
    CHECK(parse_json("{\"a\":[1,2.5,-3e2,true,false,null],\"s\":\"x\\ny\\\"z\\u20ac\"}", j));
    CHECK(j.get("a")->a.size() == 6 && j.get("a")->a[2].n == -300.0);
    CHECK(j.str("s") == "x\ny\"z\xE2\x82\xAC");
    for (const char* bad : {"", "{", "{\"a\":}", "[1,]", "{\"a\" 1}", "tru", "\"open", "{} extra", "[1 2]"}) CHECK(!parse_json(bad, j));
    CHECK(!parse_json(std::string(40, '[') + std::string(40, ']'), j));  // nested too deep
    CHECK(json_quote("a\"b\\c\n") == "\"a\\\"b\\\\c\\n\"");

    // the requests
    std::string w = wire(fleet_request(), "10.20.30.40:18200", "tok-1234");
    CHECK(w.rfind("GET /api/v1/fleet HTTP/1.1\r\n", 0) == 0);
    CHECK(w.find("Authorization: Bearer tok-1234\r\n") != std::string::npos);
    CHECK(w.find("Content-Length") == std::string::npos);
    Request job = job_request("m1", false, "board 1", "M48\nT01\n", "T01C0.8\n");
    CHECK(job.path == "/api/v1/machines/m1/jobs" && job.method == "POST");
    Json body;
    CHECK(parse_json(job.body, body) && body.str("kind") == "drill" && body.str("name") == "board 1");
    CHECK(body.get("files")->str("ncd") == "M48\nT01\n" && body.get("files")->str("dtd") == "T01C0.8\n");
    CHECK(parse_json(job_request("m1", true, "outline", "IN;", "").body, body) && body.str("kind") == "route" && body.get("files")->get("rtd") == nullptr);
    CHECK(job_start_request("j9").path == "/api/v1/jobs/j9/start" && job_cancel_request("j9").method == "POST");
    CHECK(job_confirm_request("j9").path == "/api/v1/jobs/j9/confirm");
    CHECK(wire(job, "h", "t").find("Content-Length: " + std::to_string(job.body.size())) != std::string::npos);

    // the answers: whole, cut and refused
    std::string reply = std::string("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: ") + std::to_string(std::strlen(kFleet)) + "\r\n\r\n" + kFleet;
    Response r;
    CHECK(!parse_response(reply.substr(0, reply.size() - 5), r));  // the body is not whole yet
    CHECK(!parse_response("HTTP/1.1 200 OK\r\nContent-Le", r));
    CHECK(!parse_response("garbage\r\n\r\n", r));
    CHECK(parse_response(reply + "trailing", r) && r.status == 200 && r.body == kFleet);
    FleetView f;
    CHECK(parse_fleet(r.body, f) && f.machines.size() == 2);
    CHECK(f.machines[0].name == "M\xC3\xA1quina 1" && f.machines[0].state == "waiting" && f.machines[0].percent == 82);
    CHECK(f.machines[0].pause_kind == "tool_change" && f.machines[0].job_id == "j9");
    CHECK(f.machines[1].percent == -1 && f.machines[1].ready == 2 && f.machines[1].station == "bench");
    CHECK(!parse_fleet("{\"machines\":[{\"name\":\"no id\"}]}", f));
    CHECK(!parse_fleet("{\"stations\":[]}", f) && !parse_fleet("[]", f));
    Response denied;
    const char* refusal = "{\"error\":\"unauthorized\",\"detail\":\"no token given\"}";
    CHECK(parse_response(std::string("HTTP/1.1 401 Unauthorized\r\nContent-Length: ") + std::to_string(std::strlen(refusal)) + "\r\n\r\n" + refusal, denied));
    CHECK(denied.status == 401 && error_line(denied) == "unauthorized: no token given");
    denied.body = "<html>";
    CHECK(error_line(denied) == "HTTP 401");
}

static hmi::Response ok(int status, const std::string& body) { return {status, body}; }

static FleetView fleet_of(const std::string& job_id, const std::string& state, int percent, const std::string& pause) {
    FleetView f;
    MachineRow m;
    m.id = "m1";
    m.state = state;
    if (!job_id.empty()) {
        m.job_id = job_id;
        m.percent = percent;
        m.pause_kind = pause;
    }
    f.machines.push_back(m);
    return f;
}

static void the_flow_of_a_job() {
    Workflow w;
    std::string why;
    CHECK(w.stage() == Stage::Nothing && w.create_request("m1").path.empty());
    // a file that is not a job, an empty file
    CHECK(!w.choose("notes.txt", "x", why) && !why.empty());
    CHECK(!w.choose("a.ncd", "", why));
    CHECK(!w.choose("top.gbr", "G04*", why));  // a Gerber file is opened by the desktop programs, not sent from the card
    CHECK(w.stage() == Stage::Nothing);

    CHECK(w.choose("board.NCD", "M48\n", why) && w.stage() == Stage::FileChosen);
    CHECK(w.create_request("").path.empty());  // no machine set in the settings
    Request create = w.create_request("m1");
    // the format of a drilling file goes only when it was chosen
    CHECK(create.body.find("drill_format") == std::string::npos);
    w.set_drill_format("mils");
    CHECK(w.create_request("m1").body.find("\"drill_format\":\"mils\"") != std::string::npos);
    w.set_drill_format("");
    CHECK(create.path == "/api/v1/machines/m1/jobs");
    CHECK(w.start_request().path.empty());  // nothing starts before the server has the job ready

    // the server refuses, then accepts
    CHECK(!w.on_created(ok(422, "{\"error\":\"unknown_tool\",\"detail\":\"tool 7\"}"), why) && why == "unknown_tool: tool 7");
    CHECK(w.stage() == Stage::FileChosen);
    CHECK(w.on_created(ok(201, "{\"id\":\"j42\",\"state\":\"ready\"}"), why) && w.stage() == Stage::Ready && w.job_id() == "j42");
    CHECK(w.report_base() == "board-job");
    CHECK(w.confirm_request().path.empty());

    // started by the operator (the gate decides before this is sent); a busy machine refuses
    CHECK(w.start_request().path == "/api/v1/jobs/j42/start");
    CHECK(!w.on_started(ok(409, "{\"error\":\"machine_busy\"}"), why) && why == "machine_busy" && w.stage() == Stage::Ready);
    CHECK(w.on_started(ok(200, "{}"), why) && w.stage() == Stage::Running);

    // the fleet shows the job, from this screen or from another program
    w.on_fleet(fleet_of("j42", "busy", 40, ""), "m1");
    CHECK(w.stage() == Stage::Running && w.percent() == 40);
    w.on_fleet(fleet_of("j42", "waiting", 41, "tool_change"), "m1");
    CHECK(w.stage() == Stage::Waiting && w.pause() == "tool_change" && w.confirm_request().path == "/api/v1/jobs/j42/confirm");
    w.on_fleet(fleet_of("j42", "busy", 60, ""), "m1");
    CHECK(w.stage() == Stage::Running && w.pause().empty());
    w.on_fleet(fleet_of("other", "busy", 5, ""), "other-machine");  // another machine: nothing changes
    CHECK(w.stage() == Stage::Running);
    w.on_fleet(fleet_of("", "idle", 0, ""), "m1");  // the machine has no job: ours is over
    CHECK(w.stage() == Stage::Finished && w.percent() == 100);
    CHECK(w.cancel_request().path.empty());

    // a new file starts the flow again
    CHECK(w.choose("outline.plt", "IN;", why) && w.stage() == Stage::FileChosen && w.job_id().empty());
    Json b;
    CHECK(parse_json(w.create_request("m1").body, b) && b.str("kind") == "route");
}

static void a_job_is_followed_again_after_a_reset() {
    // what is kept is the id, the machine and the name; a damaged text follows nothing
    JobMemory m{"j42", "m1", "board.NCD"}, back;
    CHECK(memory_parse(memory_text(m), back) && back.job_id == "j42" && back.machine == "m1" && back.name == "board.NCD");
    CHECK(!memory_parse("", back) && !memory_parse("machine=m1\nname=x\n", back) && !memory_parse("job=\n", back));
    JobMemory sneaky{"j1", "m1", "a\njob=other"};
    CHECK(memory_parse(memory_text(sneaky), back) && back.job_id == "j1");
    CHECK(!memory_parse(std::string("job=") + std::string(80, 'x') + "\n", back));

    // after the reset the screen adopts it and the next reading of the fleet says what it is
    Workflow w;
    CHECK(!w.adopt("", "x") && w.stage() == Stage::Nothing);
    CHECK(w.adopt("j42", "board.NCD") && w.stage() == Stage::Running && w.job_id() == "j42" && w.name() == "board.NCD");
    CHECK(w.cancel_request().path == "/api/v1/jobs/j42/cancel");  // the operator may leave it
    w.on_fleet(fleet_of("j42", "waiting", 41, "tool_change"), "m1");
    CHECK(w.stage() == Stage::Waiting && w.confirm_request().path == "/api/v1/jobs/j42/confirm");
    // or the server no longer has it on the machine: it is over
    Workflow v;
    CHECK(v.adopt("j7", "x.PLT"));
    v.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(v.stage() == Stage::Finished);
}

static void tools_of_a_file_and_the_spindle() {
    // the summary of a drilling file: the tools declared, their diameters (inches are turned into mm) and the holes of each
    const std::string drl = "M48\nMETRIC,TZ\nT1C0.8\nT02C1.0\nT3C3.0\n%\nT1\nX1.0Y1.0\nX2.0Y1.0\nT2\nX3.0Y3.0\nT0\nM30\n";
    FileSummary s = summarize_drill(drl);
    CHECK(s.tools.size() == 3 && s.total == 3 && !s.route);
    CHECK(s.tools[0].number == 1 && s.tools[0].diameter_mm == 0.8 && s.tools[0].count == 2);
    CHECK(s.tools[1].number == 2 && s.tools[1].count == 1 && s.tools[2].number == 3 && s.tools[2].count == 0);
    FileSummary inch = summarize_drill("M48\nINCH,LZ\nT1C0.0315\n%\nT1\nX1Y1\n");
    CHECK(inch.tools.size() == 1 && inch.tools[0].diameter_mm > 0.79 && inch.tools[0].diameter_mm < 0.81 && inch.total == 1);
    CHECK(summarize_drill("").tools.empty() && summarize_drill("garbage\n\n").total == 0);

    // a routing file: the pens and their cuts
    FileSummary r = summarize_route("IN;SP1;PU0,0;PD10,0,10,10;PU;SP2;PU5,5;PD6,6;PU;PD7,7;SP0;");
    CHECK(r.route && r.tools.size() == 2 && r.tools[0].number == 1 && r.tools[0].count == 1 && r.tools[1].number == 2 && r.tools[1].count == 2 && r.total == 3);
    CHECK(summarize_route("IN;PU0,0;PD1,1;").tools.empty());  // no pen taken: nothing to switch

    // switching tools off
    ToolSwitch sw;
    sw.reset(s);
    CHECK(sw.off().empty() && sw.remaining() == 3 && !sw.nothing_left());
    CHECK(sw.toggle(2) && sw.is_off(2) && sw.remaining() == 2 && sw.off().size() == 1);
    CHECK(!sw.toggle(9));  // the file has no such tool
    CHECK(sw.toggle(2) && !sw.is_off(2) && sw.off().empty());
    CHECK(sw.toggle(1) && sw.toggle(2) && sw.nothing_left() && sw.remaining() == 0);

    // the flow: the switches go to the server as `skip_tools`, and a job with nothing left is not sent
    Workflow w;
    std::string why;
    CHECK(w.choose("board.NCD", drl, why) && w.tool_switch().summary().tools.size() == 3);
    Json b;
    CHECK(parse_json(w.create_request("m1").body, b) && b.get("skip_tools") == nullptr);  // all on: the request is the same as before
    CHECK(w.toggle_tool(3) && w.toggle_tool(1));
    CHECK(parse_json(w.create_request("m1").body, b) && b.get("skip_tools") && b.get("skip_tools")->a.size() == 2 && b.get("skip_tools")->a[0].n == 1 && b.get("skip_tools")->a[1].n == 3);
    CHECK(w.toggle_tool(2) && w.nothing_to_do() && w.create_request("m1").path.empty());
    CHECK(w.toggle_tool(2) && !w.nothing_to_do() && !w.create_request("m1").path.empty());
    CHECK(w.choose("other.NCD", drl, why) && w.tool_switch().off().empty());  // a new file starts with every tool on
    CHECK(w.on_created(ok(201, "{\"id\":\"j1\"}"), why) && !w.toggle_tool(1));  // once the job is made it is the server's

    // the spindle of the machine
    const char* spindle = "{\"spindle\":\"vfd\",\"guard\":\"reject\",\"limits\":{},\"active\":{\"min_rpm\":6000,\"max_rpm\":24000,\"max_bit_mm\":6},\"node_max_rpm\":24000}";
    SpindleView v;
    CHECK(spindle_request("m1").path == "/api/v1/machines/m1/spindle" && spindle_request("m1").method == "GET");
    CHECK(parse_spindle(spindle, v) && v.known && v.kind == "vfd" && v.min_rpm == 6000 && v.max_rpm == 24000 && v.guard == "reject");
    CHECK(spindle_ceiling(60000, v) == 24000 && spindle_ceiling(12000, v) == 12000 && spindle_ceiling(0, v) == 0);
    CHECK(parse_spindle("{\"spindle\":\"\",\"guard\":\"reject\",\"active\":null,\"node_max_rpm\":null}", v) && !v.known && spindle_ceiling(24000, v) == 24000);
    CHECK(!parse_spindle("[]", v) && !parse_spindle("nope", v));
}

static void a_stopped_job_goes_on_and_two_programs_follow_each_other() {
    const std::string drl = "M48\nMETRIC,TZ\nT1C0.8\nT2C1.0\n%\nT1\nX1Y1\nX2Y1\nT2\nX3Y3\nX4Y4\nT0\nM30\n";
    const std::string plt = "IN;SP1;PU0,0;PD10,0,10,10;PU;SP2;PU5,5;PD6,6;PU;";
    std::string why;

    // the report of the server about a job: how it ended and what it did
    JobReport jr;
    CHECK(job_report_request("j1").path == "/api/v1/jobs/j1" && job_report_request("j1").method == "GET");
    CHECK(parse_job_report("{\"state\":\"cancelled\",\"message\":\"\",\"holes_done\":2,\"holes_total\":4,\"items_done\":9}", jr) && jr.state == "cancelled" && jr.holes_done == 2 && jr.holes_total == 4);
    CHECK(parse_job_report("{\"state\":\"done\",\"holes_done\":5,\"holes_total\":3}", jr) && jr.holes_total == 5);
    CHECK(!parse_job_report("{\"id\":\"x\"}", jr) && !parse_job_report("[]", jr));
    // the job carries the holes that are already done
    Json b;
    CHECK(parse_json(job_request("m1", false, "a.ncd", "M48\n", "", {}, 0).body, b) && b.get("skip") == nullptr);
    CHECK(parse_json(job_request("m1", false, "a.ncd", "M48\n", "", {2}, 3).body, b) && b.get("skip") && b.get("skip")->n == 3 && b.get("skip_tools")->a.size() == 1);

    // a drilling job is started, the operator stops it after two holes: it ends as stopped, with the holes it did
    Workflow w;
    CHECK(w.choose("board.NCD", drl, why) && w.on_created(ok(201, "{\"id\":\"j1\"}"), why) && w.on_started(ok(200, "{}"), why));
    CHECK(!w.want_report());
    w.on_fleet(fleet_of("j1", "busy", 50, ""), "m1");
    w.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(w.stage() == Stage::Finished && w.want_report() && w.report_request().path == "/api/v1/jobs/j1");
    CHECK(w.on_report(ok(200, "{\"state\":\"cancelled\",\"message\":\"stopped\",\"holes_done\":2,\"holes_total\":4}")));
    CHECK(w.stage() == Stage::Stopped && !w.want_report() && w.done() == 2 && w.total() == 4 && w.can_resume() && w.message() == "stopped");
    CHECK(w.cancel_request().path.empty() && !w.advance());
    // go on: the same file is sent again leaving out the two holes that are done, and once more after a second stop
    CHECK(w.resume(why) && w.stage() == Stage::FileChosen && w.skipped() == 2);
    CHECK(parse_json(w.create_request("m1").body, b) && b.get("skip") && b.get("skip")->n == 2 && b.str("kind") == "drill");
    CHECK(w.on_created(ok(201, "{\"id\":\"j2\"}"), why) && w.on_started(ok(200, "{}"), why));
    w.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(w.on_report(ok(200, "{\"state\":\"failed\",\"message\":\"alarm\",\"holes_done\":1,\"holes_total\":2}")) && w.stage() == Stage::Stopped);
    CHECK(w.resume(why) && w.skipped() == 3 && parse_json(w.create_request("m1").body, b) && b.get("skip")->n == 3);
    // the tools switched off stay off when the job goes on
    CHECK(w.stage() == Stage::FileChosen);

    // a job stopped before any hole cannot go on (it is sent again from the start), and one that was not stopped cannot either
    Workflow z;
    CHECK(z.choose("board.NCD", drl, why) && z.on_created(ok(201, "{\"id\":\"j3\"}"), why) && z.on_started(ok(200, "{}"), why));
    CHECK(!z.can_resume() && !z.resume(why) && !why.empty());
    z.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(z.on_report(ok(200, "{\"state\":\"cancelled\",\"holes_done\":0,\"holes_total\":4}")) && z.stage() == Stage::Stopped && !z.can_resume());
    // a passing error of the server does not lose how the job ended: it is asked again, and the answer that comes later counts
    Workflow y;
    CHECK(y.choose("board.NCD", drl, why) && y.on_created(ok(201, "{\"id\":\"j4\"}"), why) && y.on_started(ok(200, "{}"), why));
    y.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    for (int status : {503, 500, 401, 403, 502}) CHECK(!y.on_report(ok(status, "")) && y.stage() == Stage::Finished && y.want_report() && !y.can_resume());
    CHECK(!y.on_report(ok(200, "<html>")) && y.want_report());
    CHECK(y.on_report(ok(200, "{\"state\":\"done\",\"holes_done\":4,\"holes_total\":4}")) && y.ended_well() && !y.want_report() && !y.take_end_unknown());
    // a server that does not know the job any more ends the asking
    Workflow gone;
    CHECK(gone.choose("board.NCD", drl, why) && gone.on_created(ok(201, "{\"id\":\"j5\"}"), why) && gone.on_started(ok(200, "{}"), why));
    gone.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(!gone.on_report(ok(404, "{}")) && !gone.want_report() && gone.take_end_unknown() && !gone.take_end_unknown());
    // and the asking is not for ever: after the last try the screen says once that it does not know how the job ended
    Workflow never;
    CHECK(never.choose("board.NCD", drl, why) && never.on_created(ok(201, "{\"id\":\"j6\"}"), why) && never.on_started(ok(200, "{}"), why));
    never.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    for (int i = 1; i < Workflow::kReportTries; ++i) CHECK(!never.on_report(ok(503, "")) && never.want_report() && !never.take_end_unknown());
    CHECK(!never.on_report(ok(503, "")) && !never.want_report() && never.take_end_unknown() && !never.ended_well());
    // a job followed again after a reset has no file: it can only go on through the server (see the test of resume-from), not by sending a file again
    Workflow a;
    CHECK(a.adopt("j9", "board.NCD"));
    a.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(a.on_report(ok(200, "{\"state\":\"cancelled\",\"holes_done\":3,\"holes_total\":4}")) && a.stage() == Stage::Stopped && a.can_resume() && a.resumes_by_server());

    // two programs: the drilling first whatever the order the files were chosen in, then the routing
    Workflow c;
    CHECK(c.choose("outline.plt", plt, why) && c.route() && c.next_name().empty());
    CHECK(c.choose("board.NCD", drl, why) && !c.route() && c.name() == "board.NCD" && c.next_name() == "outline.plt");
    c.set_tools("T1C0.8\n");  // the table goes with the drilling file just chosen
    CHECK(parse_json(c.create_request("m1").body, b) && b.str("kind") == "drill" && b.get("files")->str("dtd") == "T1C0.8\n");
    CHECK(!c.advance());  // nothing has run yet
    CHECK(c.on_created(ok(201, "{\"id\":\"d1\"}"), why) && c.on_started(ok(200, "{}"), why));
    c.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(!c.advance());  // it ended, but the server has not said it ended well
    CHECK(c.on_report(ok(200, "{\"state\":\"done\",\"holes_done\":4,\"holes_total\":4}")) && c.stage() == Stage::Finished);
    CHECK(c.advance() && c.stage() == Stage::FileChosen && c.route() && c.name() == "outline.plt" && c.job_id().empty() && c.next_name().empty() && c.percent() == 0);
    CHECK(parse_json(c.create_request("m1").body, b) && b.str("kind") == "route" && b.get("skip") == nullptr);
    CHECK(c.on_created(ok(201, "{\"id\":\"r1\"}"), why) && c.start_request().path == "/api/v1/jobs/r1/start");  // started by the operator through the gate
    CHECK(c.on_started(ok(200, "{}"), why));
    c.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(c.on_report(ok(200, "{\"state\":\"done\",\"holes_done\":3,\"holes_total\":3}")) && !c.advance());  // the end of the job
    // the routing can be stopped and go on too
    Workflow r;
    CHECK(r.choose("outline.plt", plt, why) && r.on_created(ok(201, "{\"id\":\"r2\"}"), why) && r.on_started(ok(200, "{}"), why));
    r.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(r.on_report(ok(200, "{\"state\":\"cancelled\",\"holes_done\":1,\"holes_total\":3}")) && r.resume(why));
    CHECK(parse_json(r.create_request("m1").body, b) && b.str("kind") == "route" && b.get("skip")->n == 1);

    // a drilling file whose tools are all off: the routing is next
    Workflow e;
    CHECK(e.choose("board.NCD", drl, why) && e.choose("outline.plt", plt, why));
    CHECK(e.toggle_tool(1) && e.toggle_tool(2) && e.nothing_to_do() && e.create_request("m1").path.empty());
    CHECK(e.skip_empty() && e.route() && !e.nothing_to_do() && !e.create_request("m1").path.empty());
    Workflow f;
    CHECK(f.choose("board.NCD", drl, why) && f.toggle_tool(1) && f.toggle_tool(2) && !f.skip_empty());  // no program after it
    // choosing a file once a job was sent starts all over again
    CHECK(c.choose("another.NCD", drl, why) && c.next_name().empty() && !c.route() && c.skipped() == 0);
}

static void a_stopped_job_goes_on_through_the_server() {
    const std::string drl = "M48\nMETRIC,TZ\nT1C0.8\nT2C1.0\n%\nT1\nX1Y1\nX2Y1\nT2\nX3Y3\nX4Y4\nT0\nM30\n";
    std::string why;
    Json b;
    // the request is the route of the server, with no file in it
    CHECK(job_resume_from_request("j1").method == "POST" && job_resume_from_request("j1").path == "/api/v1/jobs/j1/resume-from" && job_resume_from_request("j1").body == "{}");
    JobReport jr;
    CHECK(parse_job_report("{\"state\":\"cancelled\",\"kind\":\"route\",\"holes_done\":1,\"holes_total\":3}", jr) && jr.kind == "route");

    // a job stopped after two holes: the server makes the new one, ready and not started, and says where it comes from
    Workflow w;
    CHECK(w.choose("board.NCD", drl, why) && w.on_created(ok(201, "{\"id\":\"j1\"}"), why) && w.on_started(ok(200, "{}"), why));
    CHECK(w.resume_request().path.empty());  // it is not stopped yet
    w.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(w.on_report(ok(200, "{\"state\":\"cancelled\",\"kind\":\"drill\",\"holes_done\":2,\"holes_total\":4}")) && w.can_resume() && w.resumes_by_server());
    Request q = w.resume_request();
    CHECK(q.method == "POST" && q.path == "/api/v1/jobs/j1/resume-from");
    CHECK(w.resume_request().path.empty());  // a second touch does not ask again while the answer is awaited
    CHECK(w.on_resume_from(ok(201, "{\"id\":\"j2\",\"state\":\"ready\",\"resumed_from\":\"j1\",\"kind\":\"drill\"}"), why) == ResumeStep::Made);
    CHECK(w.stage() == Stage::Ready && w.job_id() == "j2" && w.resumed_from() == "j1" && w.skipped() == 2 && !w.can_resume());
    CHECK(w.create_request("m1").path.empty());                         // nothing is sent again: the server has the file
    CHECK(w.start_request().path == "/api/v1/jobs/j2/start");           // the operator starts it, through the gate; nothing starts by itself
    CHECK(w.on_started(ok(200, "{}"), why) && w.stage() == Stage::Running);
    // a second stop goes on from the job in turn, and the sums add up
    w.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(w.on_report(ok(200, "{\"state\":\"failed\",\"holes_done\":1,\"holes_total\":2}")) && w.resume_request().path == "/api/v1/jobs/j2/resume-from");
    CHECK(w.on_resume_from(ok(200, "{\"id\":\"j3\",\"resumed_from\":\"j2\"}"), why) == ResumeStep::Made && w.skipped() == 3 && w.resumed_from() == "j2" && w.job_id() == "j3");
    // choosing another file forgets where the job came from
    CHECK(w.choose("other.NCD", drl, why) && w.resumed_from().empty());

    // the link did not get through: it may be asked again
    Workflow n;
    CHECK(n.choose("board.NCD", drl, why) && n.on_created(ok(201, "{\"id\":\"j4\"}"), why) && n.on_started(ok(200, "{}"), why));
    n.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(n.on_report(ok(200, "{\"state\":\"cancelled\",\"holes_done\":1,\"holes_total\":4}")) && !n.resume_request().path.empty());
    n.resume_failed();
    CHECK(!n.resume_request().path.empty());

    // 409 not_stopped: the server says the job is not stopped; the screen stays as it was and can ask again
    CHECK(n.on_resume_from(ok(409, "{\"error\":\"not_stopped\",\"detail\":\"the job is running\"}"), why) == ResumeStep::Refused && why == "not_stopped: the job is running");
    CHECK(n.stage() == Stage::Stopped && n.can_resume() && !n.resume_request().path.empty());
    // 404 for a job the server no longer has is not an old server
    CHECK(n.on_resume_from(ok(404, "{\"error\":\"unknown_job\"}"), why) == ResumeStep::Refused && n.resumes_by_server());
    // 422 no_work: nothing is left to do, the button goes away
    CHECK(n.on_resume_from(ok(422, "{\"error\":\"no_work\",\"detail\":\"every hole is done\"}"), why) == ResumeStep::Refused && why == "no_work: every hole is done");
    CHECK(!n.can_resume() && n.resume_request().path.empty() && n.stage() == Stage::Stopped);
    // an answer that is a success but has no job in it is not taken for one
    Workflow m;
    CHECK(m.choose("board.NCD", drl, why) && m.on_created(ok(201, "{\"id\":\"j5\"}"), why) && m.on_started(ok(200, "{}"), why));
    m.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(m.on_report(ok(200, "{\"state\":\"cancelled\",\"holes_done\":1,\"holes_total\":4}")) && m.resume_request().path == "/api/v1/jobs/j5/resume-from");
    CHECK(m.on_resume_from(ok(200, "{}"), why) == ResumeStep::Refused && m.stage() == Stage::Stopped && m.skipped() == 0);

    // an old server (404 or 405 on the route): the screen falls back to sending the file it keeps, with the skip it works out
    Workflow o;
    CHECK(o.choose("board.NCD", drl, why) && o.on_created(ok(201, "{\"id\":\"j6\"}"), why) && o.on_started(ok(200, "{}"), why));
    o.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(o.on_report(ok(200, "{\"state\":\"cancelled\",\"holes_done\":2,\"holes_total\":4}")) && !o.resume_request().path.empty());
    CHECK(o.on_resume_from(ok(404, ""), why) == ResumeStep::Fallback);
    CHECK(o.stage() == Stage::FileChosen && o.skipped() == 2 && parse_json(o.create_request("m1").body, b) && b.get("skip") && b.get("skip")->n == 2);
    CHECK(o.on_created(ok(201, "{\"id\":\"j7\"}"), why) && o.on_started(ok(200, "{}"), why));
    o.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(o.on_report(ok(200, "{\"state\":\"cancelled\",\"holes_done\":1,\"holes_total\":2}")));
    CHECK(!o.resumes_by_server() && o.resume_request().path.empty() && o.can_resume());  // the screen remembers the server is an old one
    CHECK(o.resume(why) && o.skipped() == 3);
    Workflow o2;
    CHECK(o2.choose("board.NCD", drl, why) && o2.on_created(ok(201, "{\"id\":\"j8\"}"), why) && o2.on_started(ok(200, "{}"), why));
    o2.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(o2.on_report(ok(200, "{\"state\":\"failed\",\"holes_done\":1,\"holes_total\":4}")) && o2.resume_request().path == "/api/v1/jobs/j8/resume-from");
    CHECK(o2.on_resume_from(ok(405, "Method Not Allowed"), why) == ResumeStep::Fallback && o2.stage() == Stage::FileChosen && o2.skipped() == 1);

    // after a reset the screen has no file: with the new server it goes on all the same; with an old one it cannot
    Workflow a;
    CHECK(a.adopt("j9", "outline.PLT"));
    a.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(a.on_report(ok(200, "{\"state\":\"cancelled\",\"kind\":\"route\",\"holes_done\":1,\"holes_total\":3}")) && a.route() && a.can_resume());
    CHECK(a.resume_request().path == "/api/v1/jobs/j9/resume-from");
    CHECK(a.on_resume_from(ok(200, "{\"id\":\"j10\",\"resumed_from\":\"j9\",\"kind\":\"route\"}"), why) == ResumeStep::Made);
    CHECK(a.stage() == Stage::Ready && a.job_id() == "j10" && a.resumed_from() == "j9" && a.route() && a.skipped() == 1 && a.start_request().path == "/api/v1/jobs/j10/start");
    Workflow a2;
    CHECK(a2.adopt("j11", "board.NCD"));
    a2.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(a2.on_report(ok(200, "{\"state\":\"failed\",\"holes_done\":2,\"holes_total\":4}")) && !a2.resume_request().path.empty());
    CHECK(a2.on_resume_from(ok(404, ""), why) == ResumeStep::Refused && !why.empty() && a2.stage() == Stage::Stopped && !a2.can_resume());
}

static void a_job_is_held_and_a_stop_reaches_the_job_of_the_machine() {
    Workflow w;
    std::string why;
    CHECK(w.choose("board.NCD", "M48\n", why));
    CHECK(w.on_created(ok(201, "{\"id\":\"j42\"}"), why));
    CHECK(w.pause_request().path.empty() && w.release_request().path.empty());  // nothing runs yet
    CHECK(w.on_started(ok(200, "{}"), why));
    // a pause holds the job on the server and never cancels it
    CHECK(w.pause_request().path == "/api/v1/jobs/j42/pause" && w.pause_request().method == "POST");
    CHECK(w.cancel_request().path == "/api/v1/jobs/j42/cancel");
    w.on_fleet(fleet_of("j42", "waiting", 30, "hold"), "m1");
    CHECK(w.stage() == Stage::Waiting && w.held() && !w.tool_wait());
    CHECK(w.held_clear());  // a drilling job of this screen: its waits are told apart from those of a G-code job
    CHECK(w.release_request().path == "/api/v1/jobs/j42/resume" && w.pause_request().path.empty());
    CHECK(w.confirm_request().path.empty());  // a held job is not at a tool change
    w.on_fleet(fleet_of("j42", "waiting", 30, "resume"), "m1");
    CHECK(w.held() && w.release_request().path == "/api/v1/jobs/j42/resume");
    CHECK(w.resume_wait());  // a job that goes on after a stop: the screen says what letting it go does
    CHECK(!w.power_wait());
    // the second question, before the spindle or the laser goes on, is read from the answer of the server and said apart
    FleetView second;
    CHECK(parse_fleet("{\"machines\":[{\"id\":\"m1\",\"state\":\"waiting\",\"job\":{\"id\":\"j42\",\"pause\":{\"kind\":\"resume\",\"power_on\":true}}}]}", second));
    w.on_fleet(second, "m1");
    CHECK(w.power_wait() && w.held() && !w.plunge_wait());
    // the question before the tool goes down is read and said apart too
    FleetView third;
    CHECK(parse_fleet("{\"machines\":[{\"id\":\"m1\",\"state\":\"waiting\",\"job\":{\"id\":\"j42\",\"pause\":{\"kind\":\"resume\",\"plunge\":true}}}]}", third));
    w.on_fleet(third, "m1");
    CHECK(w.plunge_wait() && w.held() && !w.power_wait());
    w.on_fleet(fleet_of("j42", "busy", 31, ""), "m1");
    CHECK(w.stage() == Stage::Running && !w.held() && w.release_request().path.empty());
    CHECK(!w.held_clear());
    // the tool change is answered with confirm, not with resume
    w.on_fleet(fleet_of("j42", "waiting", 50, "tool_change"), "m1");
    CHECK(w.tool_wait() && !w.held());
    CHECK(w.confirm_request().path == "/api/v1/jobs/j42/confirm" && w.release_request().path.empty());
    // an answer carries the question the operator was looking at; a server that names none gets none
    CHECK(w.question().empty() && w.confirm_request().body == "{}");
    FleetView asking = fleet_of("j42", "waiting", 50, "tool_change");
    asking.machines[0].pause_question = "q0a1b2c3";
    w.on_fleet(asking, "m1");
    CHECK(w.question() == "q0a1b2c3" && w.confirm_request().body == "{\"question\":\"q0a1b2c3\"}");
    CHECK(w.confirm_request("q4d5e6f7").body == "{\"question\":\"q4d5e6f7\"}");  // the one shown when it was pressed, not the one of now
    asking.machines[0].pause_kind = "hold";
    w.on_fleet(asking, "m1");
    CHECK(w.release_request().body == "{\"question\":\"q0a1b2c3\"}" && w.release_request("").body == "{}");
    w.on_fleet(fleet_of("j42", "busy", 51, ""), "m1");
    CHECK(w.question().empty());
    FleetView read;
    CHECK(parse_fleet("{\"machines\":[{\"id\":\"m1\",\"job\":{\"id\":\"j1\",\"pause\":{\"kind\":\"hold\",\"question\":\"q0a1b2c3\"}}}]}", read));
    CHECK(read.machines[0].pause_question == "q0a1b2c3");

    // the stop of the machine goes first and needs no job id; the cancel of the jobs the fleet shows is the backup for a server without that route
    Workflow other;
    const std::string machine_stop = "/api/v1/machines/m1/stop";
    std::vector<Request> stops = other.stop_requests(FleetView{}, "m1");  // nothing known about a job: the machine is stopped all the same
    CHECK(stops.size() == 1 && stops[0].method == "POST" && stops[0].path == machine_stop);
    CHECK(other.stop_requests(FleetView{}, "").empty());  // no machine named and no job known
    FleetView desk = fleet_of("desk7", "busy", 10, "");
    stops = other.stop_requests(desk, "m1");
    CHECK(stops.size() == 2 && stops[0].path == machine_stop && stops[1].path == "/api/v1/jobs/desk7/cancel");
    stops = other.stop_requests(desk, "another");  // a fleet that shows no job on this machine: only the stop of the machine
    CHECK(stops.size() == 1 && stops[0].path == "/api/v1/machines/another/stop");
    // both the job of the fleet and the own one when they differ; once when they are the same
    stops = w.stop_requests(desk, "m1");
    CHECK(stops.size() == 3 && stops[0].path == machine_stop && stops[1].path == "/api/v1/jobs/desk7/cancel" && stops[2].path == "/api/v1/jobs/j42/cancel");
    stops = w.stop_requests(fleet_of("j42", "busy", 50, ""), "m1");
    CHECK(stops.size() == 2 && stops[0].path == machine_stop && stops[1].path == "/api/v1/jobs/j42/cancel");
    // an own job that the fleet has not shown yet is stopped too, and so is one that is only ready
    stops = w.stop_requests(FleetView{}, "m1");
    CHECK(stops.size() == 2 && stops[0].path == machine_stop && stops[1].path == "/api/v1/jobs/j42/cancel");
    Workflow ready;
    CHECK(ready.choose("board.NCD", "M48\n", why) && ready.on_created(ok(201, "{\"id\":\"r1\"}"), why));
    stops = ready.stop_requests(FleetView{}, "m1");
    CHECK(stops.size() == 2 && stops[0].path == machine_stop && stops[1].path == "/api/v1/jobs/r1/cancel");

    // a laser is stopped through the emergency stop of its plugin, with a job or without one; the old stop of a machine is never sent for it
    const std::string laser_stop = "/api/v1/work/machines/l1/emergency-stop";
    stops = other.stop_requests(FleetView{}, "l1", true);  // no job known: the emergency stop is sent all the same
    CHECK(stops.size() == 1 && stops[0].method == "POST" && stops[0].path == laser_stop);
    CHECK(other.stop_requests(FleetView{}, "", true).empty());
    FleetView plugins;
    WorkMachine lm;
    lm.id = "l1";
    lm.plugin = "laser";
    lm.job = "w9";
    plugins.work.push_back(lm);
    WorkMachine idle;
    idle.id = "l2";
    idle.plugin = "laser";
    plugins.work.push_back(idle);
    stops = other.stop_requests(plugins, "l1", true);  // the cancel of the job of the plugin is the backup for a server from before the route
    CHECK(stops.size() == 2 && stops[0].path == laser_stop && stops[1].path == "/api/v1/work/jobs/w9/cancel");
    stops = other.stop_requests(plugins, "l2", true);  // a machine of the plugin with no job: only the emergency stop
    CHECK(stops.size() == 1 && stops[0].path == "/api/v1/work/machines/l2/emergency-stop");
    stops = other.stop_requests(plugins, "l1", false);  // what the server says the machine is counts, whatever the settings of the screen say
    CHECK(stops.size() == 2 && stops[0].path == laser_stop && stops[1].path == "/api/v1/work/jobs/w9/cancel");
    // the own job of the screen is still cancelled after the emergency stop, and the job of the fleet too
    stops = w.stop_requests(desk, "m1", true);
    CHECK(stops.size() == 3 &&stops[0].path == "/api/v1/work/machines/m1/emergency-stop" && stops[1].path == "/api/v1/jobs/desk7/cancel" && stops[2].path == "/api/v1/jobs/j42/cancel");

    // a CNC machine of the `cnc` plugin has no stop of a machine: it gets the emergency stop, which latches it, and the cancel of its job
    FleetView router;
    WorkMachine c1;
    c1.id = "c1";
    c1.plugin = "cnc";
    c1.job = "w3";
    router.work.push_back(c1);
    stops = other.stop_requests(router, "c1", false, true);
    CHECK(stops.size() == 2 && stops[0].path == "/api/v1/work/machines/c1/emergency-stop" && stops[1].path == "/api/v1/work/jobs/w3/cancel");
    CHECK(is_work_emergency_stop(stops[0]));
    // nobody has told yet what the machine is (no reading, or the network was cut before the first one): both stops go
    stops = other.stop_requests(FleetView{}, "c1", false, true);
    CHECK(stops.size() == 2 && stops[0].path == "/api/v1/machines/c1/stop" && stops[1].path == "/api/v1/work/machines/c1/emergency-stop");
    CHECK(other.stop_requests(FleetView{}, "", false, true).empty());
    // a drilling machine of the server, told by the fleet or as a machine of its plugin, keeps its own stop only
    FleetView drill;
    MachineRow row;
    row.id = "m1";
    drill.machines.push_back(row);
    stops = other.stop_requests(drill, "m1", false, true);
    CHECK(stops.size() == 1 && stops[0].path == machine_stop);
    FleetView bungard;
    WorkMachine bm;
    bm.id = "m1";
    bm.plugin = "bungard";
    bungard.work.push_back(bm);
    stops = other.stop_requests(bungard, "m1", false, true);
    CHECK(stops.size() == 1 && stops[0].path == machine_stop);

    // a pick and place machine has no emergency stop on the server: its job is cancelled, which is what stops it
    FleetView placer;
    WorkMachine p1;
    p1.id = "m1";
    p1.plugin = "pnp";
    p1.job = "wj-1";
    placer.work.push_back(p1);
    stops = other.stop_requests(placer, "m1");
    CHECK(stops.size() == 2 && stops[0].path == machine_stop && stops[1].method == "POST" && stops[1].path == "/api/v1/work/jobs/wj-1/cancel");
    // any other plugin with a job in hand, the same
    placer.work[0].plugin = "bambu";
    stops = other.stop_requests(placer, "m1");
    CHECK(stops.size() == 2 && stops[1].path == "/api/v1/work/jobs/wj-1/cancel");
    // a 3D printer of its plugin has an emergency stop, and its print is cancelled too
    placer.work[0].plugin = "printer3d";
    stops = other.stop_requests(placer, "m1");
    CHECK(stops.size() == 2 && stops[0].path == "/api/v1/work/machines/m1/emergency-stop" && stops[1].path == "/api/v1/work/jobs/wj-1/cancel");
    // an answer of that stop that says it did not reach the machine is not a stop
    std::string lost;
    CHECK(stop_not_delivered("{\"ok\":false,\"outcome\":\"not_reached\",\"printer_reached\":false,\"detail\":\"look at the machine\"}", lost) && lost == "look at the machine");
    CHECK(!stop_not_delivered("{\"ok\":true,\"outcome\":\"asked\",\"printer_reached\":true}", lost));
}

// What the screen may say of a stop: the server taking a request is not the order arriving.
static void a_stop_says_what_became_of_it() {
    const Request machine = machine_stop_request("m1"), emergency = work_emergency_stop_request("m1"), cancel = work_job_cancel_request("wj-1");
    std::string d;
    CHECK(stop_answer(machine, 200, "{\"ok\":true,\"stopped\":true,\"outcome\":\"stopped\"}", d) == StopAnswer::Stopped);
    CHECK(stop_answer(machine, 200, "{\"ok\":true,\"stopped\":false,\"outcome\":\"asked\"}", d) == StopAnswer::Taken);
    CHECK(stop_answer(machine, 200, "{\"ok\":false,\"stopped\":false,\"outcome\":\"idle\"}", d) == StopAnswer::Idle);
    CHECK(stop_answer(machine, 200, "{\"stopped\":false}", d) == StopAnswer::Idle);  // a server from before `outcome`
    CHECK(stop_answer(machine, 200, "{\"outcome\":\"no_answer\",\"detail\":\"silent\"}", d) == StopAnswer::NotReached && d == "silent");
    CHECK(stop_answer(machine, 200, "{\"outcome\":\"error\"}", d) == StopAnswer::NotReached);
    CHECK(stop_answer(emergency, 200, "{\"controller\":{\"sent\":false,\"detail\":\"no link\"}}", d) == StopAnswer::NotReached && d == "no link");
    CHECK(stop_answer(cancel, 200, "{\"id\":\"wj-1\"}", d) == StopAnswer::Taken);
    CHECK(stop_answer(cancel, 409, "", d) == StopAnswer::Idle && stop_answer(emergency, 409, "", d) == StopAnswer::Refused);
    CHECK(stop_answer(machine, 401, "", d) == StopAnswer::Again && stop_answer(machine, 503, "", d) == StopAnswer::Again && stop_answer(machine, 500, "", d) == StopAnswer::Again);
    CHECK(stop_answer(emergency, 501, "", d) == StopAnswer::NoRoute && stop_answer(machine, 404, "", d) == StopAnswer::NoRoute);
    CHECK(stop_answer(machine, 403, "", d) == StopAnswer::Refused);

    StopRound none;  // a pick and place machine whose job the screen did not know: only the stop of a machine, which the server does not have
    none.answered(machine, StopAnswer::NoRoute);
    CHECK(none.delivered() && none.verdict() == StopVerdict::Refused);
    StopRound plugin;
    plugin.answered(machine, StopAnswer::NoRoute);
    plugin.answered(cancel, StopAnswer::Taken);
    CHECK(plugin.delivered() && plugin.verdict() == StopVerdict::Sent);
    StopRound expired;
    expired.answered(machine, StopAnswer::Again);
    CHECK(!expired.delivered() && expired.verdict() == StopVerdict::Unanswered);
    StopRound half;  // the emergency stop got no answer: the cancel that was taken does not stand for it
    half.unanswered(emergency);
    half.answered(cancel, StopAnswer::Taken);
    CHECK(!half.delivered() && half.verdict() == StopVerdict::Unanswered);
    StopRound backup;  // the emergency stop was taken and only the backup got no answer: asked again, without the red line
    backup.answered(emergency, StopAnswer::Taken);
    backup.unanswered(cancel);
    CHECK(!backup.delivered() && backup.verdict() == StopVerdict::Sent);
    StopRound lost;
    lost.answered(machine, StopAnswer::Taken);
    lost.answered(emergency, StopAnswer::NotReached);
    CHECK(!lost.delivered() && lost.verdict() == StopVerdict::NotReached);
    StopRound idle;
    idle.answered(machine, StopAnswer::Idle);
    idle.answered(emergency, StopAnswer::NoRoute);
    CHECK(idle.delivered() && idle.verdict() == StopVerdict::Idle);

    StopLine line;
    CHECK(line.after(StopVerdict::Unanswered) == StopLine::Do::Show && line.after(StopVerdict::Idle) == StopLine::Do::Clear);
    CHECK(line.after(StopVerdict::Refused) == StopLine::Do::Show && line.after(StopVerdict::Sent) == StopLine::Do::Clear);
    CHECK(line.after(StopVerdict::NotReached) == StopLine::Do::Show && line.after(StopVerdict::Idle) == StopLine::Do::Keep);
    CHECK(line.after(StopVerdict::Unanswered) == StopLine::Do::Keep && line.after(StopVerdict::Sent) == StopLine::Do::Clear);
}

// The machines of the plugins: how often they are read and what a failed reading leaves (a stop cancels the job this list says).
static void the_job_of_a_plugin_machine_is_not_forgotten() {
    MachineRow row;
    row.id = "m1";
    const std::vector<MachineRow> listed = {row};
    CHECK(work_machines_due(0, listed, "m1") && !work_machines_due(1, listed, "m1") && work_machines_due(5, listed, "m1"));
    CHECK(work_machines_due(1, listed, "pnp-1") && !work_machines_due(1, listed, ""));
    std::vector<WorkMachine> held;
    hold_work_machines(held, true, 200, "{\"machines\":[{\"id\":\"pnp-1\",\"plugin\":\"pnp\",\"job\":\"wj-1\"}]}");
    CHECK(held.size() == 1);
    hold_work_machines(held, false, 0, "");
    hold_work_machines(held, true, 503, "");
    hold_work_machines(held, true, 401, "");
    hold_work_machines(held, true, 200, "<html>");
    CHECK(held.size() == 1 && held[0].id == "pnp-1");
    hold_work_machines(held, true, 404, "");
    CHECK(held.empty());
}

static void a_gcode_program_is_a_job_of_its_own() {
    Workflow w;
    std::string why;
    CHECK(kind_of_file("cut.nc") == FileKind::Gcode);
    CHECK(w.choose("frame.nc", "G0 X1\nG1 X5 F100\n", why) && w.stage() == Stage::FileChosen && w.gcode() && !w.route());
    CHECK(!w.nothing_to_do() && w.tool_switch().summary().tools.empty());
    Request create = w.create_request("m1");
    Json b;
    CHECK(create.path == "/api/v1/machines/m1/jobs" && parse_json(create.body, b) && b.str("kind") == "gcode" && b.str("name") == "frame.nc");
    CHECK(b.str("gcode") == "G0 X1\nG1 X5 F100\n" && b.get("skip") == nullptr);
    CHECK(w.create_request("").path.empty());
    CHECK(parse_json(job_gcode_request("m1", "a.nc", "G0 X1", 7).body, b) && b.get("skip") && b.get("skip")->n == 7);
    CHECK(w.on_created(ok(201, "{\"id\":\"g1\"}"), why) && w.stage() == Stage::Ready);
    CHECK(w.start_request().path == "/api/v1/jobs/g1/start");
    CHECK(w.on_started(ok(200, "{}"), why));
    // a stop of the program: the server counts lines and makes the new job itself; the screen has no file to send again
    w.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(w.on_report(ok(200, "{\"state\":\"cancelled\",\"kind\":\"gcode\",\"items_done\":12,\"items_total\":40}")) && w.stage() == Stage::Stopped);
    CHECK(w.done() == 12 && w.total() == 40 && w.can_resume() && !w.resume_request().path.empty());
    CHECK(w.on_resume_from(ok(404, ""), why) == ResumeStep::Refused && !w.can_resume());  // an old server: no file fallback for a program
    // a drilling or routing file after a program starts a new job, and a program after them too
    CHECK(w.choose("board.NCD", "M48\n", why) && !w.gcode());
    CHECK(w.choose("outline.plt", "IN;", why) && w.next_name().empty() == false);
    CHECK(w.choose("frame.nc", "G0 X1\n", why) && w.gcode() && w.next_name().empty());
    CHECK(w.choose("outline.plt", "IN;", why) && !w.gcode() && w.next_name().empty());
    // a screen that followed the job again after a reset learns from the server that it is a program
    Workflow a;
    CHECK(a.adopt("g9", "frame.nc"));
    a.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(a.on_report(ok(200, "{\"state\":\"failed\",\"kind\":\"gcode\",\"items_done\":3,\"items_total\":9}")) && a.gcode() && a.can_resume());
}

static bool near_to(double a, double b) { return a - b < 0.001 && b - a < 0.001; }

static void the_box_of_a_file_and_the_table() {
    // a metric drilling file with points: the box is where the holes lie
    FileSummary d = summarize_drill("M48\nMETRIC\nT1C0.8\n%\nT1\nX010.0Y020.0\nX110.5Y070.0\nM30\n");
    CHECK(d.box.known && near_to(d.box.width(), 100.5) && near_to(d.box.depth(), 50.0));
    // a Bungard file in whole thousandths of an inch: 2.050 in to 4.050 in is 50.8 mm; a coordinate left out holds the one before
    FileSummary i = summarize_drill("INCH\nT1C0.03\nT1\nX02050Y01538\nX04050\nY02538\n", "mils");
    CHECK(i.box.known && !i.format_unknown && near_to(i.box.width(), 50.8) && near_to(i.box.depth(), 25.4));
    // a file with no coordinates has no box
    CHECK(!summarize_drill("M48\nT1C0.8\n%\nT1\nM30\n").box.known);
    // a routing file: plotter steps, 40 to the millimetre; the moves of the pen up count too
    FileSummary r = summarize_route("IN;SP1;PU400,800;PD2400,800,2400,2800;PU;SP2;PU2000,1000;PD2200,1200;PU;");
    CHECK(r.box.known && near_to(r.box.min_x, 10) && near_to(r.box.max_x, 60) && near_to(r.box.min_y, 20) && near_to(r.box.max_y, 70));

    // the board against the table: lying, turned, too big in both ways, unknown
    Box b;
    b.add(0, 0);
    b.add(160, 100);
    CHECK(fit_on_table(b, 495, 325).kind == FitKind::Fits);
    Box big;
    big.add(0, 0);
    big.add(320, 480);
    CHECK(fit_on_table(big, 495, 325).kind == FitKind::FitsTurned);
    Box huge;
    huge.add(0, 0);
    huge.add(510, 1150);
    Fit f = fit_on_table(huge, 495, 325);
    CHECK(f.kind == FitKind::TooBig && near_to(f.over_w, 15) && near_to(f.over_d, 825));
    Box wide;
    wide.add(0, 0);
    wide.add(520, 300);
    f = fit_on_table(wide, 495, 325);
    CHECK(f.kind == FitKind::TooBig && near_to(f.over_w, 25) && near_to(f.over_d, 0));
    CHECK(fit_on_table(Box{}, 495, 325).kind == FitKind::Unknown);
    CHECK(fit_on_table(b, 0, 325).kind == FitKind::Unknown);
    CHECK(fit_on_table(wide, 600, 500).kind == FitKind::Fits);  // another table, another answer

    // the table of the machine from the configuration file the server keeps: the course less the offset
    const std::string machine =
        "{\"id\":\"m1\",\"cfg\":\"SER1\\nV1.0\\nC:\\\\DATA\\n*.NCD\\n1.0000 * scale x\\n1.0000\\n05.00 * offset x\\n05.00\\n0500.00 * course x\\n0330.00\\n\"}";
    TableSize t;
    CHECK(machine_request("m1").path == "/api/v1/machines/m1" && machine_request("m1").method == "GET");
    CHECK(parse_machine_table(machine, t) && t.known() && near_to(t.width, 495) && near_to(t.depth, 325));
    CHECK(!parse_machine_table("{\"id\":\"m1\"}", t) && !parse_machine_table("[]", t) && !parse_machine_table("{\"cfg\":\"a\\nb\\n\"}", t));
    CHECK(!parse_machine_table("{\"cfg\":\"a\\nb\\nc\\nd\\n1\\n1\\n0\\n0\\n0\\n0\\n\"}", t));  // a table of nothing is no table

    // the screen's advice: the chosen file against the table, and nothing is refused
    Workflow w;
    std::string why;
    CHECK(w.choose("board.ncd", "M48\nMETRIC\nT1C0.8\n%\nT1\nX0.0Y0.0\nX520.0Y300.0\nM30\n", why));
    JobAdvice a = w.advice(t);
    CHECK(a.fit.kind == FitKind::TooBig && near_to(a.board_w, 520) && near_to(a.board_d, 300) && near_to(a.table_w, 495) && near_to(a.fit.over_w, 25));
    CHECK(w.create_request("m1").path == "/api/v1/machines/m1/jobs");  // the warning does not block the job
    CHECK(w.advice(TableSize{}).fit.kind == FitKind::Unknown);
    CHECK(w.choose("small.ncd", "M48\nMETRIC\nT1C0.8\n%\nT1\nX0.0Y0.0\nX20.0Y30.0\nM30\n", why));
    CHECK(w.advice(t).fit.kind == FitKind::Fits);
}

static void a_stopped_or_failed_job_is_not_a_finished_one() {
    const std::string drl = "M48\nMETRIC\nT1C0.8\n%\nT1\nX1Y1\nX2Y1\nX3Y3\nX4Y4\nM30\n";
    std::string why;
    auto leave = [&](Workflow& w) {
        w.on_fleet(fleet_of("j1", "busy", 50, ""), "m1");
        w.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    };

    // gone from the machine, the server not asked yet: it is not finished, not stopped and not to be forgotten
    Workflow w;
    CHECK(w.choose("board.NCD", drl, why) && w.on_created(ok(201, "{\"id\":\"j1\"}"), why) && w.on_started(ok(200, "{}"), why));
    leave(w);
    CHECK(w.stage() == Stage::Finished && w.outcome() == Outcome::None && !w.ended_well() && !w.settled() && w.want_report());
    // the link fails: still not finished
    CHECK(!w.ended_well());

    // cancelled: stopped, with the work done kept to go on from
    CHECK(w.on_report(ok(200, "{\"state\":\"cancelled\",\"message\":\"stopped by the operator\",\"holes_done\":2,\"holes_total\":4}")));
    CHECK(w.stage() == Stage::Stopped && w.outcome() == Outcome::Cancelled && !w.ended_well() && w.settled());
    CHECK(w.can_resume() && w.done() == 2 && w.message() == "stopped by the operator" && !w.advance());

    // failed: the reason of the server is kept, and the job can go on from the holes it did
    Workflow f;
    CHECK(f.choose("board.NCD", drl, why) && f.on_created(ok(201, "{\"id\":\"j1\"}"), why) && f.on_started(ok(200, "{}"), why));
    leave(f);
    CHECK(f.on_report(ok(200, "{\"state\":\"failed\",\"message\":\"the node lost the link\",\"holes_done\":1,\"holes_total\":4}")));
    CHECK(f.stage() == Stage::Stopped && f.outcome() == Outcome::Failed && f.message() == "the node lost the link" && f.can_resume() && !f.ended_well() && f.settled());

    // done: the only way to be finished
    Workflow d;
    CHECK(d.choose("board.NCD", drl, why) && d.on_created(ok(201, "{\"id\":\"j1\"}"), why) && d.on_started(ok(200, "{}"), why));
    leave(d);
    CHECK(d.on_report(ok(200, "{\"state\":\"done\",\"holes_done\":4,\"holes_total\":4}")));
    CHECK(d.stage() == Stage::Finished && d.outcome() == Outcome::Done && d.ended_well() && d.settled());

    // an answer that says neither: not finished either
    Workflow o;
    CHECK(o.choose("board.NCD", drl, why) && o.on_created(ok(201, "{\"id\":\"j1\"}"), why) && o.on_started(ok(200, "{}"), why));
    leave(o);
    CHECK(!o.on_report(ok(200, "{\"state\":\"running\"}")) && !o.ended_well() && !o.settled() && o.outcome() == Outcome::None);

    // a new file forgets how the last job ended
    CHECK(w.choose("other.NCD", drl, why) && w.outcome() == Outcome::None);
}

static void the_notes_of_the_server_about_a_job() {
    std::string why;
    Workflow w;
    CHECK(w.choose("board.NCD", "M48\nMETRIC\nT1C0.8\n%\nT1\nX1Y1\nM30\n", why));
    CHECK(w.advice(TableSize{}).notes.empty());
    const std::string made =
        "{\"id\":\"j9\",\"state\":\"ready\",\"view\":{\"kind\":\"drill\",\"spindle_warnings\":["
        "{\"code\":\"rpm_above_max\",\"tool\":3,\"value\":30000,\"limit\":24000},"
        "{\"code\":\"feed_z_above_max\",\"tool\":3,\"value\":900,\"limit\":600}]}}";
    CHECK(w.on_created(ok(201, made), why) && w.stage() == Stage::Ready);
    JobAdvice a = w.advice(TableSize{});
    CHECK(a.notes.size() == 2 && a.notes[0].code == "rpm_above_max" && a.notes[0].tool == 3 && a.notes[0].value == 30000 && a.notes[0].limit == 24000);
    CHECK(a.notes[1].code == "feed_z_above_max" && a.notes[1].value == 900 && a.notes[1].limit == 600);
    // a job with none, damaged answers and answers that are not objects give none
    CHECK(parse_job_notes("{\"id\":\"j\",\"view\":{\"spindle_warnings\":[]}}").empty());
    CHECK(parse_job_notes("{\"id\":\"j\"}").empty() && parse_job_notes("not json").empty() && parse_job_notes("[]").empty());
    CHECK(parse_job_notes("{\"view\":{\"spindle_warnings\":[{\"tool\":1},3,\"x\"]}}").empty());
    // the notes belong to the job: a new file forgets them
    CHECK(w.choose("next.NCD", "M48\nT1C0.8\n%\nT1\nX1Y1\nM30\n", why) && w.advice(TableSize{}).notes.empty());
}

// A drilling file whose tools are used in another order than their numbers: T3 first, then T1, then T2 (the order the server works them in).
static void a_drilling_file_that_does_not_say_its_numbers() {
    // an INCH header with nothing else, and no header at all: without a choice the holes are counted and the size is not known
    const std::string inch = "M48\nINCH\nT1C0.03\n%\nT1\nX1000Y1000\nX2000Y3000\nM30\n";
    const std::string bare = "%\nT06\nX1000Y1000\nX2000Y3000\nM30\n";
    for (const std::string& text : {inch, bare}) {
        const FileSummary s = summarize_drill(text);
        CHECK(s.format_unknown && !s.box.known && s.total == 2);
        CHECK(fit_on_table(s.box, 10, 10).kind == FitKind::Unknown);
        // each choice gives its own size: ten times apart for the two inch readings of the same digits
        const FileSummary mils = summarize_drill(text, "mils");
        CHECK(!mils.format_unknown && near_to(mils.box.width(), 25.4) && near_to(mils.box.depth(), 50.8));
        const FileSummary tz = summarize_drill(text, "inch-2.4-tz");
        CHECK(near_to(tz.box.width(), 2.54) && near_to(tz.box.depth(), 5.08));
        const FileSummary lz = summarize_drill(text, "inch-2.4-lz");
        CHECK(near_to(lz.box.width(), 254) && near_to(lz.box.depth(), 508));
        // a text that is no format is no choice
        CHECK(summarize_drill(text, "inch").format_unknown && summarize_drill(text, "inch-0.4-tz").format_unknown && summarize_drill(text, "inch-2.4-xx").format_unknown);
    }
    // a file with no header at all takes the metric choice too (the one that says INCH does not, see below)
    const FileSummary metric = summarize_drill(bare, "metric-3.3-tz");
    CHECK(!metric.format_unknown && near_to(metric.box.width(), 1) && near_to(metric.box.depth(), 2));
    // a diameter with no unit named is not known without a choice, nor with a choice that does not fit the file
    const std::string no_unit = "M48\nT1C0.8\n%\nT1\nX1000Y1000\n";
    CHECK(summarize_drill(no_unit).tools[0].diameter_mm == 0);
    CHECK(near_to(summarize_drill(no_unit, "metric-3.3-tz").tools[0].diameter_mm, 0.8));
    CHECK(near_to(summarize_drill(inch).tools[0].diameter_mm, 0.762));
    const FileSummary misfit = summarize_drill("M48\n;FILE_FORMAT=2:4\nT1C0.8\n%\nT1\nX1000Y1000\n", "mils");
    CHECK(misfit.format_unknown && misfit.tools[0].diameter_mm == 0);

    // what the file declares wins over the choice, and a choice that cannot be what it says leaves the size unknown
    const std::string declared = "M48\nMETRIC,TZ,000.000\nT1C0.8\n%\nT1\nX1000Y2000\nX3000Y5000\n";
    const FileSummary d = summarize_drill(declared, "inch-2.4-lz");
    CHECK(!d.format_unknown && near_to(d.box.width(), 2) && near_to(d.box.depth(), 3));
    const FileSummary lz = summarize_drill("M48\nINCH,LZ\n%\nT1\nX01Y01\nX02Y02\n", "inch-2.4-tz");  // the zeros of the header, the digits of the choice
    CHECK(!lz.format_unknown && near_to(lz.box.width(), 25.4) && near_to(lz.box.depth(), 25.4));
    CHECK(summarize_drill("M48\nMETRIC\n%\nT1\nX1000Y1000\n", "mils").format_unknown);
    CHECK(summarize_drill(inch, "metric-3.3-tz").format_unknown);
    // `;FILE_FORMAT` gives the digits (also written with a blank); a number that fills them needs nothing said of the zeros
    const FileSummary full = summarize_drill("M48\n; FILE_FORMAT=3:3\nMETRIC\n%\nT1\nX001000Y-002000\nX003000Y000000\n");
    CHECK(!full.format_unknown && near_to(full.box.width(), 2) && near_to(full.box.depth(), 2));
    CHECK(summarize_drill("M48\n;FILE_FORMAT=3:3\nMETRIC\n%\nT1\nX1000Y2000\n").format_unknown);
    // M71 and M72 name the unit; with the unit known, numbers with a point and zeros need no format
    CHECK(near_to(summarize_drill("M71\nT1\nX1.5Y0\nX4.0Y0\n").box.width(), 2.5));
    CHECK(near_to(summarize_drill("M72,TZ\n;FILE_FORMAT=2:4\nT1\nX10000Y0\nX20000Y0\n").box.width(), 25.4));
    CHECK(summarize_drill("M72,TZ\nT1\nX10000Y0\nX20000Y0\n").format_unknown);  // the unit and the zeros, but no digits
    CHECK(!summarize_drill("M48\nMETRIC\n%\nT1\nX0Y0\n").format_unknown);

    // the screen follows the setting: choosing the format reads the file again and keeps the tools switched off
    Workflow w;
    std::string why;
    const std::string two = "M48\nINCH\nT1C0.03\nT2C0.04\n%\nT1\nX1000Y1000\nT2\nX2000Y3000\nM30\n";
    CHECK(w.choose("board.NCD", two, why) && w.tool_switch().summary().format_unknown);
    CHECK(w.advice(TableSize{200, 200}).fit.kind == FitKind::Unknown);
    CHECK(w.toggle_tool(2));
    w.set_drill_format("mils");
    CHECK(!w.tool_switch().summary().format_unknown && w.tool_switch().is_off(2));
    CHECK(w.advice(TableSize{200, 200}).fit.kind == FitKind::Fits && near_to(w.advice(TableSize{200, 200}).board_w, 25.4));
    w.set_drill_format("");
    CHECK(w.tool_switch().summary().format_unknown && w.tool_switch().is_off(2));
    // a file chosen after the setting is read with it
    w.set_drill_format("inch-2.4-lz");
    CHECK(w.choose("other.NCD", two, why) && near_to(w.advice(TableSize{200, 200}).board_w, 254));
    // once the job is made it keeps the summary it was sent with
    CHECK(w.on_created(ok(201, "{\"id\":\"j1\"}"), why));
    w.set_drill_format("mils");
    CHECK(near_to(w.advice(TableSize{200, 200}).board_w, 254));
    CHECK(std::strlen(drill_size_unknown_note(Lang::En)) > 0 && std::string(drill_size_unknown_note(Lang::Es)) != drill_size_unknown_note(Lang::En));
    CHECK(std::string(drill_size_unknown_note(Lang::Zh)) != drill_size_unknown_note(Lang::En) && std::string(drill_size_unknown_note(Lang::Ja)) != drill_size_unknown_note(Lang::En));
}

static const char* kDrillOrder = "M48\nMETRIC\nT1C0.8\nT2C1.0\nT3C0.6\n%\nT3\nX1Y1\nX2Y2\nT1\nX3Y3\nX4Y4\nX5Y5\nT2\nX6Y6\nM30\n";

static void the_bar_of_the_job_and_the_model() {
    std::string why;
    // the order of use, not the number, gives the order of the bar
    FileSummary fs = summarize_drill(kDrillOrder);
    CHECK(fs.tools.size() == 3 && fs.uses == 3);
    ToolSwitch sw;
    sw.reset(fs);
    JobBar b = make_job_bar(sw, 0, 0, 0, 0);
    CHECK(b.known && b.tools.size() == 3 && b.tools[0].number == 3 && b.tools[1].number == 1 && b.tools[2].number == 2);
    CHECK(b.steps_total == 6 && b.steps_done == 0 && b.current == 0 && b.next == 1 && b.tools_done == 0 && b.seconds_left == -1);
    // 3 of 6 steps done: T3 (2 holes) is finished, T1 has 1 of 3
    b = make_job_bar(sw, 0, 3, 6, 60);
    CHECK(b.steps_done == 3 && b.tools_done == 1 && b.current == 1 && b.tools[1].done == 1 && b.tools[1].total == 3 && b.next == 2 && b.seconds_left == 30);
    // everything done: no tool at work, none next
    b = make_job_bar(sw, 0, 6, 6, 60);
    CHECK(b.tools_done == 3 && b.current == -1 && b.next == -1 && b.seconds_left == 0);
    // a tool that is switched off is not in the bar; the steps are shared out over the others
    CHECK(sw.toggle(1));
    b = make_job_bar(sw, 0, 1, 3, 0);
    CHECK(b.tools.size() == 2 && b.steps_total == 3 && b.steps_done == 1 && b.current == 0 && b.tools[0].done == 1 && b.tools[0].total == 2);
    CHECK(sw.toggle(1));
    // a job that goes on after a stop leaves out the steps already done, in the order of the work (T3 and the first hole of T1)
    b = make_job_bar(sw, 3, 0, 3, 0);
    CHECK(b.tools.size() == 2 && b.tools[0].number == 1 && b.tools[0].total == 2 && b.tools[1].number == 2 && b.steps_total == 3);
    // the server counts its steps in another way (more or fewer than the file's): the share is scaled, never over the end
    b = make_job_bar(sw, 0, 5, 10, 0);
    CHECK(b.steps_done == 3 && b.tools_done == 1);
    b = make_job_bar(sw, 0, 50, 10, 0);
    CHECK(b.steps_done == 6);
    // a file with no steps, and every tool off, give no bar
    CHECK(!make_job_bar(ToolSwitch{}, 0, 0, 0, 0).known);

    // routing: the pens in the order they are first used
    FileSummary rs = summarize_route("IN;SP2;PU0,0;PD400,0;PD400,400;SP1;PU0,0;PD800,0;");
    ToolSwitch rw;
    rw.reset(rs);
    JobBar rb = make_job_bar(rw, 0, 0, 0, 0);
    CHECK(rb.known && rb.tools.size() == 2 && rb.tools[0].number == 2 && rb.tools[1].number == 1);

    // the clock
    CHECK(clock_text(0) == "0:00" && clock_text(75) == "1:15" && clock_text(3600) == "1:00:00" && clock_text(3725) == "1:02:05" && clock_text(-5) == "0:00");

    // the model: a changer by the word ATC, the manual change and an unknown model are not
    CHECK(changes_tools_itself("ccd-atc") && changes_tools_itself("CCD/2 ATC") && changes_tools_itself("xl_atc_2"));
    CHECK(!changes_tools_itself("ccd-mtc") && !changes_tools_itself("") && !changes_tools_itself("catch") && !changes_tools_itself("atcx"));
    CHECK(model_label("ccd-mtc") == "CCD MTC" && model_label("ccd_atc") == "CCD ATC");

    // the fleet carries the model, the tool a pause waits for, the steps and the estimate
    Workflow w;
    CHECK(w.model().empty());
    const char* fleet = "{\"machines\":[{\"id\":\"m1\",\"name\":\"Bungard\",\"model\":\"ccd-atc\",\"state\":\"waiting\","
                        "\"job\":{\"id\":\"j1\",\"name\":\"board\",\"kind\":\"drill\",\"percent\":50,\"holes_done\":3,\"holes_total\":6,\"estimate_s\":120.4,"
                        "\"pause\":{\"kind\":\"tool_change\",\"tool\":2}}}]}";
    FleetView f;
    CHECK(parse_fleet(fleet, f) && f.machines.size() == 1);
    const MachineRow& m = f.machines[0];
    CHECK(m.model == "ccd-atc" && m.pause_tool == 2 && m.steps_done == 3 && m.steps_total == 6 && m.estimate_s > 120 && m.estimate_s < 121);
    // a G-code job counts lines
    CHECK(parse_fleet("{\"machines\":[{\"id\":\"g\",\"job\":{\"id\":\"x\",\"kind\":\"gcode\",\"items_done\":4,\"items_total\":9}}]}", f) && f.machines[0].steps_done == 4 && f.machines[0].steps_total == 9);

    // the workflow follows the model even with no job, and the bar of a running job moves with the fleet
    w.on_fleet(f, "g");
    CHECK(w.model().empty());
    CHECK(parse_fleet(fleet, f));
    w.on_fleet(f, "m1");
    CHECK(w.model() == "ccd-atc" && w.bar().known == false);
    CHECK(w.choose("board.NCD", kDrillOrder, why) && w.on_created(Response{201, "{\"id\":\"j1\",\"view\":{\"estimate_s\":90.0}}"}, why) && w.on_started(Response{200, "{}"}, why));
    CHECK(w.bar().known && w.bar().steps_done == 0);
    w.on_fleet(f, "m1");
    JobBar jb = w.bar();
    CHECK(w.stage() == Stage::Waiting && w.tool_wait() && w.pause_tool() == 2 && jb.steps_done == 3 && jb.tools_done == 1 && jb.seconds_left == 60);  // the estimate of the fleet wins
    // the lines of the page: the model with the changer, the tool to put in, what to do by hand, the tool at work, the next one, the tools finished and the time left
    const std::string en = hud_text(jb, Lang::En, w.model(), false, w.tool_wait(), w.pause_tool());
    CHECK(en.find("CCD ATC  |  Changes the tools by itself") == 0);
    CHECK(en.find("Put in the tool 2") != std::string::npos && en.find("change the tool by hand") != std::string::npos);
    CHECK(en.find("Tool 1 0.80 mm   1/3 holes") != std::string::npos || en.find("Tool 1  0.80 mm   1/3 holes") != std::string::npos);
    CHECK(en.find("Next: Tool 2  1.00 mm") != std::string::npos && en.find("Tools 1/3   Time left 1:00") != std::string::npos);
    // a machine with the manual change says no such thing; with no file there is only the model
    const std::string mtc = hud_text(jb, Lang::En, "ccd-mtc", false, true, 0);
    CHECK(mtc.find("CCD MTC") == 0 && mtc.find("by itself") == std::string::npos && mtc.find("by hand") == std::string::npos && mtc.find("Put in the tool\n") != std::string::npos);
    CHECK(hud_text(JobBar{}, Lang::Es, "ccd-atc", false, false, 0) == "CCD ATC  |  Cambia las herramientas sola");
    CHECK(hud_text(JobBar{}, Lang::En, "", false, false, 0).empty());
    CHECK(hud_text(jb, Lang::De, "ccd-mtc", true, false, 0).find("Fräsungen") != std::string::npos);

    // the work in hand is locked while the machine runs it: another file is refused and the job is still followed
    CHECK(!w.choose("other.NCD", kDrillOrder, why) && why == reasons::kJobRunning && w.job_id() == "j1" && w.stage() == Stage::Waiting);
    // after it ended the file can be changed again
    w.on_fleet(fleet_of("", "idle", 0, ""), "m1");
    CHECK(w.on_report(Response{200, "{\"state\":\"done\"}"}) && w.choose("other.NCD", kDrillOrder, why) && w.stage() == Stage::FileChosen);
    // a job that is only ready can still be replaced
    CHECK(w.on_created(Response{201, "{\"id\":\"j2\"}"}, why) && w.choose("third.NCD", kDrillOrder, why));
}

static void the_plan_the_server_made() {
    std::string why;
    const char* made = "{\"id\":\"j1\",\"view\":{\"estimate_s\":185.6,\"items\":40,\"dry_run\":{\"within_course\":false,\"seconds\":185.0},"
                       "\"warnings\":[{\"code\":\"tiny\",\"values\":[1,2]},{\"code\":\"far\",\"values\":[900]},{\"code\":\"scale\",\"values\":[2,2]},"
                       "{\"code\":\"too_big\",\"values\":[400,300,200,100]},{\"code\":\"out_of_course\",\"axis\":\"X\",\"values\":[3.5]},{\"code\":\"something_new\"}]}}";
    PlanView p = parse_plan_view(made);
    CHECK(p.known && p.items == 40 && p.estimate_s > 185 && p.estimate_s < 186 && p.course_known && !p.within_course && p.warnings.size() == 6);
    const std::string en = plan_text(p, Lang::En);
    CHECK(en.find("Estimated time 3:06") == 0);
    CHECK(en.find("! The work is tiny") != std::string::npos && en.find("! The work is far from the corner") != std::string::npos && en.find("! The scale is not 1") != std::string::npos);
    CHECK(en.find("! The board does not fit the table") != std::string::npos && en.find("! The plan goes past the course of an axis (X)") != std::string::npos);
    CHECK(en.find("something_new") == std::string::npos);
    // a plan that leaves the course with no warning of its own is still told, once
    PlanView q = parse_plan_view("{\"view\":{\"estimate_s\":10,\"dry_run\":{\"within_course\":false}}}");
    const std::string t = plan_text(q, Lang::En);
    CHECK(t.find("The plan goes past the course of an axis") != std::string::npos && t.find("(") == std::string::npos);
    // a clean plan is only the time; an answer with no view says nothing
    CHECK(plan_text(parse_plan_view("{\"view\":{\"estimate_s\":65,\"dry_run\":{\"within_course\":true},\"warnings\":[]}}"), Lang::En) == "Estimated time 1:05");
    CHECK(!parse_plan_view("{\"id\":\"x\"}").known && plan_text(parse_plan_view("{\"id\":\"x\"}"), Lang::En).empty() && plan_text(parse_plan_view("not json"), Lang::En).empty());
    CHECK(plan_text(p, Lang::Ja).find("推定時間") == 0 && plan_text(p, Lang::Pt).find("Tempo estimado") == 0);

    // the workflow keeps the plan of the job it made and forgets it with the file
    Workflow w;
    CHECK(w.choose("board.NCD", "M48\nT1C0.8\n%\nT1\nX1Y1\nM30\n", why) && !w.advice(TableSize{}).plan.known);
    CHECK(w.on_created(Response{201, made}, why) && w.advice(TableSize{}).plan.known && w.advice(TableSize{}).plan.warnings.size() == 6);
    CHECK(w.choose("next.NCD", "M48\nT1C0.8\n%\nT1\nX1Y1\nM30\n", why) && !w.advice(TableSize{}).plan.known);
}

// a number of the server that no integer can hold is brought into range before the conversion, never converted as it is
static void numbers_of_the_server_out_of_range() {
    FleetView f;
    CHECK(parse_fleet("{\"time_s\":1e99,\"machines\":[{\"id\":\"m1\",\"ready\":-1e99,\"job\":{\"id\":\"j1\",\"percent\":1e99,\"holes_done\":1e999,\"holes_total\":\"x\",\"tool_slot\":-1e999}}]}", f));
    CHECK(f.machines.size() == 1 && f.machines[0].percent == 100 && f.machines[0].tool_slot == 0);
    CHECK(f.machines[0].ready == -1000000000 && f.machines[0].steps_done == 1000000000 && f.machines[0].steps_total == 1000000000);
    CHECK(f.server_time_s == 2000000000);
    Json j;
    CHECK(parse_json("{\"a\":5,\"b\":1e99,\"c\":-1e99,\"d\":\"7\",\"e\":2.9}", j));
    CHECK(j.int_in("a", 0, 10) == 5 && j.int_in("b", 0, 10) == 10 && j.int_in("c", 0, 10) == 0);
    CHECK(j.int_in("d", 0, 10, 3) == 3 && j.int_in("missing", 0, 10, 4) == 4 && j.int_in("e", 0, 10) == 2);
}

int main() {
    a_stop_says_what_became_of_it();
    the_job_of_a_plugin_machine_is_not_forgotten();
    numbers_of_the_server_out_of_range();
    orientation_rules();
    sd_files();
    server_client();
    the_flow_of_a_job();
    a_job_is_followed_again_after_a_reset();
    tools_of_a_file_and_the_spindle();
    a_stopped_job_goes_on_and_two_programs_follow_each_other();
    a_stopped_job_goes_on_through_the_server();
    a_job_is_held_and_a_stop_reaches_the_job_of_the_machine();
    a_gcode_program_is_a_job_of_its_own();
    the_box_of_a_file_and_the_table();
    a_stopped_or_failed_job_is_not_a_finished_one();
    the_notes_of_the_server_about_a_job();
    the_bar_of_the_job_and_the_model();
    the_plan_the_server_made();
    a_drilling_file_that_does_not_say_its_numbers();
    std::printf("%d checks, %d failed\n", g_checks, g_failed);
    return g_failed == 0 ? 0 : 1;
}
