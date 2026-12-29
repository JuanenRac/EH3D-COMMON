// EH3D node - a firmware update sent by EH3D-SERVER (protocol eh3d-node-update/1, docs/NODE_UPDATE.md of EH3D-SERVER). The server holds one key per node; the node holds the same
// key and its setting, off from the factory. The node hands out single-use nonces, checks the proof of a request before one byte of flash is touched, and installs the image only with the
// same checks as an upload from the panel (never the bench setting). Pure: the hardware is a class the caller gives, so the whole exchange is tested on a computer.
// The same file in every node of the author that takes an update from the server.
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
#pragma once
#include <array>
#include <cstddef>
#include <cstdint>
#include <string>
#include <string_view>

#include "hmac_sha256.hpp"
#include "release_sig.hpp"
#include "semver.hpp"

namespace eh3d::server_update {

constexpr char kProtocol[] = "eh3d-node-update/1";
constexpr std::uint64_t kNonceMs = 60000;   // how long a nonce is good for
constexpr std::size_t kNonces = 4;          // how many are kept at once
constexpr std::size_t kNonceBytes = 16;     // 32 hex characters
constexpr std::size_t kKeyLength = 64;
constexpr std::size_t kMinImage = 100 * 1024;
constexpr std::uint64_t kStallMs = 15000;

// HTTPS-only mode sends plain HTTP to HTTPS, except these two routes while the server updates are on: a server that registered the node as `http` cannot follow a redirect with a body.
inline bool plain_http_serves(std::string_view uri, bool enabled) {
  if (!enabled) return false;
  const std::string_view path = uri.substr(0, uri.find('?'));
  return path == "/api/v1/server-update" || path == "/api/v1/server-update/image";
}

// The key of a node: exactly 64 lowercase hex characters, as the server makes it.
inline bool valid_key(std::string_view key) {
  if (key.size() != kKeyLength) return false;
  for (const char c : key)
    if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return false;
  return true;
}

// The nonces handed out and not used yet. A new one takes the place of the oldest.
class Nonces {
 public:
  void put(const std::string& nonce, std::uint64_t now_ms) {
    if (nonce.empty()) return;
    held_[next_] = Entry{nonce, now_ms};
    next_ = (next_ + 1) % kNonces;
  }
  // True once for a nonce this node gave less than a minute ago; it is used up whatever happens next.
  bool take(const std::string& nonce, std::uint64_t now_ms) {
    if (nonce.empty()) return false;
    for (Entry& entry : held_) {
      if (entry.nonce != nonce) continue;
      const bool fresh = now_ms >= entry.at_ms && now_ms - entry.at_ms <= kNonceMs;
      entry = Entry{};
      return fresh;
    }
    return false;
  }
  void clear() {
    for (Entry& entry : held_) entry = Entry{};
  }

