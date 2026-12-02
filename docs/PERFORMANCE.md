# Frame timing

Launch the native game with `OPENMT2001_PROFILE_PACE=1` in its environment,
for example `OPENMT2001_PROFILE_PACE=1 ./game` with your usual arguments.
Without the variable, timing hooks perform no clock reads, profiling allocations
or locking and produce no reports. Existing pacing diagnostics remain available
when enabled.

Every two seconds of drawing and at event-loop exit (including returned errors),
`FRAMECOST` prints to stderr over the last **240 completed frame intervals**,
or fewer during startup, across menu/city transitions. Each category is
**mean / p50 / p95 / p99 / max** in milliseconds, using nearest-rank percentiles.
`n` counts draw attempts; `fps` counts successful presents divided by the retained
frames' wall time. The final frame covers its elapsed portion; forced termination
cannot flush a report.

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
