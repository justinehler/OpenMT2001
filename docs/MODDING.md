# Modding & Benchmark Toolkit

This guide covers creating and validating custom Skirmish `.lua` maps, installing player-local HD texture overrides, and benchmarking deterministic simulation throughput with the headless toolkit.

> **Read-only original game files:** OpenMT2001 treats your legally obtained original game files as strictly read-only. Custom maps and texture overrides live inside your writable user data directory and never modify original game files.

---

## User Data Directory (`<user_data>`)

Engine-owned user data (custom maps, texture overrides, saves, and settings) lives in a per-user directory:

| Platform | Default `<user_data>` path |
|----------|----------------------------|
| **Windows** | `%LOCALAPPDATA%\OpenMT2001` |
| **macOS** | `~/Library/Application Support/OpenMT2001` |
| **Linux** | `${XDG_DATA_HOME:-~/.local/share}/openmt2001` |

You can override this location for any run with `--profile-dir <PATH>`.

---

## 1. Custom Skirmish `.lua` Maps

### Where to Place Custom Maps

Drop your `.lua` map scripts into:

```text
<user_data>/maps/
```

Custom maps in `<user_data>/maps/` appear in the **Skirmish** map picker tagged with **`[Custom]`** alongside the original game's built-in multiplayer maps.

### Filename, Size, and Format Rules

Every custom map file must satisfy the engine's safety and portability checks:

