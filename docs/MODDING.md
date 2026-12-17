# Modding & Benchmark Toolkit

How to build and validate custom Skirmish `.lua` maps, install local HD PNG texture overrides, and benchmark simulation speed with `headless`.

All custom content lives inside your writable user data directory — your original game files are always left read-only.

---

## User Data Directory (`<user_data>`)

| Platform | Default path |
|----------|--------------|
| **Windows** | `%LOCALAPPDATA%\OpenMT2001` |
| **macOS** | `~/Library/Application Support/OpenMT2001` |
| **Linux** | `${XDG_DATA_HOME:-~/.local/share}/openmt2001` |

Pass `--profile-dir <PATH>` to override this for a single run.

---

## 1. Custom Skirmish `.lua` Maps

Drop `.lua` scripts into:

```text
<user_data>/maps/
```

They appear in the **Skirmish** map picker with a **`[Custom]`** tag alongside the game's built-in multiplayer maps.

### File Rules

- **Name:** Plain ASCII ending in `.lua` (case-insensitive), max 255 characters. No path separators (`/` or `\`), leading `.`, trailing space/dot, control chars, or `% : < > " | ? *`.
- **Reserved names:** No Windows device stems (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`) and not `intromap.lua`. Avoid case-only collisions like `arena.lua` and `Arena.lua`.
- **Limits:** Regular files only (no symlinks), max **1 MiB** (`1,048,576` bytes), max **256** maps per directory.
- **Format:** Plain UTF-8 Lua 4.0 text (precompiled `0x1b` chunks and NUL bytes are rejected). Scripts run inside a sandboxed Lua 4.0 VM with no filesystem, OS, or I/O libraries.

### Minimal Example

Skirmish maps are Lua 4.0 scripts that place starting buildings and businesses (or call `C_BuildRandomCity()`):

```lua
-- Replace placeholders with valid block, building, resident-class,
-- and business names from your installed game.
local b0 = AddBuilding("EXAMPLE_BLOCK", 0, 0, 2, 2, 3, "EXAMPLE_KIND", 0, "EXAMPLE_CLASS")
if b0 and b0 >= 0 then
    AddBusiness(b0, "EXAMPLE_BUSINESS")
end
```

Lua 4.0 notes:
- Use `function helper(...) ... end` or `local helper = function(...) ... end` (Lua 4.0 has no `local function` syntax).
- Don't override the match objective inside a map script; the engine verifies that the lobby's objective stays intact after map init.

### Multiplayer Map Matching

Connected players must have **byte-for-byte identical** copies of the selected map. Before a match starts, OpenMT2001 checks a **SHA-256 fingerprint** (plus the original additive map checksum) across all peers. Share the exact `.lua` file and verify everyone gets the same `sha256=` from `headless validate-map <file>`.

### Validating Maps (`headless validate-map`)

Build the headless binary (no GPU/window/audio dependencies):

```bash
cargo build --release --locked -p openmt-headless --bin headless
```

Static + syntax check (no game files needed):

```bash
./target/release/headless validate-map /path/to/my_map.lua
```

Full map init + deterministic simulation dry-run (default `625` ticks = 1 game hour; pass `--days 1` or `--ticks 15000` for a full day):

```bash
./target/release/headless validate-map /path/to/my_map.lua \
  --data-dir /path/to/your/game-data \
  --ticks 625
```

Validate an entire folder at once (exits `0` only if every `.lua` map passes):

```bash
./target/release/headless validate-map ~/.local/share/openmt2001/maps \
  --data-dir /path/to/your/game-data
```

Add `--json` for machine-readable output, or `--static-only` to skip saved-config auto-discovery.

```text
PASS cedar_test.lua mode=full size=184B sha256=e3b0c442... checksum=12345 blocks=2/52 buildings=3 businesses=2 residents=0 cash=10000 ticks=625 state=0123456789abcdef
```

Run `headless validate-map --help` for all options (`--objective`, `--seed`, `--days`, `--locale`, and explicit asset path flags).

---

## 2. HD Texture Overrides

OpenMT2001 can swap in local PNG textures at GPU upload time. Original CPU textures stay untouched, so overrides only affect visuals and never break gameplay or multiplayer sync.

### Layout & Rules

Put override PNGs in:

```text
<user_data>/texture-overrides/<sha256>.png
```

- Scanned once at startup (read-only); restart OpenMT2001 after adding or editing PNGs.
- `<sha256>` is the 64-character lowercase hex SHA-256 of:
  `width (u32 little-endian) || height (u32 little-endian) || decoded original RGBA bytes`.
- **Format:** 8-bit or 16-bit RGB/RGBA `.png` only (16-bit channels scale to 8-bit; RGB gets opaque alpha). Grayscale and indexed PNGs are skipped.
- **Scale:** Same positive integer factor on both axes (`1x`, `2x`, `3x`, `4x`, ...), within your GPU's max 2D texture size. Fractional scales, non-uniform aspect ratios, and downscales are rejected.
- Invalid overrides log one warning to `stderr` and fall back to the original texture.

### Exporting Keys & Local Upscaling (`openmt-texture-upscale`)

Export textures and generate `manifest.txt` (mapping each SHA-256 key to its source name) from your own game files:

```bash
# Dump 1x originals + manifest.txt for hand-painting
cargo run --locked --release --features texture-upscale --bin openmt-texture-upscale -- \
  --assets /path/to/assets \
  --scene-root /path/to/scene \
  --executable /path/to/mc.exe \
  --dump

# 2x MMPX pixel-art upscale (default)
cargo run --locked --release --features texture-upscale --bin openmt-texture-upscale -- \
  --assets /path/to/assets \
  --scene-root /path/to/scene \
  --executable /path/to/mc.exe \
  --scaler mmpx

# 2x or 4x Lanczos upscale
cargo run --locked --release --features texture-upscale --bin openmt-texture-upscale -- \
  --assets /path/to/assets \
  --scene-root /path/to/scene \
  --executable /path/to/mc.exe \
  --scaler lanczos --factor 2

# External local upscaler (no model weights are bundled or downloaded)
cargo run --locked --release --features texture-upscale --bin openmt-texture-upscale -- \
  --assets /path/to/assets \
  --scene-root /path/to/scene \
  --executable /path/to/mc.exe \
  --external 'my-upscaler {in} {out}' --factor 2
```

### Enabling Overrides

Both **`Preset::Original`** and **`Preset::Enhanced`** keep `texture_overrides = false` by default so the override directory isn't scanned until you turn it on:

| Preset | Default `texture_overrides` | Look |
|--------|-----------------------------|------|
| **`Original`** | `false` | Classic 2001 presentation (`stretch`, `msaa=1`, `anisotropy=1`, `ui_filter=original`). |
| **`Enhanced`** | `false` | Modern defaults (`widescreen`, `msaa=4`, `anisotropy=16`, `present_filter=sharp-bilinear`, `ui_filter=mmpx2x`). |

Turn overrides on in any of three ways:

1. **In-game (`F10` / `Cmd+,` / `Ctrl+,`):** Open **Engine Settings** → **Controls & Sim**, and toggle **Texture Overrides** to **On** (applies live).
2. **CLI (one run):**
   ```bash
   openmt2001 --preset enhanced --render texture_overrides=true
   ```
3. **Config file (`<user_data>/engine.ini` when using `--profile-dir` or explicit path flags):**
   ```ini
   preset = enhanced
   texture_overrides = true
   ```
   *(Editing any setting off a preset shows `Custom` while keeping the rest of the preset's values.)*

---

## 3. Simulation Benchmarks (`headless bench`)

Measure single-thread simulation speed and check bit-for-bit determinism across repeats (always use `--release`):

```bash
cargo build --release --locked -p openmt-headless --bin headless

# Default 1-day (15,000 ticks) benchmark on Skirmish net0
./target/release/headless bench --data-dir /path/to/your/game-data

# 3 repeats on Skirmish net1 (verifies identical state hashes)
./target/release/headless bench \
  --data-dir /path/to/your/game-data \
  --scenario net1 \
  --ticks 15000 \
  --repeats 3

# Campaign Scenario 3 (campaign1..campaign16, SCENARIO1..16, or sandbox)
./target/release/headless bench \
  --data-dir /path/to/your/game-data \
  --scenario campaign3 \
  --ticks 15000

# Benchmark a developed city from a v1.4 or V2 save
./target/release/headless bench \
  --data-dir /path/to/your/game-data \
  --scenario save:/path/to/city.sav \
  --ticks 15000 \
  --repeats 3
```

If you've already run desktop setup on this machine, you can omit `--data-dir` and `headless bench` will read your saved paths from `config.json`.

### Reading the Output

```text
OpenMT2001 Headless Simulation Benchmark
scenario=net0 ticks=15000 repeats=3 seed=0 difficulty=1 frame_ms=40 (assets loaded in 0.412s)
repeat 1/3: ticks=15000 wall=1.807s speed=8301.1 ticks/s (0.120 ms/tick, 332.0x real-time) state=0123456789abcdef
repeat 2/3: ticks=15000 wall=1.798s speed=8342.6 ticks/s (0.120 ms/tick, 333.7x real-time) state=0123456789abcdef
repeat 3/3: ticks=15000 wall=1.804s speed=8314.9 ticks/s (0.120 ms/tick, 332.6x real-time) state=0123456789abcdef
Summary: scenario=net0 repeats=3 total_wall=5.409s median_wall=1.804s throughput=8319.5 ticks/s (0.120 ms/tick, 332.8x real-time) state=0123456789abcdef deterministic=PASS
```

- **`wall`**: Simulation loop wall time only (asset loading is timed separately and reused across repeats).
- **`ticks/s` & `ms/tick`**: Raw headless simulation throughput.
- **`x real-time`**: Speed multiplier relative to `1x` gameplay (`25` ticks/s, `40 ms/tick`; `15,000` ticks = 1 game day = 10 minutes at `1x`).
- **`state`**: 64-bit SHA-256 world digest at the final tick. With `--repeats > 1`, any mismatch exits non-zero.
- Add `--json` for a single JSON summary line.

### Related Guides

- [PERFORMANCE.md](PERFORMANCE.md) — Rendering architecture and live GPU frame-timing counters (`OPENMT2001_PROFILE_PACE=1`).
- [DEDICATED-SERVER.md](DEDICATED-SERVER.md) — Running an always-on headless server with `headless server`.
