# Dedicated Headless Multiplayer Server

Run an always-on OpenMT2001 multiplayer server on Linux, macOS, or Docker with **no GPU, window system, or audio stack**.

> **Game files required:** OpenMT2001 doesn't include original 2001 game files. Point the server at your own read-only copy of *Monopoly Tycoon*. Every connecting player must run the **same OpenMT2001 build** and **same original game version** (e.g., all v1.4).

> **Network security:** Lobby passwords use salted SHA-256 challenge/response (no plaintext over the wire), but gameplay traffic isn't encrypted. Host on a trusted LAN, behind firewall rules, or over a private VPN (WireGuard / Tailscale).

---

## Quick Start

### Option A: Docker Compose (recommended)

1. Copy the example config:

   ```bash
   cd deploy/server
   cp server.example.toml server.toml
   ```

2. Edit `deploy/server/docker-compose.yml` so `./game-data:/data:ro` points to your local game folder, and tweak `server.toml` as needed.

3. Build and launch:

   ```bash
   docker compose up -d --build
   docker compose logs -f
   ```

4. Attach to the interactive admin console anytime:

   ```bash
   docker attach openmt2001-server
   # Detach without stopping the server: Ctrl-P then Ctrl-Q
   ```

### Option B: Direct Binary (Linux / macOS)

1. Build the lightweight headless binary:

   ```bash
   cargo build --release --locked -p openmt-headless --bin headless
   ```

2. Generate a starter config:

   ```bash
   ./target/release/headless --write-default-config server.toml
   ```

3. Launch the server:

   ```bash
   ./target/release/headless server \
     --config server.toml \
     --data-dir /path/to/your/game-data
   ```

   (`headless --dedicated ...` works identically to `headless server ...`.)

### Option C: systemd Service (Linux)

1. Install the binary, config, and read-only game files:

   ```bash
   sudo useradd --system --no-create-home --shell /usr/sbin/nologin openmt
   sudo install -m 0755 target/release/headless /usr/local/bin/openmt-headless
   sudo mkdir -p /etc/openmt2001 /srv/openmt2001/data
   sudo cp deploy/server/server.example.toml /etc/openmt2001/server.toml
   # Copy your original game files into /srv/openmt2001/data
   ```

2. Enable and start the service:

   ```bash
   sudo cp deploy/server/openmt2001-server.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now openmt2001-server
   sudo journalctl -u openmt2001-server -f
   ```

---

## Ports & Firewall

| Port | Protocol | Purpose | Needed for |
|------|----------|---------|------------|
| `2310` | TCP | Lobby & gameplay transport (configured via `bind`) | Always |
| `2311` | UDP | LAN browser discovery (`lan_discovery = true`) | LAN only |

- **LAN:** Open `2310/tcp` and `2311/udp`. The server appears automatically in **Multiplayer** for players on the same subnet.
- **Direct IP / VPN:** Open `2310/tcp` (or your custom port). Players connect via `<server-ip>` / `<server-ip>:<port>` in the multiplayer screen or `-join <server-ip>`. You can disable `lan_discovery = false` on VPN/internet hosts.
- **UFW example (Linux):**
  ```bash
  sudo ufw allow 2310/tcp
  sudo ufw allow 2311/udp   # skip if lan_discovery = false
  ```

---

## Configuration (`server.toml`)

Generate a commented default file anytime with `headless --write-default-config server.toml`.

| Key | Default | Description |
|-----|---------|-------------|
| `bind` | `"0.0.0.0:2310"` | Local IP and TCP port to listen on. |
| `session_name` | `"OpenMT2001 Server"` | Name shown in the lobby browser (`1..=31` printable chars). |
| `password` | `""` | Optional join password enforced via salted SHA-256 challenge/response (leave empty for an open lobby; plaintext never crosses the wire). |
| `map` | `"goodspread.lua"` | Map filename under `scripts/MAPS/` (e.g. `goodspread.lua`, `empty.lua`). |
| `objective` | `"net0"` | Multiplayer objective (`net0`..`net6` or `300000`..`300006`). |
| `target` | `0` | Objective target value (`0` uses the level's default). |
| `ai_players` | `2` | Number of AI opponents (`0..=5`). |
| `ai_difficulty` | `"normal"` | `"easy"` (`0`), `"normal"` (`1`), or `"hard"` (`2`). |
| `max_humans` | `4` | Max human slots (`1..=6`, with `max_humans + ai_players <= 6`). |
| `min_humans_to_start` | `1` | Minimum connected remote humans required to auto-start. |
| `auto_start_when_ready` | `true` | Auto-start once `min_humans_to_start` remote players join and ready up. |
| `auto_restart` | `true` | Reopen a fresh lobby automatically when a match ends or everyone leaves. |
| `lan_discovery` | `true` | Answer UDP 2311 LAN discovery probes. |

### How the 6 Slots Work

Matches have **6 total slots**:
- **Slot 0** is the server host (authority).
- **Slots 1–5** hold remote human players and AI opponents (`max_humans + ai_players <= 6`).
- With defaults (`max_humans = 4`, `ai_players = 2`), up to **3 remote humans** take slots 1–3 and **2 AI opponents** take slots 4–5. Set `ai_players = 0` and `max_humans = 5` for up to 5 remote humans.

### CLI Overrides

Override any core option on the command line without touching `server.toml`:

```bash
headless server --config server.toml --data-dir /data \
  --bind 0.0.0.0:2320 \
  --session-name "Weekend Match" \
  --password "secret" \
  --map empty.lua \
  --objective net1 \
  --ai-players 1 \
  --ai-difficulty hard \
  --no-lan-discovery
```

Run `headless server --help` for every flag.

---

## Admin Console

Type commands into `stdin` while the server is running (an optional leading `/` is accepted):

| Command | Action |
|---------|--------|
| `status` | Show phase (`lobby`, `starting`, `playing`), match count, tick, bind address, map, objective, uptime, and all 6 slots. |
| `say <message>` | Broadcast a server chat message to everyone in the lobby or match. |
| `kick <slot>` | Disconnect the human player in slot `1..5`. |
| `start` | Start the match immediately once 2+ total players are present and ready. |
| `restart` | End the current match (or reset the lobby) and open a fresh lobby. |
| `help` | List admin commands. |
| `quit` | Shut down gracefully (same as `Ctrl-C` / `SIGTERM`). |

Under `systemd` or other non-interactive environments where `stdin` is closed, EOF is ignored and the server runs until `SIGTERM` or `SIGINT`.

---

## Troubleshooting

- **`"no game files specified: pass --data-dir <DIR>"`**: Point `--data-dir` at your original game folder (or pass `--assets`, `--scene-root`, and `--executable`).
- **Version mismatch on join**: Server and players must use matching game releases (e.g., all v1.4).
- **Can't connect from another machine**: Check that `2310/tcp` (or your custom port) is allowed in the firewall, forwarded if behind NAT, and that `bind` is `0.0.0.0:<port>` rather than `127.0.0.1:<port>`.
- **Map not found**: Verify `map` in `server.toml` matches a file inside `scripts/MAPS/` (such as `goodspread.lua` or `empty.lua`).
