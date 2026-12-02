# Multiplayer contract

Implementation at `7b498fc9`; source citations use repository-relative paths and function names.

## Compatibility with the original

Compatibility means reconstructing the original's gameplay, lobby, command ordering, clocks, barriers, results and
diagnostic behavior using player-supplied data. It does **not** mean network interoperability with the original
executable. The current contract deliberately uses a modern OpenMT protocol instead of DirectPlay. Retail wire
compatibility is neither provided nor claimed; no retail-peer interoperability test was found in the network code/tests.
GameSpy matchmaking is not implemented. See `src/network/transport.rs` (`Owner::listen`, `Owner::connect`) and
`src/network/codec.rs` (`encode`, `decode`), and the scope decision in
[#30](https://github.com/justinehler/OpenMT2001/issues/30).

Use the same engine revision and matching content on every peer. Protocol version 1 alone does not negotiate feature
support between different revisions. Startup compares a SHA-256 fingerprint of the startup-version marker, supplied
executable, archives, building data, palette, parameters, road routes, staged scripts/map, level and admitted roster. It
is content agreement, not peer authentication or proof of whole-game equivalence. See
`src/bin/frontend/intro/connected_start.rs` (`SceneInputs::stage_connected`, `hash_part`,
`SceneInputs::construct_connected`).

## Transport and discovery

- Play uses a TCP star: initially peer 0 is authority; up to five guests connect to it. The GUI binds IPv4 wildcard TCP
  port **2310** by default. `-port N` changes it; the owner API also supports an ephemeral port. Direct entry accepts an
  IP or socket address; it performs no DNS lookup. See `src/bin/frontend/multiplayer_route.rs` (`host_address`,
  `direct_address`) and `src/bin/frontend/multiplayer_launch.rs` (`Options::consume`).

- LAN browsing broadcasts an engine-only UDP query to **2311**, also queries loopback, and verifies replies through
  read-only TCP probes. Hosts answer only in the lobby. Queries repeat every two seconds; entries expire after three
  missed query epochs. At most 16 sessions are retained, with three concurrent LAN probes. UDP responder/receiver passes
  each handle at most 64 datagrams. Discovery failure leaves direct IP available. See `src/network/discovery.rs`
  (`Browser::open`, `enumerate`, `Responder::poll`) and `src/network/lobby/worker.rs` (`probe_selection`, `run`).

- Each guest opens an ephemeral TCP standby listener before startup readiness. The host records the guest's observed IP
  and reported port for migration; survivors must be able to connect directly to these listeners. There is no NAT
  traversal, relay service or Internet matchmaking. See `src/network/transport.rs` (`Owner::standby`,
  `Owner::standby_address`).

- TCP frames have a 36-byte little-endian header: OpenMT magic, version, tag, payload length, 16-byte session ID and
  per-link u64 sequence. The maximum complete frame is **2560 bytes**. Normal sequences begin at zero after admission
  and must be contiguous; resume admission restarts them. Fields are explicitly encoded, not native Rust layouts. See
  `src/network/codec.rs` (`encode`, `decode`, `Decoder::accept`).

- No encryption, password, authenticated identity or cryptographic integrity is supplied. Session IDs and sequence
  checks do not authenticate a player. Use a trusted private network. See `src/network/transport.rs` (`Link::queue`,
  `Transport::receive`) and `src/network/lobby/worker.rs` (`run`, `session`).

- Worker connect/probe setup normally uses three-second waits; LAN probes use one second. Initial transport handshakes
  expire after ten seconds, lobby information/admission after twelve, and content startup after 120 seconds. Connected
  links send keepalives about once per second and fail after 60 seconds of counted unanswered listening time. Each pass
  adds at most one second; local suspension is not charged as proof that a remote peer died. See
  `src/network/transport.rs` (`Link::silent`, `Link::keepalive_due`, `Transport::pump`) and
  `src/network/lobby/worker.rs` (`Handle::spawn`, `run`).

## Session lifecycle

1. Browse discovers sessions or probes a direct address without claiming a player row. Host setup selects session name,
   network scenario, objective parameter, map and global difficulty. Joining requires TCP Hello/Welcome and host
   admission into an open row. A full or starting session cannot admit a new human. See
   `src/bin/frontend/multiplayer_route.rs` (`Route::open`, `Route::activate_inner`) and `src/network/lobby/worker.rs`
   (`run`).

2. The lobby has six rows: human, AI, open or closed, and ten distinct character choices. A guest edits its own name,
   character and readiness. The host edits AI rows/difficulty and row kinds; replacing a joined human removes that
   connection from the lobby. The host stays ready and retains character arrows; a ready guest's arrows are disabled.
   Start requires more than one populated row and all populated rows ready, named and valid. See `src/network/lobby.rs`
   (`Snapshot::request`, `Snapshot::action`, `Snapshot::start_enabled`) and `src/bin/frontend/multiplayer_route.rs`
   (`Route::enabled`). Lobby host loss ends that lobby, without play migration.

3. Start freezes the roster and authority seed. Each peer stages content; guests report matching content and a standby
   port. The authority publishes the standby directory, then StartCommit. Only then is the constructed world bound to
   its captured attempt. Populated rows become compact gameplay rows; those row numbers are distinct from transport peer
   slots. Startup/auction barriers are separate from this content handshake. See `src/network/lobby/worker.rs` (`run`)
   and `src/bin/frontend/intro/connected_start.rs` (`Pending::start`, `SceneInputs::connect_joined`).

4. A missing guest map is downloaded at Start; a differing copy requires the guest's overwrite decision. Only the
   selected map is served. Chunks carry at most 2048 bytes, with a final short/empty piece. The receiver writes its own
   picker copy and installs a launch copy on completion. This can change that guest's local scripts folder. See
   `src/network/map_transfer.rs` (`Source::peek`), `src/network/lobby/worker.rs` (`receive_map_piece`) and
   `src/skirmish_maps.rs` (`Download::create`, `Download::finish`).

5. During play the authority orders commands and runs AI decision makers. Options, focus loss and statistics do not
   locally pause the connected game; player pause, local fast speed, manual Save and autosave are disabled. See
   `src/bin/frontend/live_host.rs` (`Host::options`, `Host::toggle_player_pause`, `Host::set_fast`, `Host::save_view`,
   `Host::tick`). There is no network save/resume or arbitrary midgame join.

6. A departed human receives ordered status/removal handling, not automatic AI substitution. On authority loss,
   survivors try candidates in lobby admission order. A ten-second resume collection window gathers survivors; retained
   commit tails (256 per peer) can bridge gaps, including through another donor. An ahead or expired prefix that cannot
   be bridged is refused. This transfers commands and the farthest reported deadline, not a world snapshot. See
   `src/network/directory.rs` (`successor`) and `src/network/lobby/worker/migration.rs` (`Coordinator::resume`,
   `Coordinator::collect`, `History::tail`).

7. Old-host ingress and adopted commits precede promotion. The simulation drains old synchronization as a client,
   switches command/barrier authority, then acknowledges to the worker before new synchronization is read. AI
   controllers are reactivated. Requests already sent to the old authority remain lost with their pending flags
   retained. A stalled candidate abandoned by survivors ends its own session. Unrecoverable host loss plays out granted
   ticks before menu return; an existing result may finish. See `src/session/tick.rs` (`promote_connection`,
   `Session::promote_connected`), `src/network/lobby/worker.rs` (`run`) and `src/bin/frontend/live_host.rs`
   (`Host::end_lost_connected_city`).

8. Results/statuses are authority commands; local result presentation and confirmed Options quit use roster-aware
   network End. Removing the local player closes its connection; the sole active human authority terminates the session
   on End. Other survivors can migrate. Cleanup clears network policy and disables the retained maintenance task. See
   `src/network/commands.rs` (`Request::player_status`, `Adapter::remove_departed`) and
   `src/session/tick/connected_end.rs` (`End::runtime`, `End::elimination`).

## Messages, commands and trust

`src/network.rs` (`Message`, `State::receive`) separates admission/probe, lobby/roster/edit, map transfer,
Start/Ready/Commit/Failure, standby resume/tail/verdict/authority, chat, player inbox, command
request/commit/deadline/rejection/drop, barrier/sample and transport Ping/Pong families. Codec shape validation comes
before owner phase, attempt, world, connection-role and sequence checks. Invalid frames close that link; semantic
command refusals use the paths below. A payload cannot assign itself an adopted connection identity.

The qualified command kinds are hexadecimal: 09/0a status/removal; 0f construction; 10 demolition; 11
opening/completion/refurbishment; 12 conversion; 13 business sale; 15 takeover; 16 transfer; 18 stock/price/rent terms;
19 building rights; 1a event cards; 1d admission/offer acceptance; 1e announcement; 1f bid/pass/withdraw/control; 20
closure; 27..2a auction notifications. Kind 16 has short and auction forms. Other request schemas are unsupported. The
detailed permission table lives in `src/network/commands.rs` (`Request::validate`, `Adapter::authorize`) and
`src/network/commands/auction.rs` (`Request::auction_payload`, `Adapter::authorize_auction`).

A client may act only for its bound human row; only the current authority acts for AI, publishes status/removal and
auction control, or completes pending buildings for remote humans. Target checks verify live pools, ownership and
building/business links; construction admission reserves occupancy. Malformed, wrong-row or stale-serial command
requests are rejected; a receiving client leaves on CommandRejected. Stale live targets and amounts matching no
permitted quote are dropped, with CommandDropped releasing the requester's pending state. Occupied construction requests
are silently dropped. See `src/network/commands.rs` (`Targets::check`, `Targets::dishonest`, `Adapter::receive`,
`Adapter::poll`, `Adapter::release_dropped`).

Construction/demolition quotes allow bounded land-value, hour and utility ownership variation while preserving submitted
costs. Prices/rent must be held values or reachable through the price arrows; stock targets retain signed i16 semantics.
Human property offers/acceptances are panel-bounded; AI offers have no fixed ceiling but accepted amounts cannot be
negative. Acceptance must have the delayed form and no extra delay. Remote short transfers are dropped when quote checks
are enabled. NaN/infinite construction, demolition and terms values are rejected; finite enormous values are also
subject to quote checks, not merely a finiteness test. See `src/network/commands/quotes.rs` (`Quotes::construction`,
`Quotes::demolition`, `Quotes::terms`, `Quotes::offer`, `Quotes::acceptance`) and `src/session/tick.rs`
(`Session::poll_connected_commands`, which supplies quotes).

Chat is at most 255 non-NUL bytes with six recipient bits; the authority stamps the sender. Player inbox descriptors are
separately routed 48-byte packets, not timed world commands; a client's sender must match its bound human row. This does
not establish full semantic validation of every inbox kind. See `src/network/chat.rs` (`Packet::validate`) and
`src/network/commands.rs` (`Adapter::receive`); pool-dependent routing is in `src/session/connected_messages.rs`
(`Session::receive_connected_messages`).

## Clocks, synchronization and mismatch behavior

Connected startup selects the authority seed and reseeds the city through the process RNG owner (`src/session.rs`,
`Session::initialize_connected_joined`, `Session::initialize_joined_inner`). Simulation logic runs at 25 Hz with shared
Total tick scheduling; the authority grants successive 25-tick ceilings, initially 25. Clients wait at their ceiling
using pause reason 1; the authority grants without waiting for client progress. Ordinary commands are stamped once at
authority Total+25. Delayed auction forms also add their announcement delay; immediate auction forms retain due=0.
Commit order and the deadline's preceding-commit count must agree. See `src/network/commands.rs`
(`Adapter::commit_authorized`, `Adapter::admit_deadline`, `Adapter::reach_ceiling`) and
`src/network/commands/auction.rs` (`Request::command_due`).

Future commits enter the actual Total-domain queue. Due-now commits dispatch at the current tick before its next queue
drain; strictly late commits first raise a local warning, then dispatch at retained Total after dismissal. There is no
rollback. See `src/network/commands.rs` (`Adapter::enqueue`, `Adapter::take_late_ready`) and `src/scheduler.rs`
(`advance`).

The retained 5 Hz maintenance callback handles startup and prepared-auction pause-reason-2 barriers. Every fifth active
maintenance pass retries the handshake against currently active humans; AI/departed players do not hold it. There is no
finite application barrier timeout; transport loss detection is separate. See `src/network/synchronization.rs`
(`Synchronization::enable`, `Synchronization::auction_prepared`, `Barrier::open`, `Barrier::pump`).

Every 200 Total ticks, peers capture additive summaries of people positions, road actors, active buildings, businesses
and players, plus modeled arithmetic control bits (nearest rounding, PC64 precision). Guests send to authority, which
compares only a matching local tick in its ten-sample ring and only mutually available components. These summaries omit
much state and are not cryptographic checksums or RNG-state comparisons. Missing retained ticks mean no comparison.
Differences record field/tick/values and queue individual blocking out-of-sync warning modals on the authority.
Dismissal permits continuation; no automatic repair, snapshot transfer or forced resynchronization occurs. See
`src/network/synchronization/sample.rs` (`capture`, `Samples::compare`, `Dialogs::next_request`) and
`src/bin/frontend/live_host.rs` (`Host::collect_synchronization_dialog`).

Headless diagnostics additionally hash normalized shared save-extension records at game-hour boundaries and compare peer
logs. Local camera/current-player/UI, inboxes, AI-only state/caches, planner RNG and in-flight command queues are
excluded or normalized. Auction construction can skip an hour's state capture. These diagnostics do not repair play. See
`src/bin/frontend/intro/connected_start.rs` (`shared_state_with`, `per_peer_players`, `per_peer_economy`) and
`src/bin/frontend/headless/connected.rs` (`report_hour`, `digest`, `compare_logs_with`).

## Resource limits and known gaps

Framing permits 16 output frames and 16 returned input frames, with at most 32 read/write calls per link per pump.
Reliable pending output adds a 64 MiB limit per link; exhaustion retires that link. Worker gameplay queues are 128 MiB
each and synchronization ingress 64 MiB, charged for retained objects/payloads. Overflow can fail the session. A poll
batches 64 inbox messages, with at most 16 batches per session pass. These bounds are not per-second rate limits. See
`src/network/stream.rs` (`Framing::read`, `Framing::enqueue`), `src/network/transport.rs` (`Link::queue`),
`src/network/lobby/worker/ingress.rs` (`Sender::send`) and `src/session/tick.rs` (`Session::poll_connected_commands`).

Command payloads are capped at 128 bytes; nested schemas impose exact lengths, indices, finite values and checked
deadline arithmetic. Map files are capped at 1 MiB with basename, regular-file, case-ambiguity and symlink checks.
Standby admission retains at most 64 incomplete handshakes and accepts 32 per pass. There is no general authenticated
anti-cheat or peer traffic quota; the warning dialog pending queue itself has no explicit cap. See
`src/network/codec.rs` (`validate`), `src/skirmish_maps.rs` (`basename`, `metadata`, `Download::write`),
`src/network/lobby/worker/migration/arrivals.rs` (`Arrivals::poll`) and `src/network/synchronization/sample.rs`
(`Samples::compare`).

- [#1267](https://github.com/justinehler/OpenMT2001/issues/1267): exact-due construction ownership timestamps can
  diverge across peers; comparison with the original scheduler phase remains required before choosing a change.

- [#190](https://github.com/justinehler/OpenMT2001/issues/190): browser/lobby presentation fidelity still needs
  qualification. Its old implementation description predates current LAN discovery and several merged UI fixes.

- [#311](https://github.com/justinehler/OpenMT2001/issues/311): the PC64 arithmetic audit remains open. Matching peers
  do not prove agreement with the original; broader differential qualification is tracked by
  [#362](https://github.com/justinehler/OpenMT2001/issues/362).

- Open macOS intermittent-test reports include [#1227](https://github.com/justinehler/OpenMT2001/issues/1227) (lobby
  actions), [#1179](https://github.com/justinehler/OpenMT2001/issues/1179) (promotion ack),
  [#1208](https://github.com/justinehler/OpenMT2001/issues/1208) (standby rejection) and
  [#1021](https://github.com/justinehler/OpenMT2001/issues/1021) (candidate loss). These reports do not establish
  current reproduction.

- Migration is bounded command-prefix recovery, not arbitrary reconnection, consensus under network partitions or state
  repair. Cross-platform long-run determinism and arbitrary hostile/public-network operation are not established by the
  source review supporting this document.

Tests present include `src/network/wire_robustness_tests.rs`
(`wire_robustness_all_prefixes_lengths_and_trailing_bytes`), `src/network/commands/bad_commands_tests.rs`
(`authority_drops_amounts_no_quote_gives_and_keeps_honest_ones`), and `src/network/synchronization/tests.rs`
(`mismatch_dialogs_are_ordered_individual_blocking_warnings`). Original-input soaks exist in
`src/bin/frontend/headless/connected.rs` (`in_process_connected_soak_stays_in_sync`, ignored by default) and
`tools/mp-soak`. These are test definitions, not fresh pass results. No build, runtime test or LAN soak was run for this
documentation change.

## Trying two instances and reporting bugs

Use two instances of the same build, each configured with its own legally owned matching game content and a distinct
writable profile (`--profile-dir`). Use separate writable content copies if exercising map replacement. Follow README
setup instructions first. On one machine, use loopback for direct connection; on two machines, use the host's reachable
private address. Permit the selected TCP host port and UDP 2311 on the private network; migration additionally needs
guest standby TCP listeners reachable by the other guests.

Open multiplayer, host a session named, for example, Harbor Evening, and choose scenario/map/difficulty. On the second
instance select its discovered session, or probe the host's direct IP (append `:2310` if entering a socket address).
Choose different characters and invented player names such as Mira and Rowan, ready the guest, then start from the host.
Check that both reach the city, see each other's construction/chat, and can finish or leave cleanly. GUI launch
shortcuts are `-host -sessionname "Harbor Evening" -port 2310` and `-join 127.0.0.1 -port 2310`; they route through
existing multiplayer pages, not unattended game start (`src/bin/frontend/multiplayer_launch.rs`, `Options::consume`).
Substitute the host's private IP for a two-machine test.

Report engine commit/build, OS/architecture on each peer, game-data version and language (descriptions only),
same/different content digest result, scenario/map identifier, roster/AI/difficulty, connection method/port, exact
actions and their order, expected/observed result, which peer left/promoted, and relevant engine log timestamps/Total
ticks. For out-of-sync reports include sender, sample tick, field and numeric local/remote values, or the first
differing shared tag from a headless comparison. Redact private addresses/paths and player/chat information. Do not
upload original files, extracted text/assets, original network captures, game screenshots or shared-state dumps
containing supplied game material.