- **Extension & characters:** Plain ASCII filename ending in `.lua` (case-insensitive), up to **255** characters.
- **Disallowed characters:** No path separators (`/` or `\`), no leading `.`, no trailing space or dot, no control characters, and no special/wildcard characters (`%`, `:`, `<`, `>`, `"`, `|`, `?`, `*`).
- **Reserved names:** Cannot use Windows device stems (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`) and cannot be named `intromap.lua`.
- **No case collisions:** Avoid filenames in the same directory that differ only by letter case (for example `arena.lua` and `Arena.lua`).
- **Regular files only:** Symbolic links are rejected.
- **Bounded size:** At most **1 MiB** (`1,048,576` bytes).
- **Catalog cap:** At most **256** map entries in a single map directory.
- **Plain UTF-8 Lua 4.0 text:** Precompiled binary Lua chunks (starting with `0x1b`) and embedded NUL bytes are rejected. Scripts run inside a sandboxed Lua 4.0 VM with no filesystem, OS, or I/O libraries.

### Minimal Map Script Example

Skirmish maps are Lua 4.0 scripts that place starting buildings and businesses on the city's blocks (or invoke `C_BuildRandomCity()`):

```lua
-- Example custom Skirmish map (replace placeholders with valid block,
-- building, resident-class, and business names from your installed game).
local b0 = AddBuilding("EXAMPLE_BLOCK", 0, 0, 2, 2, 3, "EXAMPLE_KIND", 0, "EXAMPLE_CLASS")
if b0 and b0 >= 0 then
    AddBusiness(b0, "EXAMPLE_BUSINESS")
end
```

Notes for Lua 4.0 authors:
- Use `function helper(...) ... end` or `local helper = function(...) ... end` (Lua 4.0 does not have Lua 5's `local function` shorthand).
- Do not override the match objective inside a Skirmish map script; the engine verifies that the confirmed setup objective matches after map initialization.

### Multiplayer SHA-256 Matching

In connected multiplayer games, the host and every joining player must have **byte-for-byte identical** local copies of the selected map. Before a match starts, OpenMT2001 validates a **SHA-256 content fingerprint** (alongside the original additive map checksum) across all peers so simulations stay bit-for-bit synchronized.

To play a custom map with friends:
1. Share the exact `.lua` file with every player so they place it in their maps folder.
2. Run `headless validate-map <file>` and confirm everyone sees the same `sha256=` fingerprint.

### Validating Maps with `headless validate-map`

Build the lightweight headless binary (no GPU, window, or audio stack required):

```bash
cargo build --release --locked -p openmt-headless --bin headless
```

Validate a single map file without game data (filename safety, size, UTF-8, SHA-256, Lua 4.0 syntax, and sandboxed dry execution):

```bash
./target/release/headless validate-map /path/to/my_map.lua
```

Validate with your original game folder to run **full map initialization + a deterministic simulation dry-run** (defaults to `625` logic ticks = 1 game hour; pass `--days 1` or `--ticks 15000` for a full game day):

```bash
./target/release/headless validate-map /path/to/my_map.lua \
  --data-dir /path/to/your/game-data \
  --ticks 625
```

Validate an entire directory of custom maps in one pass (exits `0` if every `.lua` map passes, non-zero if any fails):

```bash
./target/release/headless validate-map ~/.local/share/openmt2001/maps \
  --data-dir /path/to/your/game-data
```

Add `--json` for machine-readable JSON lines (one per map), or `--static-only` to skip saved-config auto-discovery and run fast static checks only.

Example output:

```text
PASS cedar_test.lua mode=full size=184B sha256=e3b0c442... checksum=12345 blocks=2/52 buildings=3 businesses=2 residents=0 cash=10000 ticks=625 state=0123456789abcdef
```

Run `headless validate-map --help` to see all options (`--objective`, `--seed`, `--days`, `--locale`, and explicit asset path flags).

---

## 2. Custom HD Texture Overrides

OpenMT2001 supports player-local PNG replacements during GPU texture upload. Original CPU texture pixels remain untouched, so texture overrides affect only GPU presentation and never change gameplay or multiplayer determinism.

### Directory Layout

Place override PNGs in:

```text
<user_data>/texture-overrides/<sha256>.png
```

- The engine takes a **read-only snapshot** of this directory once at startup and never creates or modifies files in it.
- Restart OpenMT2001 after adding, editing, or removing override PNGs.
- Each filename must be `<sha256>.png`, where `<sha256>` is the exact **64-character lowercase hex SHA-256** of:
  `width (u32 little-endian) || height (u32 little-endian) || decoded original RGBA bytes`.
- Any file without a `.png` extension or a 64-character lowercase hex stem is ignored.

### Supported Image Formats & Dimension Rules

- **Format:** PNG (`.png`) only.
- **Color types:** **8-bit or 16-bit RGB or RGBA** (16-bit channels are reduced to 8-bit on load; RGB images receive opaque alpha `255`). Grayscale and palette/indexed PNGs are rejected.
- **Scaling:** Width and height must use the **same positive integer scale factor** relative to the original texture (`1x`, `2x`, `3x`, `4x`, etc.). Fractional scales (such as `1.5x`), non-uniform aspect changes, and downscaled images are rejected.
- **GPU limit:** Dimensions must not exceed your GPU's maximum 2D texture dimension.
- **Safe fallback:** Any invalid or corrupt override logs a single warning to `stderr` for that key and falls back cleanly to the original texture.

### Exporting Keys & Upscaling Locally (`openmt-texture-upscale`)

OpenMT2001 includes a local helper tool that reads only your own original game files, writes `<key>.png` overrides to `<user_data>/texture-overrides/`, and creates a tab-separated `manifest.txt` mapping each SHA-256 key to its source texture name:

```bash
# Export 1x originals + manifest.txt so you can edit or paint custom HD replacements
cargo run --release --bin openmt-texture-upscale -- \
  --assets /path/to/assets \
  --scene-root /path/to/scene \
  --executable /path/to/mc.exe \
  --dump

# Generate 2x MMPX pixel-art upscales (default scaler)
cargo run --release --bin openmt-texture-upscale -- \
  --assets /path/to/assets \
  --scene-root /path/to/scene \
  --executable /path/to/mc.exe \
  --scaler mmpx

# Generate 2x or 4x Lanczos upscales
cargo run --release --bin openmt-texture-upscale -- \
  --assets /path/to/assets \
  --scene-root /path/to/scene \
  --executable /path/to/mc.exe \
  --scaler lanczos --factor 2

# Or invoke your own local external upscaler (no models are shipped or downloaded)
cargo run --release --bin openmt-texture-upscale -- \
  --assets /path/to/assets \
  --scene-root /path/to/scene \
  --executable /path/to/mc.exe \
  --external 'my-upscaler {in} {out}' --factor 2
```

### Enabling `texture_overrides` (`Preset::Enhanced` vs `Preset::Original`)

Both **`Preset::Original`** and **`Preset::Enhanced`** default to `texture_overrides = false` so the engine never scans `<user_data>/texture-overrides/` until you explicitly opt in:

| Preset | Default `texture_overrides` | Behavior |
|--------|-----------------------------|----------|
| **`Preset::Original`** | `false` | Pure 2001 visual presentation (`stretch`, `msaa=1`, `anisotropy=1`, `ui_filter=original`). Never touches the override folder unless you enable `texture_overrides = true`. |
| **`Preset::Enhanced`** | `false` | Modern visual defaults (`widescreen`, `msaa=4`, `anisotropy=16`, `present_filter=sharp-bilinear`, `ui_filter=mmpx2x`). Pair with `texture_overrides = true` for HD textures alongside modern filtering and MSAA. |

You can enable texture overrides in any of three ways:

1. **In-game Engine Settings overlay (`F10`):** Press `F10`, toggle **Texture Overrides** to **ON**, and restart OpenMT2001 for the startup texture snapshot to take effect.
2. **Command-line override (single run):**
   ```bash
   openmt2001 --preset enhanced --render texture_overrides=true
   ```
3. **Configuration file (`<user_data>/engine.ini` when using `--profile-dir` or explicit path flags):**
   ```ini
   preset = enhanced
   texture_overrides = true
   ```
   (Changing any key away from a preset's defaults displays the preset as `Custom` while preserving all remaining settings from the base preset.)

---

## 3. Benchmarking Your Machine (`headless bench`)

Measure single-thread simulation throughput and verify bit-for-bit determinism across repeated runs using `headless bench`.

Always build with `--release` before benchmarking (debug builds are significantly slower):

```bash
cargo build --release --locked -p openmt-headless --bin headless
```

### Usage Examples

```bash
# Default 1-day (15,000 ticks) benchmark on Skirmish net0
./target/release/headless bench --data-dir /path/to/your/game-data

# 3 deterministic repeats on Skirmish net1 (checks identical state hash across repeats)
./target/release/headless bench \
  --data-dir /path/to/your/game-data \
  --scenario net1 \
  --ticks 15000 \
  --repeats 3

# Campaign Scenario 3 benchmark (campaign1..campaign16, SCENARIO1..16, or sandbox)
./target/release/headless bench \
  --data-dir /path/to/your/game-data \
  --scenario campaign3 \
  --ticks 15000

# Benchmark a developed city from an existing v1.4 or V2 save file
./target/release/headless bench \
  --data-dir /path/to/your/game-data \
  --scenario save:/path/to/city.sav \
  --ticks 15000 \
  --repeats 3
```

If you have already configured OpenMT2001 on this machine via the desktop launcher, `--data-dir` can be omitted and `headless bench` will auto-discover your saved paths from `config.json`.

### Reading Benchmark Output

Example output:

```text
OpenMT2001 Headless Simulation Benchmark
scenario=net0 ticks=15000 repeats=3 seed=0 difficulty=1 frame_ms=40 (assets loaded in 0.412s)
repeat 1/3: ticks=15000 wall=1.807s speed=8301.1 ticks/s (0.120 ms/tick, 332.0x real-time) state=0123456789abcdef
repeat 2/3: ticks=15000 wall=1.798s speed=8342.6 ticks/s (0.120 ms/tick, 333.7x real-time) state=0123456789abcdef
repeat 3/3: ticks=15000 wall=1.804s speed=8314.9 ticks/s (0.120 ms/tick, 332.6x real-time) state=0123456789abcdef
Summary: scenario=net0 repeats=3 total_wall=5.409s median_wall=1.804s throughput=8319.5 ticks/s (0.120 ms/tick, 332.8x real-time) state=0123456789abcdef deterministic=PASS
```

- **`wall`**: Elapsed wall-clock time for the simulation loop only (asset loading is timed separately and reused across repeats).
- **`ticks/s` & `ms/tick`**: Raw headless simulation throughput.
- **`x real-time`**: Equivalent maximum speed multiplier relative to standard `1x` gameplay (`25` logic ticks per second, or `40 ms/tick`; `15,000` ticks = 1 full 24-hour game day = 10 minutes at `1x`).
- **`state`**: Deterministic 64-bit (16-hex) SHA-256 digest of the simulation world at the final tick. With `--repeats > 1`, `headless bench` verifies every repeat produces the exact same `state` hash and exits non-zero if any divergence occurs.
- Pass `--json` to emit a single JSON summary line for automated tracking.

### Related Guides

- [PERFORMANCE.md](PERFORMANCE.md) — Rendering architecture and live GPU frame-timing diagnostics (`OPENMT2001_PROFILE_PACE=1`).
- [DEDICATED-SERVER.md](DEDICATED-SERVER.md) — Running an always-on headless multiplayer server with `headless server`.
