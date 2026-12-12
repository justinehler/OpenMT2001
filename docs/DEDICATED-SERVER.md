# Dedicated Headless Multiplayer Server

Run an always-on OpenMT2001 multiplayer server on Linux, macOS, or in Docker with **no GPU, window system, or audio stack**.

> **Player-supplied game data required:** OpenMT2001 is an open-source engine and does **not** include any original 2001 game assets, scripts, or executables. Every server operator must supply their own legally obtained copy of the original game files (mounted read-only). All players connecting to the server must use the **same OpenMT2001 build** and **matching original game version** (for example, all on version 1.4).

> **Network security note:** OpenMT2001's multiplayer TCP protocol is currently **unencrypted and unauthenticated**. Run dedicated servers on a trusted home LAN, a private VPN (such as WireGuard or Tailscale), or behind firewall rules restricting access to players you trust.

---

## 60-Second Quick Start

### Option A: Docker Compose (recommended)

1. Copy the example configuration and point Docker at your own read-only game folder:

   ```bash
   cd deploy/server
   cp server.example.toml server.toml
   ```

2. Edit `deploy/server/docker-compose.yml` so `./game-data:/data:ro` points to your local copy of the original game installation, and adjust `server.toml` if desired.

3. Build and start the server:

   ```bash
   docker compose up -d --build
   docker compose logs -f
   ```

4. To use the interactive admin console while running in Docker:

   ```bash
   docker attach openmt2001-server
   # Detach without stopping the server: Ctrl-P then Ctrl-Q
   ```

### Option B: Direct Binary (Linux / macOS)

1. Build the lightweight headless binary (no GPU/windowing dependencies):

   ```bash
   cargo build --release --locked -p openmt-headless --bin headless
   ```

2. Generate a starter `server.toml`:

   ```bash
   ./target/release/headless --write-default-config server.toml
   ```

3. Start the server, pointing `--data-dir` at your original game folder:

   ```bash
   ./target/release/headless server \
     --config server.toml \
     --data-dir /path/to/your/game-data
   ```

   You can also invoke `--dedicated` in place of `server` (`headless --dedicated --config server.toml --data-dir ...`).

### Option C: systemd Service (Linux Server / VPS)

1. Install the binary, config, and read-only game data:

   ```bash
   sudo useradd --system --no-create-home --shell /usr/sbin/nologin openmt
   sudo install -m 0755 target/release/headless /usr/local/bin/openmt-headless
   sudo mkdir -p /etc/openmt2001 /srv/openmt2001/data
   sudo cp deploy/server/server.example.toml /etc/openmt2001/server.toml
   # Copy your legally owned original game files into /srv/openmt2001/data
   ```

2. Install and enable the unit file:

   ```bash
   sudo cp deploy/server/openmt2001-server.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now openmt2001-server
   sudo journalctl -u openmt2001-server -f
   ```

---

## Ports & Firewall

| Port | Protocol | Purpose | Required |
|------|----------|---------|----------|
| `2310` | TCP | Multiplayer lobby & gameplay transport (configurable via `bind`) | Yes |
| `2311` | UDP | Local network (LAN) server discovery (`lan_discovery = true`) | LAN only |

- **LAN play:** Allow `2310/tcp` and `2311/udp` on the host firewall. Players on the same subnet will see the server automatically in **Multiplayer**.
- **Direct IP / VPN play:** Allow `2310/tcp` (or your configured port). Players connect by entering `<server-ip>` (or `<server-ip>:<port>`) in the OpenMT2001 multiplayer screen or launching with `-join <server-ip>`. You can set `lan_discovery = false` on internet/VPN-only hosts.
- **Example UFW rules (Linux):**
  ```bash
  sudo ufw allow 2310/tcp
  sudo ufw allow 2311/udp   # omit if lan_discovery = false
  ```

---

## Configuration (`server.toml`)

Generate a fresh commented file anytime with:

```bash
headless --write-default-config server.toml
```

