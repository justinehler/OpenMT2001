# Performance and frame timing

## Rendering and pacing architecture

Simulation runs on a dedicated worker thread while the main thread handles window events, scene sync, and `wgpu` rendering. Key optimizations:

- **Single city pass:** Draws the city once per frame rather than discarding an initial pass before overlays.
- **Split geometry & color vertex streams:** Static city geometry stays separate from vertex colors in a shared color buffer. Updates skip unchanged facades and upload only changed color runs in coalesced copies through a single staging buffer and queue submission.
- **GPU light-key table for per-tick relighting:** Lit static draws carry a per-vertex `u32` `light_key` (`0` = direct vertex color; `1..` = index into a deduplicated `LightKeyTable` storage buffer). Daylight ticks only update this compact table instead of rewriting vertex color streams across the whole city.
- **Retained city scene across 1 Hz refreshes:** If a 1-second refresh has no structural changes, the prepared scene, GPU buffers, and light table stay intact. When draws change, geometry/color fingerprints update only the diff. City textures stay cached between refreshes, and actors (residents, cars, transport) rebuild once per frame.
- **Static assembly caches:** When a building or business change forces a worker-side scene rebuild, invariant inputs (board layout, archive index, materials, scenery meshes, atlases, sky/star tables, static halos) stay cached by digest — only camera-, hour-, and city-state-dependent data rebuilds.
- **Batched HUD overlay passes:** All 2D UI overlays record into a single command encoder and queue submission per frame, and UI pixel-center shifts only update when a camera slot changes.
- **Decoupled 10 Hz controller handoff:** The worker posts its 10 Hz hover/controller tick without blocking on the UI thread, so modals and pauses don't stall simulation or build a backlog.

## Opt-in frame profiler (`OPENMT2001_PROFILE_PACE`)

Run with `OPENMT2001_PROFILE_PACE=1` (e.g. `OPENMT2001_PROFILE_PACE=1 ./game ...`). When unset, profiling hooks do zero clock reads, allocations, or locks.

Every 2 seconds of rendering — and on clean event-loop exit (for `FRAMECOST` and window summaries) — these lines print to stderr:

- **`FRAME` / `PRESENT`:** Draw-attempt rate (`CPU_attempts`, `draw_mean`, `draw_max`) and presentation/GPU completion timing.
- **`FRAMEDIST`:** Per-path (`city` / `intro/menu`) present count (`n`), draw count (`draw_n`), draw-time distribution (`mean`, `p50`, `p95`, `p99`), and present-to-present interval (`p50`, `p95`, `p99`, `max`).
- **`SUBMITS`:** Queue submissions per draw (`mean`, `p95`, `max`).
- **`PHASES`:** Mean / p95 / p99 (ms) for `host`, `scene`, `encode`, `submit`, `acquire`, and `present`, plus `host_n`.
- **`FRAMECOST`:** Rolling summary over the last **240 completed frame intervals** (mean / p50 / p95 / p99 / max in ms, nearest-rank percentiles). `n` is draw attempts; `fps` is successful presents over retained wall time. (Forced kills can't flush a final report.)
- **`TICKCOST`:** Per-tick wall time (ms) for each scene-update stage (`environment`, `daylight`, `trees`, `actors`, `normal`, `upload`, `cameras`), plus `draws_uploaded` and `vertices_uploaded`.
- **`BRIDGECOST`:** Worker-to-draw bridge traffic per 2-second window: `host.frame calls/s`, owed ms (`mean`, `max`), `logic_ticks/s`, worker round-trip `ops/s` and wait times (`wait_ms_per_op`, `wait_ms_max`), and draw-side `frames/s`, `answered_per_frame`, and `pump_ms_per_frame`.

### Category definitions

- **`scene`:** CPU work in `Intro::draw` (geometry, hourly lighting/material refreshes, uploads, worker replies).
- **`encode`:** Command recording for scene/UI, dynamic copies, MSAA resolve/FXAA, and surface blit.
- **`submit` / `acquire` / `present`:** Respective queue and surface calls. `acquire` and `present` reflect pacing and GPU backpressure — these are CPU wall times, **not isolated GPU execution or scanout times**.
- **`simulation`:** Worker `Host::frame` calls completed within each frame interval (runs concurrently, so don't add it to render-thread time).
- **`draw` / `frame` / `rest`:** `draw` is total `Intro::draw` time; `frame` is draw-start to next draw-start; `rest` is everything outside drawing (events, cursor, reporting, pacing/idle). Per sample, `scene + encode + submit + acquire + present + rest ≈ frame` (within clock resolution); independently sorted percentiles won't sum.
