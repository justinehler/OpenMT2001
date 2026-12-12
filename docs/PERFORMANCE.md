# Performance and frame timing

## Rendering and pacing architecture

The native frontend runs simulation on a dedicated worker thread while the main
thread handles window events, scene synchronization and `wgpu` rendering. Current
frame-time and refresh optimizations include:

- **Single city pass:** Each frame draws the city once rather than discarding an
  initial pass before drawing overlays.
- **Split geometry and colour vertex streams:** Retained city draws keep static
  geometry separate from vertex colours in a shared colour buffer. Updates write
  directly into mapped/staging memory, skip unchanged facade draws on reframe,
  and upload only draws whose colours actually moved in coalesced runs through a
  single staging buffer and queue submission.
- **CPU light-key lookup table for per-tick relighting:** Static lit city draws
  carry a per-vertex `u32` `light_key` attribute (`0` uses the direct vertex
  colour; `1..` indexes an append-only, deduplicated `LightKeyTable` uploaded to
  a read-only GPU storage buffer). Per-tick daylight changes recompute and sync
  only the compact table instead of rewriting per-vertex colour streams across
  static geometry, while direct vertex colours remain active for unkeyed draws
  and hover-tint overrides.
- **Retained city scene and GPU buffers across 1 Hz refreshes:** When a
  once-a-second city refresh has no structural scene changes, the engine keeps
  the prepared city scene, GPU vertex/colour buffers and light table intact
  instead of rebuilding them. When draws do differ, geometry and colour
  fingerprints let the renderer update only the changed draws. Developed-city
  textures are retained in cache between refreshes, and actor draws (residents,
  road vehicles and transport) rebuild once per frame rather than on both
  snapshot arrival and logic ticks.
- **Static assembly caches across rebuilds:** When building or business changes
  trigger a worker-side city scene rebuild, immutable inputs (board layout,
  archive index, building materials, scenery meshes, celestial/panel atlases,
  sky/star tables and static halo assets) are cached independently by their
  invariant inputs and byte digests; only camera-, hour- and city-state-dependent
  data is recomputed.
- **Batched HUD overlay passes and pixel-centre cache:** A frame's UI overlay
  passes are recorded into a single command encoder and submitted together
  instead of one queue submission per overlay, and the UI pixel-centre shift is
  written only when a draw's camera slot actually changes.
- **Decoupled 10 Hz controller handoff:** The simulation worker posts its 10 Hz
  hover/controller tick without waiting on the UI thread, so a busy, modal or
  paused UI neither stalls simulation ticks nor builds a backlog.

## Opt-in frame timing (`OPENMT2001_PROFILE_PACE`)

Launch the native game with `OPENMT2001_PROFILE_PACE=1` in its environment,
for example `OPENMT2001_PROFILE_PACE=1 ./game` with your usual arguments.
Without the variable, timing hooks perform no clock reads, profiling allocations
or locking and produce no reports.

Every two seconds of drawing (and at event-loop exit, including returned errors,
for `FRAMECOST` and the window reports), the following diagnostic lines print to
stderr:

- **`FRAME` / `PRESENT`:** Existing draw-attempt rate (`CPU_attempts`,
  `draw_mean`, `draw_max`) and presentation/GPU completion diagnostics.
- **`FRAMEDIST`:** Per-path (`city` or `intro/menu`) present count (`n`),
  draw count (`draw_n`), draw-time distribution (`mean`, `p50`, `p95`, `p99`),
  and present-to-present interval distribution (`p50`, `p95`, `p99`, `max`).
- **`SUBMITS`:** Queue submissions per draw (`mean`, `p95`, `max`).
- **`PHASES`:** Mean / p95 / p99 in milliseconds for `host`, `scene`, `encode`,
  `submit`, `acquire` and `present`, plus `host_n`.
- **`FRAMECOST`:** Rolling summary over the last **240 completed frame
  intervals** (or fewer during startup, across menu/city transitions). Each
  category prints **mean / p50 / p95 / p99 / max** in milliseconds using
  nearest-rank percentiles. `n` counts draw attempts; `fps` counts successful
  presents divided by the retained frames' wall time. The final frame covers its
  elapsed portion; forced termination cannot flush a report.
- **`TICKCOST`:** Per-tick wall time (in milliseconds) for each stage of the
  logic-tick scene update (`environment`, `daylight`, `trees`, `actors`,
  `normal`, `upload`, `cameras`), plus `draws_uploaded` and `vertices_uploaded`
  per tick.
- **`BRIDGECOST`:** Worker-to-draw camera/UI bridge traffic over each two-second
  window: `host.frame calls/s`, owed milliseconds (`mean` and `max`),
  `logic_ticks/s`, worker round-trip `ops/s` and wait times (`wait_ms_per_op`,
  `wait_ms_max`), and draw-side `frames/s`, `answered_per_frame` and
  `pump_ms_per_frame`.

### Category definitions

`scene` covers CPU preparation inside `Intro::draw`, including geometry, hourly
lighting/material refreshes, uploads and worker replies. `encode` covers command
recording/finish for scene/UI, dynamic copies, optional MSAA resolve/FXAA and
surface blit. `submit`, `acquire` and `present` measure their respective queue and
surface calls. Acquire/present can include pacing and GPU backpressure; these are
CPU wall timings, **not isolated GPU execution or scanout measurements**.

`simulation` sums worker `Host::frame` calls completed in each frame interval,
including due ticks; zero means no call completed. A call crossing a boundary is
assigned to the frame in which it finishes. Simulation runs concurrently: do not
add it to render-thread costs. `draw` is total `Intro::draw` time; `frame` spans
draw start to next draw start. `rest` is time outside drawing, including event
handling, cursor work, reporting and event-loop pacing/idle time. Scene + encode
+ submit + acquire + present + rest equals frame time per sample, subject to
clock resolution. Independently sorted category percentiles need not sum.
