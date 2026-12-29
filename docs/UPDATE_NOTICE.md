# The notice of a new version (`eh3d-update-notice`)

A program of the suite can tell the person that a later version of it is published. The crate is the one place that does the asking, so every program behaves the same.

## Off as it comes

Nothing is asked of any server until the person turns the notice on. With it off no connection is opened, nothing is written and no earlier answer is shown.

## What it does when it is on

1. At most once in `interval_hours` (24), when the window starts or the switch is turned on, it asks `api.github.com` for the latest release of the repository of the program.
2. It reads the record of that release, `eh3d-release.json`, and its signature `eh3d-release.json.sig`.
3. It tells the version only when the signature of the release key built into the program verifies, the record names this repository and the version of the tag, and that version is later than the one running. A draft, a pre-release or a release without its signed record is never told.
4. The notice gives the address of the releases page, built by the program from the name of its repository, not taken from the answer.

It downloads no package and installs nothing.

## What is sent

Three `GET` requests with the name and the version of the program in the `User-Agent`. No identifier of the person or of the computer, no file name and nothing about the work. As with any request, the server sees the network address it comes from.

## Limits

The answer about the release may weigh 1 MiB, the record 256 KiB, the signature 4 KiB and the settings file 4 KiB; each request may take `timeout_seconds` in all (15) and follows at most five redirections, never from HTTPS to plain HTTP.

## The settings file

`update-notice.cfg`, in `%APPDATA%\EH3D\<program>` on Windows, `~/Library/Application Support/EH3D/<program>` on macOS and `~/.config/eh3d/<program>` (or `$XDG_CONFIG_HOME/eh3d/<program>`) elsewhere:

```
check_updates = off
interval_hours = 24
timeout_seconds = 15
last_check = 0
latest =
```

Only the value `on` turns the notice on: a damaged file never does.

## In a program

```rust
use eh3d_update_notice::{App, Notifier};

let mut notice = Notifier::new(App {
    repository: "EH3D-ISOCAM",
    program: "eh3d-isocam",
    version: env!("CARGO_PKG_VERSION"),
});
notice.start(); // does nothing while the notice is off
// every frame:
let waiting = notice.poll();
let line = notice.message(eh3d_i18n::Lang::from_env());
```

The window shows a switch with `words::switch`, its explanation with `words::explain`, and calls `set_enabled` with the new value.

The tests use a server of the same computer and a key of their own; they never touch the network. The notice has not been tried against a real release from a program.
