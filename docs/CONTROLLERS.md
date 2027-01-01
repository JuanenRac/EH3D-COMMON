# The machine controllers

`eh3d-controller` is the one place where the suite speaks to a machine controller. A program (the CNC, the laser, the printer and the pick and place programs, the Bungard programs) asks the same questions and gives the same orders through the `Controller` trait whatever is behind it, and it never carries a copy of a controller or of a simulated machine of its own.

Nothing in this crate has run on a real machine. Every controller below was tried against a simulated device; the evidence is `simulator`, and the test on a real board or a real controller is still to be done.

## What is driven

| Family | Controller | Link | `Family::is_driven()` |
|---|---|---|---|
| GRBL, grblHAL, FluidNC | `grbl::GrblController` | lines over a `LineTransport` (the serial port with the feature `serial`, a socket in the program) | yes |
| Marlin 2 | `marlin::MarlinController` | the same `LineTransport` | yes |
| Klipper (through Moonraker) | `klipper::KlipperController` | `JsonRpcTransport`: one JSON-RPC text out, texts in; `httprpc::HttpJsonRpc` carries it over plain HTTP (see [the decision](adr/0001-klipper-transport.md)) | yes, over HTTP; a WebSocket with the notifications Moonraker pushes is not written |
| The other families of `Family` | none yet | | no |

## What is there to try them with nothing connected

| Module | What it is |
|---|---|
| `sim` | a machine in memory that takes the orders and the basic G-code, with travel limits |
| `grblsim` | a GRBL 1.1 or grblHAL answering the way the firmware does (`GrblDevice`) |
| `marlin` | `MarlinDevice`, a Marlin 2 with its greeting, `M114`, `M211`, line numbers and checksums, and errors in words |
| `klippersim` | `KlipperDevice`, the JSON-RPC of Moonraker answered the way Klipper does, and `RpcLink`, its cable |
| `httprpc` | the real transport of Klipper; its tests run it against a fake Moonraker in the test itself, on `127.0.0.1` |
| `wire` | `WireLink`: a cable of bytes that cuts the answers in pieces, puts noise between the lines, flips a bit of what the program sends and falls silent for a while, all by a schedule that a fixed seed (`Impair::seed`) makes the same on every computer |
| `faulty` | `FaultyController`: wraps any controller and, by a schedule, makes it silent, busy, refuse a line or lie about the position |
| `mock` | a scripted transport for unit tests |

A cable with `Impair::clean()` is a good cable; a test names the seed and the faults it wants and gets the same run everywhere.

## The numbers of the errors

GRBL gives numbers (`error:20`, `ALARM:3`) and `Error::code()` reads them; so does a failure of the HTTP link of Klipper (`Error::Link("error 218: ...")`). Marlin and Klipper say their errors in words, so the controllers of this crate give each kind a number of its own, in a range that cannot be mistaken for another family:

| Range | Family | Kinds |
|---|---|---|
| 1 to 53 | GRBL and grblHAL | the numbers of the firmware |
| 101 to 109 | Marlin | unknown command, line number, checksum, homing, probe, halted, thermal, other, a jog that would leave the travel (refused by the controller before anything is sent) |
| 201 to 208 | Klipper | unknown command, home first, out of range, shutdown, thermal, not ready, malformed, other |
| 209 to 219 | Klipper over HTTP | an HTTP error status, the credential refused, a redirection, an answer over the limit, an answer that is not JSON, HTTP that is not well formed, an address refused, too many requests waiting, nothing listening, the connection closed before the answer was complete, a time that ran out |

`dialtext::explain(family, kind, code, given, lang)` gives the text of any of them in the eight languages of the suite (English, Spanish, German, French, Italian, Japanese, Chinese and Portuguese of Portugal) and the text the controller gave when the number is in no table.

## Klipper over HTTP

`httprpc::HttpJsonRpc` is the transport that opens a socket: plain HTTP/1.1 on `std::net::TcpStream`, no crate beyond `serde_json` and no TLS. Every message the controller sends is one `POST /server/jsonrpc` (the JSON-RPC route of Moonraker; the body is the JSON-RPC request and the answer is the JSON-RPC response) on a connection of its own with `Connection: close`, made by a short-lived thread. That gives the controller what it needs: the liveness probe goes out on a second connection while the line that moves still waits on the first, and `printer.emergency_stop` goes out on a third one without waiting for anything (it also has two places more than the others and it abandons the requests that were waiting). Reconnecting after `printer.firmware_restart` costs nothing, because there is no connection to keep.

```text
let cfg = HttpConfig::from_cfg(&std::fs::read_to_string("machine.cfg")?)?;   // or HttpConfig::new("192.168.0.50", 7125)
let mut klipper = httprpc::klipper_controller(cfg)?;
klipper.command(Command::Home(vec![]))?;
```

