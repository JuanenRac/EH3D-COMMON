// =============================================================================
// EH3D-COMMON - crates/serverclient/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The client every EH3D program uses to talk to EH3D-SERVER.
//!
//! One crate, no window (its one dependency is the TLS of the feature `tls`): the studio, the machine programs (PHOENIX-CNC, DRILLPRO, ROUTEPRO...) and the screens of the nodes share it, so a
//! login, a renewal, a refusal or a lost connection means the same everywhere.
//!
//! * [`Settings`]: the keys `server_address`, `server_token`, `server_machine`, `server_timeout_s`, `server_retries`, `server_mdns`,
//!   `server_max_answer_mib`, `server_token_fixed` and `server_error_body_bytes`, with their ranges and conservative defaults.
//! * [`Client`]: `login` (`POST /auth/login` with the application), `refresh`, `logout`, `sessions`, `health` and the generic `request`, with retries
//!   (growing pauses, a `POST` is never sent twice), time limits and the [`Link`] state (connected, disconnected, logged out).
//! * [`Refusal`] and `Client::last_refusal`: the `why` of a refusal and, if asked for, a masked piece of the body; `Client::with_fixed_token`: a token
//!   written in the settings is not forgotten after a `401`.
//! * [`Secret`] and [`TokenStore`]: the token cannot be printed by mistake and is kept only where the program says; [`keychain`] keeps the token of a
//!   program in the keychain of the system (Windows Credential Manager, macOS keychain, Secret Service) and moves one found in the settings file there.
//! * [`ClientError`]: the refusal of the server by its code, with the text in eight languages ([`Lang`]) taken from a table generated from the error
//!   catalog of the server (`tools/gen_server_errors.py`).
//! * [`Transport`]: how a request travels; [`TcpTransport`] is plain HTTP/1.1, `TlsTransport` (feature `tls`, on by default) is HTTPS with the
//!   certificate of the server pinned by its fingerprint (`server_tls_pin`, `server_tls_pinning`), [`sim::SimServer`] is a server in memory for tests.
//! * Discovery by mDNS is optional and OFF (`server_mdns = off`); a server that announces `scheme=https` is found as an `https://` address. A program
//!   gives a resolver through [`Discover`], and the feature `mdns` brings one of
//!   this crate's own (`mdns::MdnsResolver`, UDP only, with fixed limits).
//! * [`LinkMetrics`]: requests, tries, retries, latencies (median and tail) and losses of the link.
//! * [`OfflineQueue`]: the `PUT` and `DELETE` requests that could not be sent wait (bounded) and go out in order when the server is back.
//! * [`ContractCache`]: the OpenAPI contract of the server, to notice a route that was withdrawn.
//! * [`RequestParts`], [`FullReply`] and the [`store`] helpers: header lines (`If-Match`, `ETag`) and bodies of bytes, `Client::get_with_etag` and
//!   `Client::put_if_match` for the project store of the server, and the `428` / `412` refusals as [`StoreError`] with their text in eight languages.

pub mod client;
pub mod contract;
pub mod errors;
mod errors_table;
pub mod json;
pub mod keychain;
#[cfg(feature = "mdns")]
pub mod mdns;
pub mod metrics;
pub mod queue;
pub mod secret;
pub mod settings;
pub mod sim;
pub mod store;
#[cfg(feature = "tls")]
pub mod tls;
pub mod transport;

pub use client::{
    backoff, transport_for, Client, Clock, Discover, FlushReport, Health, Link, Outcome, Session,
    SessionInfo, Sleeper, SystemClock, ThreadSleeper,
};
pub use contract::{Contract, ContractCache, ContractDiff, RouteStatus};
pub use errors::{
    all_codes, body_excerpt, lookup, text_for, ClientError, ErrorEntry, Lang, Refusal,
    TransportError, MAX_WHY_CHARS,
};
pub use json::Json;
pub use keychain::{
    account_of, blank_token_line, enable_system_keychain, keychain_env_off, load_token,
    program_vault, resolve_file_token, resolve_settings, restrict_file, store_token, system_vault,
    write_private, Loaded, MemoryVault, Place, Vault, KEYCHAIN_ENV, KEYCHAIN_KEY,
};
pub use metrics::LinkMetrics;
pub use queue::{OfflineQueue, QueueLimits, Queued, Rejected};
pub use secret::{FileStore, MemoryStore, Secret, TokenStore};
pub use settings::{KeySpec, SettingError, Settings, KEYS};
pub use store::{
    etag_header, parse_etag, project_file_path, StoreError, Versioned, Written, MAX_TAG_LEN,
};
#[cfg(feature = "tls")]
pub use tls::TlsTransport;
pub use transport::{
    check_headers, path_segment, plain_token_warning, server_origin, FullReply, Reply, Request,
    RequestParts, TcpTransport, Transport, ALLOWED_HEADERS,
};
