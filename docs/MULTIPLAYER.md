# Multiplayer

Multiplayer in OpenMT2001 is **experimental**. It uses OpenMT2001's own TCP protocol, so it cannot connect to the original 2001 game. Traffic is not encrypted — stick to a trusted home LAN or a private VPN (such as WireGuard or Tailscale).

For an always-on headless server, see [DEDICATED-SERVER.md](DEDICATED-SERVER.md).

## Requirements

- **Matching OpenMT2001 build:** Everyone must run the same build (check with `openmt2001 --version`).
- **Matching original game files:** Everyone needs the same release (for example, all v1.4) and identical map files. Version mismatches are refused on join; content mismatches are caught before the city starts.
- **Up to 6 players** total (humans and AI combined).

## Hosting a game

1. Open **Multiplayer** from the main menu and click **Host**.
2. Set a session name, scenario, map, and difficulty (and an optional password in the password box before hosting) to open the lobby.
3. Add AI opponents if you want, wait for human players to join and ready up, then click **Start**.

Hosts listen on **TCP 2310** by default and answer LAN discovery pings on **UDP 2311**.

- **CLI shortcut:** Launch with `-host` (plus optional `-sessionname <name>`, `-port <1..65535>`, and `--password <pw>`). See [ALPHA.md](ALPHA.md#useful-command-line-options).
- **Playing over the internet:** Forward **TCP 2310** (or your `-port`) on the host's router, or use a private VPN. In games with 3+ humans, each joining player also opens a standby port for host migration — peers need to be able to reach each other if the host drops.

## Joining, spectating, and reconnecting

- **LAN:** Open **Multiplayer**; games on the local subnet show up automatically with their game version. Pick one and click **Join**.
- **Direct IP:** Type `<IP>` or `<IP>:<port>` into the address box and press Enter to probe it, or launch with `-join <IP>` (and `-port <port>` if needed). If the host is unreachable, OpenMT2001 explains why (timed out, port refused, no route, or not an OpenMT2001 host).
- **Passwords:** If a host or dedicated server requires a password, enter it in the masked password box (or pass `--password <pw>`). Passwords are verified with a per-connection salted SHA-256 handshake — plaintext never crosses the wire.
- **Spectate:** Click **Spectate** in the multiplayer browser (or launch with `--spectate [IP]`) to watch a lobby or live match in read-only mode. A `SPECTATING` pill appears at the top of the screen while spectating.
- **Reconnect:** If you drop out of an active match unexpectedly, click **Reconnect** in the multiplayer browser to jump back into your slot without re-entering a lobby.

## Host migration and disconnects

- **Host quits or crashes:** Remaining human players migrate automatically to the next human in lobby admission order. In 3+ human games, surviving clients reconnect to the new host, reconcile committed commands, and keep playing. In a 2-human game, the remaining player becomes host.
- **Unresponsive peers (60s timeout):** If a player goes silent (frozen, suspended, or disconnected), a waiting banner appears after 5 seconds and the peer is dropped after 60 seconds so the match can continue without them.
- **Split-authority protection:** Dropped clients — and peers whose own clock stalled past the 60-second limit — return to the main menu with a **Connection lost** notice rather than continuing alone into a fake win.

## Current limits

- **Trusted networks only:** Passwords gate lobby entry, but gameplay traffic isn't encrypted.
- **Matching local maps:** Supplied game folders are read-only, so everyone needs the same local copy of the selected map.
- **Network controls:** 4x speed, Turbo Speed, manual pause, and quick-save/load are disabled in multiplayer.
- **Experimental coverage:** Core city building, businesses, property offers, cards, auctions, chat, and host migration work, though not every original command family is implemented yet. An unsupported command leaves the session cleanly. See [KNOWN-ISSUES.md](KNOWN-ISSUES.md#multiplayer).