What it checks, because the other end is a machine on a network: the address (loopback and the local network only, unless `klipper.allow_non_local` is on; an unspecified, multicast or broadcast address never; a name only with the switch on; no port in the host, no user, no path), the size of the head and of the body, the framing (`Content-Length` or a chunked body, never both, never repeated, every line ending in CRLF, no folded header), the status (a redirection is refused and never followed; 401 and 403 are the credential; any other 4xx or 5xx is an error), that the body is a JSON object, and the time of each phase. The credential, when there is one, goes only in the `X-Api-Key` header; it is never shown by `Debug`, by an error text or by an error of the configuration file. An answer cut off in the middle, a connection that closes at once and a server that is not there are `Error::Link` with their number from 209 to 219 (`Error::code()`), and a move whose link broke is stopped.

The settings are keys of a configuration file (`key = value`, `#` comments), each number with its range; a key outside its range, an unknown key, a key written twice or a value that is not a number is refused with its line, and the value of a text key is never repeated. `HttpConfig::check()` also refuses a file whose `klipper.response_wait_ms` is shorter than `klipper.busy_limit_s`, which would cut off a move the controller is still willing to wait for.

| Key | Range | Default | What it is |
|---|---|---|---|
| `klipper.host` | an IP address or `localhost` | `127.0.0.1` | where Moonraker is |
| `klipper.port` | 1 to 65535 | 7125 | its port |
| `klipper.allow_non_local` | `true` or `false` | `false` | accepts an address outside the local network (and a name) |
| `klipper.api_key` | 1 to 256 printable characters | none | the credential for the `X-Api-Key` header |
| `klipper.connect_timeout_ms` | 100 to 60000 | 3000 | the time to connect |
| `klipper.read_timeout_ms` | 100 to 120000 | 5000 | the longest gap between two bytes of an answer that has begun |
| `klipper.answer_timeout_ms` | 100 to 600000 | 30000 | the longest an answer may take to arrive entire once it has begun |
| `klipper.response_wait_ms` | 1000 to 86400000 | 14460000 | the longest a script of G-code waits for the first byte (a move answers when it ends) |
| `klipper.max_response_bytes` | 1024 to 16777216 | 1048576 | the limit of the body |
| `klipper.max_header_bytes` | 512 to 65536 | 16384 | the limit of the head (status line, headers, trailers) |
| `klipper.max_in_flight` | 1 to 16 | 4 | the requests that may wait at once |
| `klipper.line_timeout_ms` | 100 to 600000 | 5000 | the time the controller waits for an ordinary line |
| `klipper.homing_timeout_ms` | 1000 to 3600000 | 120000 | the homing (and the longest wait of any order that is not a script) |
| `klipper.jog_timeout_ms` | 1000 to 3600000 | 60000 | a jog |
| `klipper.busy_limit_s` | 0 to 14400 | 14400 | the most a line that moves waits while the machine answers the probes |

What it does not have: TLS (Moonraker listens on plain HTTP on a trusted network), the notifications that Moonraker pushes over a WebSocket (a shutdown is noticed from the state in the status, which the controller reads). Those need the WebSocket option of [the decision](adr/0001-klipper-transport.md). The evidence is `simulator`: a fake Moonraker on `127.0.0.1` in `tests/httprpc_link.rs`; a real Klipper has not answered it yet.

## Zero, pause and units

* **Zero:** `Command::ZeroWork` writes the work system in use (`G10 L20 P0`), whichever of `G54` to `G59` the program or the operator chose.
* **Pause with GRBL:** a pause is the feed hold, which leaves the spindle turning. `GrblController::with_spindle_stop_on_pause(true)` (off by default) follows it with the safety door byte (`0x84`): the firmware turns the spindle and the coolant off, and on a resume (`~`, the same as always) turns them on again and waits its own delay before it moves; a firmware built to park does so. `Command::Pause` then asks for the state and is an error when the door state is not confirmed, with the feed held. A pause sent through the `UrgentChannel` cannot wait for that answer, so the program looks at the status (`State::Door`). During a homing the door byte ends the homing with an alarm; during a jog it cancels the jog.
* **Pause with Marlin and Klipper:** neither can hold the move in progress. `Capabilities::pause_between_lines` is `true` for them: a pause is the program sending no more lines, and what is sent out of turn to hold them stops the job instead.
* **The simulated GRBL and the pauses:** `M0` keeps its `ok` until the resume, and a move sent while the feed is held or the door is open is made at the resume.
* **Units of a GRBL jog and report:** a jog says `G21` itself. A controller set to report in inches (`$13=1`) is read in mm once that setting has been seen: in `max_travel`, in the answer to `$$` or in a line the program sends.
* **Units of a Marlin jog:** Marlin has no jog of its own, so after a `G20` sent through the controller the jog is made between `G21` and `G20`.
* **The travel of a Marlin jog:** once `MarlinController` knows the travel (`with_travel`, or `Controller::max_travel()` that reads `M211`, both ends of each axis) a jog that would leave it is refused whole with the error 109, before anything is sent, from the machine position it follows (the offset of `G92` included). From outside the travel a step towards the inside is allowed. Where the position of the axis is not believed the controller does not judge (the board still clamps), and `with_jog_limits(false)` turns the check off. Tried on the simulator only.
* **The Z probe on Marlin:** `G38.2` goes through `send_line` like any line and a failed probing is the error 105; the zero of the work after a touch is `G92`, which the controller follows, and not `G10 L20`. `MarlinDevice::surface_z` is the surface the simulated probe touches.