 private:
  struct Entry {
    std::string nonce;
    std::uint64_t at_ms = 0;
  };
  std::array<Entry, kNonces> held_{};
  std::size_t next_ = 0;
};

// What a request says about itself (the headers; empty text for a header that is not there).
struct Request {
  std::size_t content_length = 0;
  std::string nonce, version, signature_bytes, sha256, mac;
};

// The answer to the server: 200 and "" when the image is installed, otherwise a status and a lowercase word.
struct Answer {
  int code = 200;
  const char* error = "";
  bool ok() const { return code == 200; }
};

// The proof the server sends: the HMAC-SHA256, keyed with the key's text, of these eight lines.
inline std::string proof(std::string_view key, std::string_view nonce, std::string_view product, std::string_view board, std::string_view version, std::size_t signature_len,
                         std::size_t image_len, std::string_view body_sha256) {
  std::string message;
  for (const std::string_view line : {std::string_view(kProtocol), nonce, product, board, version}) message.append(line).append("\n");
  message.append(std::to_string(signature_len)).append("\n").append(std::to_string(image_len)).append("\n").append(body_sha256).append("\n");
  return hash::to_hex(hash::hmac_sha256(reinterpret_cast<const std::uint8_t*>(key.data()), key.size(), message));
}

namespace detail {
inline bool to_length(const std::string& text, std::size_t& out) {
  if (text.empty() || text.size() > 9) return false;
  std::size_t n = 0;
  for (const char c : text) {
    if (c < '0' || c > '9') return false;
    n = n * 10 + static_cast<std::size_t>(c - '0');
  }
  out = n;
  return true;
}
template <class Node>
struct Writer {
  Node& node;
  ~Writer() { node.release_writer(); }
};
template <class Node>
struct Slot {
  Node& node;
  bool done = false;
  ~Slot() {
    if (!done) node.slot_abort();
  }
};
// The next bytes of the body, exactly `want` of them. A connection that says nothing for kStallMs, or closes, ends it.
template <class Node>
Answer read_all(Node& node, std::uint8_t* to, std::size_t want) {
  std::size_t got = 0;
  std::uint64_t last_ms = node.now_ms();
  while (got < want) {
    const int n = node.read(to + got, want - got);
    if (n < 0) return {400, "upload_interrupted"};
    if (n == 0) {
      if (node.now_ms() - last_ms > kStallMs) return {408, "upload_stalled"};
      continue;
    }
    last_ms = node.now_ms();
    got += static_cast<std::size_t>(n);
  }
  return {};
}
}  // namespace detail

// One POST /api/v1/server-update/image. `Node` is the node:
//   bool enabled(); std::string key(); const char* product(); const char* board(); std::string running_version(); std::size_t max_image();
//   bool machine_busy(); bool writer_busy(); bool claim_writer(); void release_writer();
//   bool take_nonce(const std::string&);                  // Nonces::take, under the node's own lock
//   bool brake_allows(); void wrong_proof(); std::uint64_t now_ms();
//   int read(std::uint8_t*, std::size_t);                  // bytes of the body: >0 read, 0 nothing yet, <0 the connection is gone
//   void hash_body(const std::uint8_t*, std::size_t); std::string body_hash();
//   Answer slot_begin(std::size_t image_size); bool slot_write(const std::uint8_t*, std::size_t); void slot_abort();
//   Answer slot_accept(const std::string& signature, const std::string& version);   // the checks of an upload, then set to boot
// `chunk` is the caller's buffer for the image (one writer at a time uses it).
template <class Node>
Answer install(Node& node, const Request& request, std::uint8_t* chunk, std::size_t chunk_size) {
  const std::string key = node.key();
  if (!node.enabled() || !valid_key(key)) return {409, "server_update_off"};
  if (node.machine_busy()) return {409, "machine_armed"};
  if (node.writer_busy()) return {409, "ota_busy"};
  if (!node.brake_allows()) return {429, "too_many_attempts"};

  std::size_t signature_len = 0;
  const bool length_ok = detail::to_length(request.signature_bytes, signature_len) && signature_len < request.content_length;
  const std::size_t image_len = length_ok ? request.content_length - signature_len : 0;
  const bool known = node.take_nonce(request.nonce);
  const std::string expected = proof(key, request.nonce, node.product(), node.board(), request.version, signature_len, image_len, request.sha256);
  const bool proven = hash::same_text(expected, request.mac);
  if (!known || !length_ok || !proven) {
    node.wrong_proof();
    return {401, "bad_proof"};
  }

  if (signature_len == 0 || signature_len > release_sig::kMaxSignatureText) return {422, "bad_signature_file"};
  if (image_len < kMinImage || image_len > node.max_image()) return {413, "bad_size"};
  if (!semver::is_newer(request.version, node.running_version())) return {409, "not_newer"};   // before anything is erased

  if (!node.claim_writer()) return {409, "ota_busy"};
  const detail::Writer<Node> writer{node};
  if (node.machine_busy()) return {409, "machine_armed"};

  std::string signature(signature_len, '\0');
  if (const Answer a = detail::read_all(node, reinterpret_cast<std::uint8_t*>(&signature[0]), signature_len); !a.ok()) return a;
  node.hash_body(reinterpret_cast<const std::uint8_t*>(signature.data()), signature_len);
  release_sig::Signature parsed;
  if (!release_sig::parse(signature, parsed)) return {422, "bad_signature_file"};

  if (const Answer a = node.slot_begin(image_len); !a.ok()) return a;
  detail::Slot<Node> slot{node};
  std::size_t got = 0;
  std::uint64_t last_ms = node.now_ms();
  while (got < image_len) {
    const std::size_t want = chunk_size < image_len - got ? chunk_size : image_len - got;
    const int n = node.read(chunk, want);
    if (n < 0) return {400, "upload_interrupted"};
    if (n == 0) {
      if (node.now_ms() - last_ms > kStallMs) return {408, "upload_stalled"};
      continue;
    }
    last_ms = node.now_ms();
    if (got == 0 && chunk[0] != 0xE9) return {422, "not_firmware"};   // the first byte of an ESP32 image
    if (!node.slot_write(chunk, static_cast<std::size_t>(n))) return {500, "ota_write"};
    node.hash_body(chunk, static_cast<std::size_t>(n));
    got += static_cast<std::size_t>(n);
  }
  if (!hash::same_text(node.body_hash(), request.sha256)) return {422, "bad_hash"};
  const Answer accepted = node.slot_accept(signature, request.version);
  slot.done = accepted.ok();
  return accepted;
}

}  // namespace eh3d::server_update