| Key | Default | Description |
|-----|---------|-------------|
| `bind` | `"0.0.0.0:2310"` | Local IP and TCP port to listen on. |
| `session_name` | `"OpenMT2001 Server"` | Name shown in the lobby browser (`1..=31` printable characters). |
| `password` | `""` | Reserved join password field. The current lobby wire protocol does not transmit a password during handshake yet; if set, the server logs a startup warning. Use a private LAN/VPN or firewall for access control. |
| `map` | `"goodspread.lua"` | Multiplayer map filename under `scripts/MAPS/` (for example `goodspread.lua`, `empty.lua`). |
| `objective` | `"net0"` | Multiplayer level / objective (`net0`..`net6` or numeric ID `300000`..`300006`). |
| `target` | `0` | Objective target value (`0` uses the objective's default initial target). |
| `ai_players` | `2` | Number of AI opponents (`0..=5`). |
| `ai_difficulty` | `"normal"` | AI and scenario difficulty: `"easy"` (`0`), `"normal"` (`1`), or `"hard"` (`2`). |
| `max_humans` | `4` | Maximum human slots in the 6-slot match (`1..=6`, with `max_humans + ai_players <= 6`). |
| `min_humans_to_start` | `1` | Minimum connected remote human players required before auto-starting. |
| `auto_start_when_ready` | `true` | Automatically start once `min_humans_to_start` remote players join and mark themselves ready. |
| `auto_restart` | `true` | Automatically reopen a fresh lobby after a match finishes (or when all remote players leave). |
| `lan_discovery` | `true` | Respond to UDP 2311 LAN discovery probes. |

### How the 6 Lobby Slots Work

OpenMT2001 matches support up to **6 total slots**:
- **Slot 0** is always the dedicated server host (authority).
- **Slots 1–5** are shared between remote human players and AI opponents (`max_humans + ai_players <= 6`).
- With the default `max_humans = 4` and `ai_players = 2`, slot 0 is the server host, up to **3 remote human clients** can join open slots 1–3, and **2 AI players** occupy slots 4–5.
- With `ai_players = 0` and `max_humans = 5`, up to **5 remote human clients** can join.

### Useful CLI Overrides

Any core option can be overridden on the command line without editing `server.toml`:

```bash
headless server --config server.toml --data-dir /data \
  --bind 0.0.0.0:2320 \
  --session-name "Weekend Match" \
  --map empty.lua \
  --objective net1 \
  --ai-players 1 \
  --ai-difficulty hard \
  --no-lan-discovery
```

Run `headless server --help` for the complete list of flags.

---

## Interactive Admin Console

While the server is running (both in the lobby and mid-match), type commands into `stdin` (an optional leading `/` is accepted):

| Command | Effect |
|---------|--------|
| `status` | Prints current phase (`lobby`, `starting`, `playing`), match number, current simulation tick, bind address, map, objective, uptime, and all 6 player slots. |
| `say <message>` | Broadcasts a server chat message to all connected players in the lobby or active match. |
| `kick <slot>` | Cleanly disconnects the remote human player in slot `1..5` (removes them from the lobby and reopens the slot, or drops them cleanly from an active match). |
| `start` | Starts the match from the lobby immediately once at least 2 total players are present and all connected players are ready. |
| `restart` | Ends the current match (or resets the lobby) cleanly and reopens a fresh lobby. |
| `help` | Lists all available admin commands. |
| `quit` | Shuts down the server cleanly (same graceful path as `SIGINT` / `Ctrl-C` and `SIGTERM`). |

When running non-interactively (for example under `systemd` where `stdin` is closed), the server ignores `stdin` EOF and continues running until stopped with `SIGTERM` or `SIGINT`.

---

## Troubleshooting

- **"supply player-owned original game files via --data-dir"**: Pass `--data-dir <path>` pointing to your original game installation folder (or pass explicit `--assets`, `--scene-root`, and `--executable` paths).
- **Version mismatch on join**: The server and every joining player must use matching original game files (for example, all v1.4). Check the server startup logs and verify every player points OpenMT2001 at the same release.
- **Cannot connect from another machine**: Confirm TCP port `2310` (or your `bind` port) is open in the firewall and forwarded if behind NAT, and that `bind` is `0.0.0.0:<port>` rather than `127.0.0.1:<port>`.
- **Map not found**: Check that `map` in `server.toml` matches a filename inside your game data's `scripts/MAPS/` directory (such as `goodspread.lua` or `empty.lua`).
