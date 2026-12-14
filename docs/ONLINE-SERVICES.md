# Online Services (Server Directory & Room-Code TCP Relay)

OpenMT2001 includes an opt-in, self-hostable **Public Server Directory** (`openmt2001-directory`) and **Zero-Port-Forwarding Room-Code TCP Relay** (`openmt2001-relay`).

> **Opt-in, and not yet connected to the game:**
> The two servers below are complete and self-hostable. The engine side is a client **library** only ([Engine client library](#engine-client-library)): the `game` executable and the dedicated server have no `--directory-url` or `--relay-url` flag, and no in-game screen lists or joins lobbies through these services yet. The library lives behind the `online-services` Cargo feature of the `openmt2001` crate, which is **OFF by default** and **never enabled in public release or nightly alpha builds**. No production or hosted server URLs are hardcoded anywhere in the codebase.

## Architecture

### 1. Public Server Directory (`openmt2001-directory`)

A stateless, in-memory HTTP/1.1 JSON server in `crates/online-services/` with bounded memory, strict request size caps, and automatic lobby TTL expiry (default 60 seconds).

| Endpoint | Method | Purpose |
| --- | --- | --- |
| `/healthz` | `GET` | Health check returning `{"status":"ok","active_lobbies":N}` |
| `/v1/lobbies` | `GET` | List active, non-expired lobbies (secret tokens are never exposed) |
| `/v1/lobbies` | `POST` | Register a new lobby or refresh/update an existing one |
| `/v1/lobbies/{id}` | `DELETE` | Cleanly deregister a lobby using `Authorization: Bearer <secret_token>` |

#### Registration payload (`POST /v1/lobbies`)

```json
{
  "id": "my-lobby-1",
  "name": "Friday Night Metro",
  "map": "downtown",
  "players": 1,
  "max_players": 4,
  "engine_version": "0.1.0",
  "join_mode": { "kind": "relay", "room_code": "ABCD-23" },
  "has_password": false
}
```

- `join_mode` accepts either `{ "kind": "direct", "address": "host:port" }` or `{ "kind": "relay", "room_code": "ABCD-23" }`.
- Initial registration returns `201 Created` with `{ "lobby": ..., "secret_token": "..." }` (or honors a caller-supplied `Authorization: Bearer <token>`).
- Subsequent heartbeats (`POST /v1/lobbies` for an existing `id`) and `DELETE /v1/lobbies/{id}` require the matching `Authorization: Bearer <secret_token>` header; mismatches return `401` / `403`.
- Request bodies exceeding `--max-body-bytes` (default `4096`) are rejected with `413 Payload Too Large` before allocation.

### 2. Zero-Port-Forwarding Room-Code TCP Relay (`openmt2001-relay`)

A lightweight TCP relay using the **host-accept-channel** model so OpenMT2001's lockstep `OMT1` TCP transport works unchanged with zero router port-forwarding:

1. The host opens one outbound control TCP connection to the relay and sends `CreateRoom`.
2. The relay assigns a unique 6-character human-friendly room code (`XXXX-XX`, omitting ambiguous `0`, `O`, `1`, `I`) and a 16-byte `host_token`.
3. A joining client connects to the relay and sends `JoinRoom(room_code)`.
4. The relay sends `IncomingPeer(pair_id)` to the host over the control stream.
5. The host opens a fresh outbound TCP connection to the relay and sends `AcceptPeer(pair_id, host_token)`.
6. The relay sends `Paired` to both ends and transparently splices raw TCP bytes in both directions with clean half-close EOF propagation.

Each client gets a standard `TcpStream` on both host and client sides — 100% transparent to `OpenMT2001`'s `network::transport` and `network::codec` wire framing.

### Engine client library

`src/network/online/` is compiled only with `--features online-services`. It is what a future game or dedicated-server integration would call; today only its own tests use it.

| Item | Purpose |
| --- | --- |
| `DirectoryClient` | `healthz`, `register_or_heartbeat`, `list_lobbies` and `deregister` against a directory URL |
| `RelayHost`, `relay_join` | Create a room and accept paired streams as a host; join a room by code as a client |
| `RelayHostForwarder`, `RelayClientProxy` | Bridge relay streams to and from a local TCP address, so the existing lobby transport is unchanged |
| `OnlineConfig::from_args` | Parses `--directory-url <URL>` and `--relay-url <HOST:PORT>` from an argument list. No executable passes its arguments to it yet |

## Running Locally

Start both services on loopback:

```bash
cargo run -p openmt-online-services --bin openmt2001-directory -- --bind 127.0.0.1:8080
cargo run -p openmt-online-services --bin openmt2001-relay -- --bind 127.0.0.1:2312
```

Run the server unit tests and feature-gated end-to-end engine tests:

```bash
cargo test --locked -p openmt-online-services
cargo test --locked -p openmt2001 --lib --features online-services network::online
```

Verify public/default builds compile with `online-services` completely disabled:

```bash
cargo check --workspace --all-targets
cargo test --lib
```

## Self-Hosting with Docker Compose

Build and run both services from the repository root. The image is built with `--locked` from the repository's `Cargo.lock`, so it uses the same dependency versions as every other build:

```bash
docker compose -f deploy/online-services/docker-compose.yml up --build -d
```

### Environment variables

- **Directory (`openmt2001-directory`):**
  - `OPENMT_DIRECTORY_BIND` (default `127.0.0.1:8080`)
  - `OPENMT_DIRECTORY_TTL_SECS` (default `60`)
  - `OPENMT_DIRECTORY_MAX_LOBBIES` (default `256`)
- **Relay (`openmt2001-relay`):**
  - `OPENMT_RELAY_BIND` (default `127.0.0.1:2312`)
  - `OPENMT_RELAY_MAX_ROOMS` (default `128`)
  - `OPENMT_RELAY_IDLE_TTL_SECS` (default `300`)

## Security Notes

- Put `openmt2001-directory` behind a TLS-terminating reverse proxy (such as Caddy or Nginx) with rate limiting if exposing it on the public internet.
- OpenMT2001's lockstep `OMT1` TCP wire protocol is unencrypted and unauthenticated; relay rooms should only be shared with players you trust.
