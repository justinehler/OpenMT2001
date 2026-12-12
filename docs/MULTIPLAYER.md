# Multiplayer

Multiplayer in OpenMT2001 is **experimental**. It uses OpenMT2001's own TCP protocol, so it cannot connect to the original 2001 game. Connections are neither authenticated nor encrypted: play only on a trusted private network (a home LAN or a private VPN).

## Requirements

- **Same OpenMT2001 build.** Every player must run the same build (check the build number in the window title bar or run `openmt2001 --version`).
- **Same original game version and files.** Every player must use the same original game version (for example, all on 1.4, or all on 1.3) and matching game files and maps. If versions differ, joining is refused with a notice naming both versions; if the underlying game data differs, startup stops with a notice.
- **Up to 6 players** (humans and computer players combined).

## Hosting a game

1. Open **Multiplayer** from the main menu, then choose **Host**.
2. Pick a session name, scenario, map and difficulty, then open the lobby.
3. Wait for the other players to join and mark themselves ready, add any computer players you want, and choose **Start**.

By default the host listens on **TCP port 2310** and answers local-network discovery on **UDP port 2311**.

- **Command-line shortcuts:** start with `-host` (and optionally `-sessionname <name>` and `-port <1..65535>`). See [ALPHA.md](ALPHA.md#useful-command-line-options) for all launch options.
- **Hosting across the internet:** if the host is behind a home router or firewall, forward **TCP port 2310** (or whichever port you picked with `-port`) to the host computer, or connect over a private VPN. In games with 3 or more humans, host migration also uses a standby port opened by each joining player; peers that need to reconnect directly during migration must be able to reach each other's standby port.

## Joining a game

- **On a local network (LAN):** open **Multiplayer** from the main menu. Open sessions on the same LAN appear in the session list automatically (each row shows the host's game version). Select a session and choose **Join**.
- **By direct IP address:** type the host's IP address (or `IP:port` if the host is not on port 2310) into the address box and probe it, or start the game with `-join <IP>` (and `-port <port>` if needed). If the address cannot be reached, OpenMT2001 returns to the session list with a notice explaining why (no answer within the wait, nothing listening on that port, no network route, or not a game of this version).

## Host migration and disconnects

- **Clean host quit or crash:** when the host leaves or closes during play, the remaining human players automatically migrate to the next human in lobby admission order. In a 3-or-more-human game, surviving clients reconnect to the new host, reconcile any committed commands from the old host, and continue playing together. In a 2-human game, the remaining human becomes host and plays on.
- **Unresponsive player (60-second timeout):** if a peer stops answering (frozen process, suspended computer, or lost network) for 60 seconds, the active side drops that link and shows a banner saying who stopped answering and that the game continues without them.
- **Split-authority protection:** when the host drops a silent client, it sends a `Dropped` notice before closing the link. A dropped client — or a frozen host or client whose own clock stalled near the 60-second limit before its links ended — treats the session as lost and returns to the menu with a **Connection lost** notice instead of promoting itself or continuing to a solo win.

## Current limits

- **Trusted private networks only.** There is no login, authentication or encryption.
- **Same map copy required when game files are read-only.** Supplied game directories are treated as read-only, so players need a matching local copy of the selected map.
- **Network game controls:** 4x speed and manual pause are disabled during network games.
- **Experimental gameplay coverage:** core multiplayer setup, chat, city commands, property transfers, deadlines and host migration work, but not every original command family is supported yet; an unsupported command causes the client to leave the session cleanly. See [KNOWN-ISSUES.md](KNOWN-ISSUES.md#multiplayer).