## When the machine position can be believed

`Controller::machine_trusted()` answers, for each axis, whether `Status::machine_mm` can be believed. The default is `true` for a controller whose machine reports its own position and nothing is worked out (the answer says nothing about a homing); Marlin and Klipper answer `false` for an axis until it was homed through the controller. A program that protects something by the machine position (jog limits, a tool sensor, a fixed place of the table) asks first, and a wrapper around a controller passes the method on.

Marlin reports the position only in the coordinates in force (`M114`), so `MarlinController` follows the offset. An axis is trusted once it was homed through the controller and everything since could be followed.

| What happens | What the controller does |
|---|---|
| `G92`, `G92.1`, `G53` to `G59.3` on a line of their own, `G10 L`, `M206`, `M428`, `M501`, `M502` | asks for the position before and after; stays trusted. The line is not sent when the first question is not answered |
| `G92` with `E` only | nothing: no axis of the machine |
| `G28` | the home is a fixed place, so the position after it gives the offset, whether the board kept it or not (the place of the home is learned at the first homing with no offset) |
| `G92` before the first homing, then `G28` | that axis stays untrusted until the board restarts |
| `G28 O` | proves nothing; with an offset in force the axis is no longer trusted |
| `M410` (also `Stop`, `JogStop` and a move that got no answer), `M112`, a halt, `M18`, `M84`, `M92` | the place is lost: home again |
| `M24`, `M32`, `M810` to `M819`, a lost answer to a change of the offset | the offset is not known: home again |
| a broken link | both: home again |
| the greeting of a restart | offsets zero, nothing trusted: home again |

A new controller (so also a new connection) trusts nothing until the homing. It cannot see an offset that an earlier session left in a board that did not restart, if the homing of that board keeps it: restart the board when in doubt. Not followed: the offsets of the hotends of a tool change, the bed levelling, and orders that reach the board by another way. All of this was tried against `MarlinDevice` only.

### Klipper

Klipper reports the position of the toolhead in machine coordinates (`G92` moves the coordinates of the work and not the toolhead), so there is no offset to follow, but before a homing that position is a `0, 0, 0` that is not real. `KlipperController` has the same states as the Marlin one for the place: nothing is trusted until the homing, and an axis is trusted only after a homing of it that was taken through the controller (`Command::Home`, or `G28` in a line sent with `send_line`).

| What happens | What the controller does |
|---|---|
| a new controller, also on a machine that was homed before | trusts nothing until it homes the axis itself |
| `G92`, `ZeroWork`, a jog | nothing: a `G92` before the first homing earns no trust and one after it takes none away |
| `G28` (all axes, or the ones named) | those axes are trusted when Klipper takes the line; they are lost while it goes and stay lost if it is refused |
| the emergency stop (also a hold, a stop of the job or a reset that went out of turn, a move that got no answer, a shutdown Klipper announced), `M112` | nothing is trusted, and the unlock (`firmware_restart`) does not give it back: home again |
| `M18`, `M84`, `FIRMWARE_RESTART`, `RESTART`, `SET_KINEMATIC_POSITION`, `FORCE_MOVE`, `STEPPER_BUZZ`, `SET_STEPPER_ENABLE` | the place is lost: home again |
| the status says Klipper no longer holds an axis as homed (its idle timeout turns the motors off) | that axis is lost for good until the controller homes it again |

The `homed_axes` of Klipper can only take trust away, never give it: an axis that someone else homed is not trusted. A program that protects something by the machine position (the soft limits of a jog, `G53`) therefore does not rely on the `0, 0, 0` of a machine that was not homed. The simulated Klipper turns its homing off with `M18` and `M84` and has `forget_homing()` for the idle timeout; none of this has run on a real Klipper.

## Safe when a controller goes silent

