# CORVAX in Rust (ESP32)

The CORVAX protocol for devices that can't run the JS core, with **WebRTC DataChannels** (str0m, pure-Rust crypto).

| Crate | What |
|---|---|
| `corvax` | identity, signatures, sealed messages (plain, compressed, kept), Beacons, anchor lines, KRPC over HTTP, topics (ids, signed provider records, `cx_tpub`/`cx_tfind`), a peer (join, publish, resolve, inbox polls, send), mesh queries on the control channel, WebRTC (answer and dial, channels 0 `app` and 1 `cx`) |
| `corvax-cli` | `corvax-rs "<anchor line>" [name]`: the peer on a desktop (3.9 MB); echoes messages, prints DataChannel data |
| `esp32` | firmware for the ESP32-S3 (PSRAM recommended): Wi-Fi, identity in NVS, HTTPS anchors, accepts DataChannels |

**Conformance:** `cargo test` checks every primitive against `corvax/tests/vectors.json`, made by the JS core (`node scripts/vectors.js` in CORVAX): identical keys, signatures and records; messages sealed in JS open here and the reverse.

**Tested against the JS core:** a JS peer resolved a Rust peer's record, exchanged sealed messages with it both ways, and opened a WebRTC DataChannel to it through a JS anchor.

**Firmware status: does not build yet.** ESP-IDF and the Xtensa toolchain set up fine in CI, but str0m's pure-Rust crypto backend still makes its DTLS certificate with `rcgen`, which is built on `aws-lc`, a C library without Xtensa support. The fix: patch `str0m-rust-crypto` (via `[patch.crates-io]`) to make the self-signed certificate without `rcgen` (Ed25519 or P-256 from the RustCrypto crates), or build without the `webrtc` feature in the meantime (messages, records and inboxes work without it).

**Not yet tested:** anything on real hardware. Not in the port: UDP DHT routing, topic watches (`cx_twatch`) and broadcasts, routing and carrying for others (it answers mesh queries for itself only).

**Topics:** `topic::Record::make` signs with any Ed25519 key through a closure, so another system's key can be its own
CORVAX presence (goober-link publishes its iroh endpoint id this way to find other swarms):

```rust
use corvax::topic::{topic_id, Record, publish, find, LEASE_MS};
let t = topic_id("goober-swarm/plaza/v1").unwrap();
let rec = Record::make(t, my_pub, seq, now + LEASE_MS, |m| my_key.sign(m));
publish(&net, "https://corvax.sloev.workers.dev", &[rec], timeout)?;
let others = find(&net, "https://corvax.sloev.workers.dev", &[t], now, timeout)?;   // verified, live records
```

## ESP32-S3

```sh
cargo install espup espflash ldproxy && espup install
cd esp32
WIFI_SSID=… WIFI_PASS=… cargo run --release        # builds, flashes, opens the monitor
```
It logs its CORVAX address; connect from any CORVAX app: `await me.connect(address)`.