On Klipper an emergency stop (also the one behind `Stop`, `JogStop`, a hold or a stop asked through the `UrgentChannel`, and a move that got no answer) is reported as done only when Klipper confirms it: by its answer or by the notice that it shut down. Each try waits up to 2 seconds (less if `klipper.line_timeout_ms` is shorter), there are up to three tries (`klipper::STOP_TRIES`) and the failure of the last one is returned, so the call can block for about 6 seconds when Moonraker cannot be reached (about 8 for `Stop` and `JogStop`, which ask for the print first). An error means that the machine may still be moving: use its own stop.

The controllers of this crate stop what moves when the answers stop coming, and they do not send a line again.

* GRBL holds the machine by the kind of line and turns the tool off: a homing is reset; a jog is cancelled, anything else held, and the safety door byte (`0x84`) follows, with which the firmware turns the spindle and the coolant off. The machine stays in the door state until a resume (`~`), which turns them on again before it moves, or a stop. This does not depend on `with_spindle_stop_on_pause`, which is about a pause that was asked for. What arrives late is read off before the next line, so that an old `ok` is not taken for its answer.
* Marlin sends the quick stop `M410` after a move that got no answer, and `M5` and `M9` behind it, without waiting for their answers.
* With numbered lines on Marlin (`with_numbering`), a numbered line that failed (no answer, a refusal, a broken link) is followed by `M110 N0` before the next one, so that the program and the board count from the same place. A board that asks for another line than the one just sent has restarted or has been given lines by someone else: that line is refused with the error 102 and not sent again, and nothing is trusted until a homing. The stop orders (`M410`, `M5` and `M9` of a stop, `M999`, `M112`) go without a number and are taken whatever line the board waits for; so they have no checksum either. Tried on `MarlinDevice` only.
* On GRBL and Marlin, a stop or a reset asked through the `UrgentChannel` that is still waiting when the next line or order starts goes out first, and that line or order is not written: it returns `interrupted by an urgent stop`. A stop given as a `Command` and the status are still carried out.
* `M410` only stops the motors, so on Marlin `Command::Stop`, a hold and a stop of the job asked through the `UrgentChannel` send `M5` and `M9` behind it (a board that does not know one of the two is not an error). `JogStop` leaves the spindle and the coolant as they are; the quick stop after a move that got no answer turns them off.
* Klipper has no quick stop that keeps the machine ready: the only order that goes ahead of its queue is `printer.emergency_stop`. A line of G-code that gets no answer in time (a move, but also a dwell, a wait for a temperature or a macro) asks the machine whether it is alive (`printer.info`, answered out of the queue of G-code): while the probes are answered the machine is busy and the wait goes on up to the busy limit; a probe that is not answered is silence and, when the line moves, the emergency stop is given, the controller is `halted()` and refuses everything that is not a stop, an unlock or a question until `Command::Unlock` restarts the firmware and Klipper says it is ready again. A hold and a stop of the job asked from another thread through the `UrgentChannel` are that same stop. `Command::Stop` and `JogStop` ask `print_stats` first and send `printer.print.cancel` only for a print of Klipper's own that is running (`Stop` also for a paused one); everything else, and a question or a cancel that fails, is the emergency stop, because a Klipper may answer a cancel well with no print and leave what is queued moving. Lines are read as Klipper reads them, with or without spaces and line numbers (`G1X10Y5`, `N10 G1 X5`). On a `halted()` controller `Command::Stop` and `JogStop` send it again and return what the sending gave, because `halted()` says that a stop was asked for and not that it arrived. A temperature alarm is taken only from the texts Klipper shuts down with; a refusal of one line that names a heater is not one. A move whose link broke (the connection closed, nothing listening any more) gets the same emergency stop: nobody knows whether the machine still moves.

A program that wants more (a guard that trips on an implausible position, on two orders that move at once, on a jog that was not renewed) wraps the controller in its own guard; that guard is not in this crate because its settings belong to the program.

## Using a controller

```text
let link = RpcLink::new(KlipperDevice::new(), Impair { seed: 7, noise_per_mille: 300, ..Impair::clean() });
let mut klipper = KlipperController::new(link);
klipper.command(Command::Home(vec![]))?;
klipper.send_line("G1 X20 F600")?;
let status = klipper.status()?;
```

`Controller::max_travel()` reads the longest travel the controller keeps in its own settings (`$130` to `$132` for GRBL, `M211` for Marlin, `position_max` of the steppers for Klipper).

## What a program that had its own copy changes

A program that carried its own Marlin controller, simulated devices, cable or error texts depends on `eh3d-controller` for all of them and deletes its copy: `eh3d_controller::marlin`, `wire`, `grblsim`, `faulty` and `dialtext` have the same names and the same behaviour. What stays in the program is what belongs to the program: its dialect detection, its guard and its settings.
