//! Deterministic adversarial robustness and mutation-fuzz suite covering
//! every public file, archive, media, config, script, and wire-protocol parser
//! exposed by `openmt2001`.
//!
//! All seeds and mutations are 100% synthetic and driven by a fixed-seed PRNG
//! so runs are reproducible, self-contained, and fast across Linux, macOS, and
//! Windows CI runners.

use std::collections::HashMap;
use std::io::{self, Cursor, Read};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::time::Instant;

use openmt2001::archive::ArchiveIndex;
use openmt2001::build_file::{BuildFile, ModelQuery};
use openmt2001::building_geometry::RegisteredModel;
use openmt2001::business_open::Command as BusinessOpenCommand;
use openmt2001::camera::primary::Primary as PrimaryCamera;
use openmt2001::code_page::{code_page, windows_1252};
use openmt2001::construction::Command as ConstructionCommand;
use openmt2001::decimal_text::decimal2;
use openmt2001::demolition::Command as DemolitionCommand;
use openmt2001::executable::character_names::CharacterNameBindings;
use openmt2001::executable::identity::Controller;
use openmt2001::executable::model_references::{
    PeopleModelReferences, RoadModelReferences, TransportModelReferences,
};
use openmt2001::executable::raw_pe::RawPe;
use openmt2001::executable::registrations::decode_instruction;
use openmt2001::executable::release::Release;
use openmt2001::executable::schema::UserVa;
use openmt2001::executable::world::map_names::MapNames;
use openmt2001::executable::world::topology;
use openmt2001::flyby::Flyby;
use openmt2001::font::{Font, Layout as FontLayout};
use openmt2001::frontend_list::Layout as ListLayout;
use openmt2001::game_data::pack::{
    Availability, CODEC_NONE, Confidence, Detection, Identity as PackIdentity, Item as PackItem,
    Key as PackKey, Manifest as PackManifest, Method as PackMethod, PREFIX_LEN, Pack,
    Provenance as PackProvenance, Source as PackSource,
};
use openmt2001::installshield::{
    Cabinet, Limits as CabinetLimits, ReadSeek, Selection as CabinetSelection,
    Source as CabinetSource,
};
use openmt2001::iso9660::IsoImage;
use openmt2001::level_text::wrap_lines;
use openmt2001::lighting::SunColors;
use openmt2001::mesh::{
    CachedMesh, NormalPart, RegisteredPart, decode_position, generate_normals, model_definition,
};
use openmt2001::network::chat::Packet as ChatPacket;
use openmt2001::network::chat_ring::Ring as ChatRing;
use openmt2001::network::codec::{Decoder as WireDecoder, MAX_FRAME, decode as decode_wire};
use openmt2001::network::commands::{Commit as WireCommit, Request as WireRequest};
use openmt2001::network::lobby::{
    Request as LobbyRequest, Settings as LobbySettings, Slot as LobbySlot,
    Snapshot as LobbySnapshot,
};
use openmt2001::network::map_transfer::Chunk as MapChunk;
use openmt2001::network::synchronization::Sample as SyncSample;
use openmt2001::network::{Content, Frame, Message, Row, RowKind, SLOTS, Start, Transfer};
use openmt2001::packed_language::PackedLanguage;
use openmt2001::patch::{Limits as PatchLimits, Patch};
use openmt2001::pcm_audio::mono16;
use openmt2001::pe::PeImage;
use openmt2001::pending_world::State as PendingWorldState;
use openmt2001::player_config::Config as PlayerConfig;
use openmt2001::player_history::State as PlayerHistoryState;
use openmt2001::pulse_lights::PulseLights as PulseLightsState;
use openmt2001::resident::{DailyObjectives, PreferenceGroups, Timetables, Welfare};
use openmt2001::save::{SaveFile, demolition as save_demolition, extension, read_level_metadata};
use openmt2001::scenario_objective::State as ScenarioObjectiveState;
use openmt2001::scene::parse_static_map;
use openmt2001::skirmish_maps::{MapIdentity, Selection as SkirmishSelection, check_name};
use openmt2001::texture::{Texture, TextureSet, loader_flags, loader_pixels, write_atlas_region};
use openmt2001::traffic::RouteGeometry;
use openmt2001::traffic::road::routes::RoadRoutes;
use openmt2001::ui_mesh::{parent_bounds, regions};
use openmt2001::water::Daylight;
use sha2::{Digest, Sha256};

// ---------------------------------------------------------------------------
// Deterministic SplitMix64 PRNG and mutation harness
// ---------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_u8(&mut self) -> u8 {
        (self.next_u64() >> 56) as u8
    }

    fn range(&mut self, upper: usize) -> usize {
        if upper == 0 {
            0
        } else {
            (self.next_u64() as usize) % upper
        }
    }

    fn fill_bytes(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let word = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
    }

    fn random_vec(&mut self, len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len];
        self.fill_bytes(&mut buf);
        buf
    }
}

/// Boundary 32-bit integers designed to trigger signedness bugs, wrapping
/// arithmetic, and runaway allocation requests.
const INTERESTING_U32S: [u32; 18] = [
    0,
    1,
    2,
    4,
    0x7fff,
    0x8000,
    0xffff,
    0x0001_0000,
    0x0100_0000,
    0x4000_0000,
    0x7fff_fffe,
    0x7fff_ffff,
    0x8000_0000,
    0x8000_0001,
    0xffff_ffd4, // u32::MAX - 43 (WAV header + length overflow boundary on 32-bit)
    0xffff_fff0,
    0xffff_fffe,
    u32::MAX,
];

/// Edge-case IEEE-754 single-precision float bit patterns.
const INTERESTING_F32_BITS: [u32; 12] = [
    0x0000_0000, // +0.0
    0x8000_0000, // -0.0
    0x0000_0001, // smallest positive subnormal
    0x007f_ffff, // largest positive subnormal
    0x8000_0001, // negative subnormal
    0x7f7f_ffff, // f32::MAX
    0xff7f_ffff, // f32::MIN
    0x7f80_0000, // +Inf
    0xff80_0000, // -Inf
    0x7fc0_0000, // quiet NaN
    0x7f80_0001, // signaling NaN
    0xffc0_0001, // negative NaN
];

const INVALID_UTF8_SNIPPETS: &[&[u8]] = &[
    b"\x80",
    b"\xff",
    b"\xc0\xaf",
    b"\xe0\x80\xaf",
    b"\xed\xa0\x80",
    b"\xf4\x90\x80\x80",
    b"valid\x00with\x00nuls\xff",
    b"../etc/passwd\x00",
    b"..\\..\\Windows\\System32\x00",
    b"CON\x00",
    b"NUL\x00",
    b"COM1\x00",
];

/// Build a deterministic baseline corpus of generic adversarial buffers:
/// empty, 1..=64 byte truncations, huge length prefixes, float edge patterns,
/// invalid UTF-8, and random payloads.
fn generic_binary_corpus(rng: &mut Rng) -> Vec<Vec<u8>> {
    let mut cases = Vec::with_capacity(220);
    cases.push(Vec::new());

    // 1..=64 byte buffers of zeros, 0xff, and pseudorandom data.
    for len in 1..=64 {
        if len <= 16 || len % 8 == 0 {
            cases.push(vec![0u8; len]);
            cases.push(vec![0xffu8; len]);
        }
        cases.push(rng.random_vec(len));
    }

    // Buffers filled with repeated interesting u32 / float bit patterns.
    for &word in INTERESTING_U32S.iter().chain(INTERESTING_F32_BITS.iter()) {
        let mut buf = Vec::with_capacity(128);
        for _ in 0..32 {
            buf.extend_from_slice(&word.to_le_bytes());
        }
        cases.push(buf);
    }

    // Invalid UTF-8 & traversal snippets padded and unpadded.
    for &snippet in INVALID_UTF8_SNIPPETS {
        cases.push(snippet.to_vec());
        let mut padded = vec![0u8; 64];
        let copy = snippet.len().min(padded.len());
        padded[..copy].copy_from_slice(&snippet[..copy]);
        cases.push(padded);
    }

    // Larger random buffers up to 2 KiB.
    for len in [96, 128, 164, 196, 256, 344, 512, 1024, 2048] {
        cases.push(rng.random_vec(len));
    }
    cases
}

/// Deterministically mutate a valid seed buffer:
/// - prefix truncations (every byte up to 64, plus proportional cuts),
/// - bit flips,
/// - boundary u32/f32 overwrites at 4-byte offsets,
/// - havoc byte splices, insertions, deletions, and trailing-byte appends.
fn mutate_seed(seed: &[u8], rng: &mut Rng, havoc_rounds: usize) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if seed.is_empty() {
        return out;
    }

    // Truncations: 0..min(seed.len(), 64) + tail cuts.
    let prefix_limit = seed.len().min(64);
    for cut in 0..prefix_limit {
        if cut <= 16 || cut % 4 == 0 || cut + 1 == prefix_limit {
            out.push(seed[..cut].to_vec());
        }
    }
    if seed.len() > 64 {
        for frac in [1, 2, 3, 7] {
            let cut = (seed.len() * frac) / 8;
            out.push(seed[..cut].to_vec());
        }
        out.push(seed[..seed.len() - 1].to_vec());
    }

    // Trailing garbage.
    let mut with_tail = seed.to_vec();
    with_tail.extend_from_slice(&[0xde, 0xad, 0xbe, 0xef]);
    out.push(with_tail);

    // Targeted boundary u32 / f32 overwrites across header & body words.
    let word_slots = (seed.len() / 4).min(48);
    for slot in 0..word_slots {
        let offset = slot * 4;
        let pick_u32 =
            INTERESTING_U32S[(slot + rng.range(INTERESTING_U32S.len())) % INTERESTING_U32S.len()];
        let mut buf = seed.to_vec();
        buf[offset..offset + 4].copy_from_slice(&pick_u32.to_le_bytes());
        out.push(buf);

        let pick_f32 = INTERESTING_F32_BITS
            [(slot + rng.range(INTERESTING_F32_BITS.len())) % INTERESTING_F32_BITS.len()];
        let mut fbuf = seed.to_vec();
        fbuf[offset..offset + 4].copy_from_slice(&pick_f32.to_le_bytes());
        out.push(fbuf);
    }

    // Havoc rounds (bit flips, chunk overwrites, deletions, insertions).
    for _ in 0..havoc_rounds {
        let mut buf = seed.to_vec();
        let ops = 1 + rng.range(4);
        for _ in 0..ops {
            if buf.is_empty() {
                buf.push(rng.next_u8());
                continue;
            }
            match rng.range(6) {
                0 => {
                    // Single bit flip.
                    let idx = rng.range(buf.len());
                    buf[idx] ^= 1u8 << (rng.range(8));
                }
                1 => {
                    // Overwrite 4 bytes with interesting u32.
                    if buf.len() >= 4 {
                        let idx = rng.range(buf.len() - 3);
                        let v = INTERESTING_U32S[rng.range(INTERESTING_U32S.len())];
                        buf[idx..idx + 4].copy_from_slice(&v.to_le_bytes());
                    }
                }
                2 => {
                    // Overwrite 4 bytes with interesting f32 bits.
                    if buf.len() >= 4 {
                        let idx = rng.range(buf.len() - 3);
                        let v = INTERESTING_F32_BITS[rng.range(INTERESTING_F32_BITS.len())];
                        buf[idx..idx + 4].copy_from_slice(&v.to_le_bytes());
                    }
                }
                3 => {
                    // Inject invalid UTF-8 / NUL snippet.
                    let snip = INVALID_UTF8_SNIPPETS[rng.range(INVALID_UTF8_SNIPPETS.len())];
                    let idx = rng.range(buf.len());
                    let take = snip.len().min(buf.len() - idx);
                    buf[idx..idx + take].copy_from_slice(&snip[..take]);
                }
                4 => {
                    // Delete small slice.
                    let start = rng.range(buf.len());
                    let del = (1 + rng.range(16)).min(buf.len() - start);
                    buf.drain(start..start + del);
                }
                _ => {
                    // Insert small random burst (bounded to keep buffers fast).
                    if buf.len() < 8192 {
                        let start = rng.range(buf.len() + 1);
                        let ins_len = 1 + rng.range(16);
                        let ins = rng.random_vec(ins_len);
                        buf.splice(start..start, ins);
                    }
                }
            }
        }
        out.push(buf);
    }

    out
}

/// Deterministic adversarial text corpus for string-based parsers.
fn generic_text_corpus(rng: &mut Rng) -> Vec<String> {
    let mut texts = vec![
        String::new(),
        " ".into(),
        "\n\r\n\t".into(),
        "\0".into(),
        "a\0b\0c".into(),
        "-- comment only\n// slash comment\n".into(),
        "\"\"\"\"\"\"\"\"".into(),
        "\\".repeat(256),
        "(".repeat(256) + &")".repeat(256),
        "[".repeat(256) + &"]".repeat(256),
        "{".repeat(128) + &"}".repeat(128),
        "{\"a\":".repeat(128) + "1" + &"}".repeat(128),
        "NaN Infinity -Infinity 1e309 -1e309 0.0 -0.0 999999999999999999999".into(),
        "../../../etc/passwd\n..\\..\\windows\\system32\nCON\nNUL\n".into(),
        "\u{feff}BOM\u{202e}bidi\u{0000}nul\u{1f600}emoji\u{20ac}euro".into(),
        "x".repeat(4096),
    ];

    let alphabet = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 \t\r\n\"'\\()[]{},;:=+-*/._-/<>\x00";
    for len in [1, 2, 7, 16, 64, 192, 512] {
        let mut s = String::with_capacity(len);
        for _ in 0..len {
            s.push(alphabet[rng.range(alphabet.len())] as char);
        }
        texts.push(s);
    }
    texts
}

// ---------------------------------------------------------------------------
// Synthetic valid seed builders (100% self-contained, zero game assets)
// ---------------------------------------------------------------------------

fn seed_save_file() -> Vec<u8> {
    let mut out = Vec::new();
    let push_section = |out: &mut Vec<u8>, tag: u32, payload: &[u8]| {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
    };
    // Level metadata (tag 0x2000, 16 bytes)
    let mut meta = [0u8; 16];
    meta[0..4].copy_from_slice(&100_000u32.to_le_bytes());
    meta[4..8].copy_from_slice(&1930u32.to_le_bytes());
    meta[8..12].copy_from_slice(&50_000u32.to_le_bytes());
    meta[12..16].copy_from_slice(&1u32.to_le_bytes());
    push_section(&mut out, 0x2000, &meta);
    // Clock calendar (0x200, 20 bytes) and timing (0x400, 24 bytes)
    push_section(&mut out, 0x200, &[0u8; 20]);
    push_section(&mut out, 0x400, &[0u8; 24]);
    // Session option word (0x400000, 4 bytes)
    push_section(&mut out, 0x400000, &0u32.to_le_bytes());
    // Scenario objective (0x10000, 60 bytes)
    push_section(&mut out, 0x10000, &[0u8; 60]);
    // Two cameras (0x100 and 0x100000, 196 bytes each)
    let cam = *PrimaryCamera::flyby([[0., 10., 0.], [0., 0., 10.]])
        .unwrap()
        .raw();
    push_section(&mut out, 0x100, &cam);
    push_section(&mut out, 0x100000, &cam);
    // Player pair (0x80000 metadata 0x30 + 0x40 player 0x1b8)
    push_section(&mut out, 0x80000, &[0u8; 0x30]);
    push_section(&mut out, 0x40, &[0u8; 0x1b8]);
    // Scheduled record (0x4000, kind 1, 24 bytes)
    let mut sched = [0u8; 24];
    sched[0..4].copy_from_slice(&1u32.to_le_bytes());
    push_section(&mut out, 0x4000, &sched);
    // V2 extension record with magic "OMT2SAVE", version 1, record tag 1 len 4.
    let mut ext = Vec::new();
    ext.extend_from_slice(b"OMT2SAVE");
    ext.extend_from_slice(&1u32.to_le_bytes());
    ext.extend_from_slice(&1u32.to_le_bytes());
    ext.extend_from_slice(&4u32.to_le_bytes());
    ext.extend_from_slice(&[1, 2, 3, 4]);
    push_section(&mut out, extension::TAG, &ext);
    // Terminator: tag = u32::MAX, padding = 0
    out.extend_from_slice(&u32::MAX.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

fn seed_archive_dir() -> (Vec<u8>, u64) {
    let mut dir = vec![0u8; 32 + 308];
    dir[0..4].copy_from_slice(&3u32.to_le_bytes()); // version = 3
    dir[4..8].copy_from_slice(&1u32.to_le_bytes()); // count = 1
    let path = b"synthetic/mesh0.tm";
    dir[32..32 + path.len()].copy_from_slice(path);
    // metadata[1] = offset (16), metadata[2] = length (64)
    dir[32 + 256 + 4..32 + 256 + 8].copy_from_slice(&16u32.to_le_bytes());
    dir[32 + 256 + 8..32 + 256 + 12].copy_from_slice(&64u32.to_le_bytes());
    (dir, 1024)
}

fn seed_cached_mesh(packed: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 164];
    let verts: u16 = 3;
    let parts: u16 = 1;
    let frames: u16 = 3;
    let name = b"tex0\0";
    buf[0..2].copy_from_slice(&verts.to_le_bytes());
    buf[2..4].copy_from_slice(&parts.to_le_bytes());
    buf[4..6].copy_from_slice(&frames.to_le_bytes());
    buf[6..8].copy_from_slice(&(name.len() as u16).to_le_bytes());
    buf[8..12].copy_from_slice(&1u32.to_le_bytes()); // 1 opaque_records_35 (UI region)
    buf[12..16].copy_from_slice(&0u32.to_le_bytes());
    let flags: u32 = if packed { 0x10 } else { 0 };
    buf[16..20].copy_from_slice(&flags.to_le_bytes());
    if packed {
        for axis in 0..3 {
            buf[24 + axis * 4..28 + axis * 4].copy_from_slice(&1.0f32.to_le_bytes());
            buf[36 + axis * 4..40 + axis * 4].copy_from_slice(&0.0f32.to_le_bytes());
        }
        buf.extend(std::iter::repeat_n(
            0u8,
            usize::from(verts) * usize::from(frames) * 4,
        ));
    } else {
        for _ in 0..frames {
            for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
                for c in v {
                    buf.extend_from_slice(&c.to_le_bytes());
                }
            }
        }
    }
    // UVs (verts * 8) and normals (verts * 12)
    buf.extend(std::iter::repeat_n(0u8, usize::from(verts) * 8));
    buf.extend(std::iter::repeat_n(0u8, usize::from(verts) * 12));
    // 1 opaque_records_35 naming "BTN" -> part 0
    let mut rec35 = [0u8; 35];
    rec35[..3].copy_from_slice(b"BTN");
    rec35[33] = 0;
    buf.extend_from_slice(&rec35);
    // 1 part header (20 bytes): count=3 at +6, first_vertex=0 at +12, last_vertex=2 at +16
    let mut part = [0u8; 20];
    part[6..8].copy_from_slice(&3u16.to_le_bytes());
    part[12..16].copy_from_slice(&0u32.to_le_bytes());
    part[16..20].copy_from_slice(&2u32.to_le_bytes());
    buf.extend_from_slice(&part);
    // Index table: u32 count=3, then u16 [0, 1, 2]
    buf.extend_from_slice(&3u32.to_le_bytes());
    for i in [0u16, 1, 2] {
        buf.extend_from_slice(&i.to_le_bytes());
    }
    // Texture names
    buf.extend_from_slice(name);
    buf
}

fn seed_build_file() -> Vec<u8> {
    // 100-byte header + 1 point (8) + 1 point_attr (1) + 1 polygon (4)
    // + 1 attr_range (4) + 1 layer (32) + 1 model (28) + 1 detail (32) = 209 bytes
    let mut buf = vec![0u8; 209];
    let put = |buf: &mut [u8], word: usize, val: u32| {
        buf[word * 4..word * 4 + 4].copy_from_slice(&val.to_le_bytes());
    };
    put(&mut buf, 0, 0x4c6d4266); // magic "fBmL"
    put(&mut buf, 1, 9); // version 9
    put(&mut buf, 2, 209); // total length
    put(&mut buf, 11, 1);
    put(&mut buf, 12, 100); // points @ 100 (8 bytes)
    put(&mut buf, 13, 1);
    put(&mut buf, 14, 108); // point_attributes @ 108 (1 byte)
    put(&mut buf, 15, 1);
    put(&mut buf, 16, 109); // polygons @ 109 (4 bytes)
    put(&mut buf, 17, 1);
    put(&mut buf, 18, 113); // attribute_ranges @ 113 (4 bytes)
    put(&mut buf, 19, 1);
    put(&mut buf, 20, 117); // layers @ 117 (32 bytes)
    put(&mut buf, 21, 1);
    put(&mut buf, 22, 149); // models @ 149 (28 bytes)
    put(&mut buf, 23, 1);
    put(&mut buf, 24, 177); // details @ 177 (32 bytes)
    // Polygon 0: 1 point starting at index 0 -> (1 << 24) | 0
    buf[109..113].copy_from_slice(&(1u32 << 24).to_le_bytes());
    // Attribute range 0: start 0
    buf[113..117].copy_from_slice(&0u32.to_le_bytes());
    // Layer 0: polygon=0, attr=0, thickness=1.0, repeat_weight=2
    buf[117 + 12..117 + 16].copy_from_slice(&1.0f32.to_le_bytes());
    buf[117 + 18] = 2;
    // Model 0: first_layer=0, layer_count=1, first_detail=0, detail_count=1, w=1, d=1, cat=1, qual=1, h=1, place=1
    buf[149 + 4..149 + 8].copy_from_slice(&1u32.to_le_bytes());
    buf[149 + 12..149 + 16].copy_from_slice(&1u32.to_le_bytes());
    buf[149 + 21] = 1;
    buf[149 + 22] = 1;
    buf[149 + 24] = 1;
    buf[149 + 25] = 1;
    buf[149 + 26] = 1;
    buf[149 + 27] = 1;
    buf
}

fn seed_texture(count: u32, width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&count.to_le_bytes());
    for _ in 0..count {
        let mut header = [0u32; 14];
        header[1] = width;
        header[2] = height;
        header[3] = (width as f32).to_bits();
        header[4] = (height as f32).to_bits();
        for w in header {
            out.extend_from_slice(&w.to_le_bytes());
        }
        for p in 0..(width * height) {
            out.extend_from_slice(&[(p as u8).wrapping_mul(17), 128, 64, 255]);
        }
    }
    out
}

fn seed_font(glyphs: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 4 + glyphs as usize * 44];
    buf[0..4].copy_from_slice(&glyphs.to_le_bytes());
    for g in 0..glyphs as usize {
        let base = 4 + g * 44;
        buf[base + 32..base + 36].copy_from_slice(&8i32.to_le_bytes());
        buf[base + 36..base + 40].copy_from_slice(&12i32.to_le_bytes());
    }
    buf
}

fn seed_flyby() -> Vec<u8> {
    let frames = 2usize;
    let mut bytes = vec![0u8; 16 + frames * 48 + 52];
    bytes[0..4].copy_from_slice(&0x10000u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&0x47u32.to_le_bytes());
    bytes[8..10].copy_from_slice(&4u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&1u16.to_le_bytes());
    bytes[12..14].copy_from_slice(&(frames as u16).to_le_bytes());
    let end = 16 + frames * 48;
    bytes[end + 32..end + 40].copy_from_slice(&[0, 0, 0, 0, 0, 0, 6, 0]);
    bytes[end + 40..].copy_from_slice(&[2, 0, 0, 0, 1, 0, 1, 0, 3, 0, 2, 0]);
    bytes
}

fn seed_suncols_tga() -> Vec<u8> {
    // 384 x 177 x 4 RGBA TGA with sunrise/sunset markers at row (height - 97).
    let width = 384usize;
    let height = 177usize;
    let mut buf = vec![0u8; 18 + width * height * 4];
    buf[0..3].copy_from_slice(&[0, 0, 2]);
    buf[12..14].copy_from_slice(&(width as u16).to_le_bytes());
    buf[14..16].copy_from_slice(&(height as u16).to_le_bytes());
    buf[16] = 32;
    buf[17] = 8;
    let marker_row = 18 + (height - 97) * width * 4;
    buf[marker_row + 10 * 4] = 64; // sunrise marker (61..68)
    buf[marker_row + 200 * 4] = 192; // sunset marker (189..196)
    buf
}

fn seed_wav_mono16(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&22_050u32.to_le_bytes());
    buf.extend_from_slice(&(22_050u32 * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    buf
}

fn seed_pe32_with_relocs() -> Vec<u8> {
    // Minimal valid PE32 image with 1 section (.text + reloc block) and data directories.
    let mut buf = vec![0u8; 0x400];
    buf[0..2].copy_from_slice(b"MZ");
    let pe_off: usize = 0x80;
    buf[0x3c..0x40].copy_from_slice(&(pe_off as u32).to_le_bytes());
    buf[pe_off..pe_off + 4].copy_from_slice(b"PE\0\0");
    buf[pe_off + 4..pe_off + 6].copy_from_slice(&0x14cu16.to_le_bytes()); // x86
    buf[pe_off + 6..pe_off + 8].copy_from_slice(&1u16.to_le_bytes()); // 1 section
    let opt_size: u16 = 0xe0;
    buf[pe_off + 20..pe_off + 22].copy_from_slice(&opt_size.to_le_bytes());
    let opt = pe_off + 24;
    buf[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes()); // PE32
    buf[opt + 28..opt + 32].copy_from_slice(&0x0040_0000u32.to_le_bytes()); // ImageBase
    buf[opt + 92..opt + 96].copy_from_slice(&16u32.to_le_bytes()); // NumberOfRvaAndSizes
    // Base relocation directory (index 5): RVA = 0x1080, size = 12
    buf[opt + 96 + 5 * 8..opt + 100 + 5 * 8].copy_from_slice(&0x1080u32.to_le_bytes());
    buf[opt + 100 + 5 * 8..opt + 104 + 5 * 8].copy_from_slice(&12u32.to_le_bytes());
    // Section 0 at opt + opt_size
    let sec = opt + usize::from(opt_size);
    buf[sec..sec + 5].copy_from_slice(b".text");
    buf[sec + 8..sec + 12].copy_from_slice(&0x200u32.to_le_bytes()); // VirtualSize
    buf[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes()); // RVA
    buf[sec + 16..sec + 20].copy_from_slice(&0x200u32.to_le_bytes()); // SizeOfRawData
    buf[sec + 20..sec + 24].copy_from_slice(&0x200u32.to_le_bytes()); // PointerToRawData
    // Relocation block at file offset 0x280 (RVA 0x1080): page 0x1000, size 12, entries [HIGHLOW+0, ABS+0]
    let rel = 0x280;
    buf[rel..rel + 4].copy_from_slice(&0x1000u32.to_le_bytes());
    buf[rel + 4..rel + 8].copy_from_slice(&12u32.to_le_bytes());
    buf[rel + 8..rel + 10].copy_from_slice(&0x3000u16.to_le_bytes());
    buf[rel + 10..rel + 12].copy_from_slice(&0x0000u16.to_le_bytes());
    buf
}

fn seed_iso9660() -> Vec<u8> {
    const SECTOR: usize = 2048;
    let total_sectors = 20usize;
    let mut img = vec![0u8; total_sectors * SECTOR];

    let put_both_u16 = |dst: &mut [u8], v: u16| {
        dst[0..2].copy_from_slice(&v.to_le_bytes());
        dst[2..4].copy_from_slice(&v.to_be_bytes());
    };
    let put_both_u32 = |dst: &mut [u8], v: u32| {
        dst[0..4].copy_from_slice(&v.to_le_bytes());
        dst[4..8].copy_from_slice(&v.to_be_bytes());
    };

    // Primary volume descriptor at sector 16
    let pvd = &mut img[16 * SECTOR..17 * SECTOR];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    put_both_u32(&mut pvd[80..88], total_sectors as u32);
    put_both_u16(&mut pvd[120..124], 1);
    put_both_u16(&mut pvd[124..128], 1);
    put_both_u16(&mut pvd[128..132], SECTOR as u16);
    // Root directory record at offset 156 (34 bytes), pointing to sector 18, len 2048
    pvd[156] = 34;
    put_both_u32(&mut pvd[156 + 2..156 + 10], 18);
    put_both_u32(&mut pvd[156 + 10..156 + 18], SECTOR as u32);
    pvd[156 + 25] = 2; // directory
    put_both_u16(&mut pvd[156 + 28..156 + 32], 1);
    pvd[156 + 32] = 1;
    pvd[156 + 33] = 0;

    // Terminator volume descriptor at sector 17
    let term = &mut img[17 * SECTOR..18 * SECTOR];
    term[0] = 255;
    term[1..6].copy_from_slice(b"CD001");
    term[6] = 1;

    // Root directory sector at sector 18: self, parent, and one file "HELLO.TXT;1" at sector 19
    let dir = &mut img[18 * SECTOR..19 * SECTOR];
    let mut at = 0usize;
    for id in [0u8, 1u8] {
        dir[at] = 34;
        put_both_u32(&mut dir[at + 2..at + 10], 18);
        put_both_u32(&mut dir[at + 10..at + 18], SECTOR as u32);
        dir[at + 25] = 2;
        put_both_u16(&mut dir[at + 28..at + 32], 1);
        dir[at + 32] = 1;
        dir[at + 33] = id;
        at += 34;
    }
    let name = b"HELLO.TXT;1";
    let rec_len = 33 + name.len() + usize::from(name.len().is_multiple_of(2));
    dir[at] = rec_len as u8;
    put_both_u32(&mut dir[at + 2..at + 10], 19);
    put_both_u32(&mut dir[at + 10..at + 18], 5);
    dir[at + 25] = 0;
    put_both_u16(&mut dir[at + 28..at + 32], 1);
    dir[at + 32] = name.len() as u8;
    dir[at + 33..at + 33 + name.len()].copy_from_slice(name);

    img[19 * SECTOR..19 * SECTOR + 5].copy_from_slice(b"hello");
    img
}

fn seed_iso9660_joliet() -> Vec<u8> {
    const SECTOR: usize = 2048;
    let total_sectors = 21usize;
    let mut img = vec![0u8; total_sectors * SECTOR];

    let put_both_u16 = |dst: &mut [u8], v: u16| {
        dst[0..2].copy_from_slice(&v.to_le_bytes());
        dst[2..4].copy_from_slice(&v.to_be_bytes());
    };
    let put_both_u32 = |dst: &mut [u8], v: u32| {
        dst[0..4].copy_from_slice(&v.to_le_bytes());
        dst[4..8].copy_from_slice(&v.to_be_bytes());
    };

    // Sector 16: primary volume descriptor
    let pvd = &mut img[16 * SECTOR..17 * SECTOR];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    put_both_u32(&mut pvd[80..88], total_sectors as u32);
    put_both_u16(&mut pvd[120..124], 1);
    put_both_u16(&mut pvd[124..128], 1);
    put_both_u16(&mut pvd[128..132], SECTOR as u16);
    pvd[156] = 34;
    put_both_u32(&mut pvd[156 + 2..156 + 10], 19);
    put_both_u32(&mut pvd[156 + 10..156 + 18], SECTOR as u32);
    pvd[156 + 25] = 2;
    put_both_u16(&mut pvd[156 + 28..156 + 32], 1);
    pvd[156 + 32] = 1;
    pvd[156 + 33] = 0;

    // Sector 17: Joliet Level 3 supplementary volume descriptor ("%/" + 'E')
    let svd = &mut img[17 * SECTOR..18 * SECTOR];
    svd[0] = 2;
    svd[1..6].copy_from_slice(b"CD001");
    svd[6] = 1;
    put_both_u32(&mut svd[80..88], total_sectors as u32);
    svd[88..91].copy_from_slice(b"%/E");
    put_both_u16(&mut svd[120..124], 1);
    put_both_u16(&mut svd[124..128], 1);
    put_both_u16(&mut svd[128..132], SECTOR as u16);
    svd[156] = 34;
    put_both_u32(&mut svd[156 + 2..156 + 10], 19);
    put_both_u32(&mut svd[156 + 10..156 + 18], SECTOR as u32);
    svd[156 + 25] = 2;
    put_both_u16(&mut svd[156 + 28..156 + 32], 1);
    svd[156 + 32] = 1;
    svd[156 + 33] = 0;

    // Sector 18: terminator
    let term = &mut img[18 * SECTOR..19 * SECTOR];
    term[0] = 255;
    term[1..6].copy_from_slice(b"CD001");
    term[6] = 1;

    // Sector 19: Joliet root directory with UTF-16BE entry "Readme.txt;1"
    let dir = &mut img[19 * SECTOR..20 * SECTOR];
    let name: Vec<u8> = "Readme.txt;1"
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    let rec_len = 33 + name.len() + usize::from(name.len().is_multiple_of(2));
    dir[0] = rec_len as u8;
    put_both_u32(&mut dir[2..10], 20);
    put_both_u32(&mut dir[10..18], 4);
    dir[25] = 0;
    put_both_u16(&mut dir[28..32], 1);
    dir[32] = name.len() as u8;
    dir[33..33 + name.len()].copy_from_slice(&name);
    img[20 * SECTOR..20 * SECTOR + 4].copy_from_slice(b"data");
    img
}

struct MemoryCabinetSource {
    files: HashMap<String, Vec<u8>>,
}

impl CabinetSource for MemoryCabinetSource {
    fn open(&self, name: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        let key = name.to_ascii_lowercase();
        let bytes = self
            .files
            .get(&key)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, key))?;
        Ok(Box::new(Cursor::new(bytes.as_slice())))
    }
}

fn seed_installshield_header(unicode: bool) -> Vec<u8> {
    // Minimal synthetic InstallShield v6 (ASCII) or v17 (UTF-16LE) header.
    let base: usize = 0x200;
    let desc_size: usize = 0x340;
    let table_offset: usize = desc_size;
    let dir_str_at: usize = 4;
    let name_at: usize = 16;
    let records_at: usize = 48;
    let table_size: usize = records_at + 0x57;
    let total = base + desc_size + table_size;
    let mut data = vec![0u8; total];

    let put32 = |buf: &mut [u8], at: usize, v: u32| {
        buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
    };
    let put16 = |buf: &mut [u8], at: usize, v: u16| {
        buf[at..at + 2].copy_from_slice(&v.to_le_bytes());
    };
    let put_str = |buf: &mut [u8], at: usize, text: &str| {
        if unicode {
            let encoded: Vec<u8> = text
                .encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(u16::to_le_bytes)
                .collect();
            buf[at..at + encoded.len()].copy_from_slice(&encoded);
        } else {
            buf[at..at + text.len()].copy_from_slice(text.as_bytes());
            buf[at + text.len()] = 0;
        }
    };

    // Common header: v6 uses high byte 1, v17 uses high byte 2 with 1700.
    put32(&mut data, 0, 0x2863_5349); // "ISc("
    let raw_version = if unicode {
        (2u32 << 24) | 1700
    } else {
        (1u32 << 24) | (6u32 << 12)
    };
    put32(&mut data, 4, raw_version);
    put32(&mut data, 12, base as u32);
    put32(&mut data, 16, desc_size as u32);

    // Descriptor at `base`
    put32(&mut data, base + 12, table_offset as u32);
    put32(&mut data, base + 20, table_size as u32);
    put32(&mut data, base + 24, table_size as u32);
    put32(&mut data, base + 28, 1); // 1 directory
    put32(&mut data, base + 40, 1); // 1 file
    put32(&mut data, base + 44, records_at as u32);

    // Linked descriptor list for file groups at descriptor + 0x3e (slot 0 -> node at 0x280)
    let node_at: usize = 0x280;
    let grp_at: usize = 0x290;
    let grp_name_at: usize = 0x2c0;
    put32(&mut data, base + 0x3e, node_at as u32);
    put32(&mut data, base + node_at + 4, grp_at as u32);
    put32(&mut data, base + node_at + 8, 0);
    put32(&mut data, base + grp_at, grp_name_at as u32);
    put32(&mut data, base + grp_at + 22, 0); // first file
    put32(&mut data, base + grp_at + 26, 0); // last file
    put_str(&mut data, base + grp_name_at, "Essential");

    // Table at `base + table_offset`
    let t = base + table_offset;
    put32(&mut data, t, dir_str_at as u32);
    put_str(&mut data, t + dir_str_at, "");
    put_str(&mut data, t + name_at, "a.txt");
    let rec = t + records_at;
    put16(&mut data, rec, 0); // flags: uncompressed, unsplit
    put32(&mut data, rec + 18, 84); // offset in data1.cab (84 = right after volume header)
    put32(&mut data, rec + 58, name_at as u32);
    put16(&mut data, rec + 62, 0); // dir index 0
    put16(&mut data, rec + 85, 1); // volume 1
    // MD5 of empty payload
    let empty_md5 = [
        0xd4, 0x1d, 0x8c, 0xd9, 0x8f, 0x00, 0xb2, 0x04, 0xe9, 0x80, 0x09, 0x98, 0xec, 0xf8, 0x42,
        0x7e,
    ];
    data[rec + 26..rec + 42].copy_from_slice(&empty_md5);
    data
}

fn seed_installshield_volume() -> Vec<u8> {
    let mut vol = vec![0u8; 84];
    vol[0..4].copy_from_slice(&0x2863_5349u32.to_le_bytes());
    vol[4..8].copy_from_slice(&((1u32 << 24) | (6u32 << 12)).to_le_bytes());
    // first = 0, last = 0
    vol[28..32].copy_from_slice(&0u32.to_le_bytes());
    vol[32..36].copy_from_slice(&0u32.to_le_bytes());
    vol
}

fn seed_data_pack() -> Vec<u8> {
    let key = PackKey {
        namespace: "synthetic".into(),
        name: "item_one".into(),
        major: 1,
    };
    let manifest = PackManifest {
        catalogue_revision: 1,
        extractor_revision: 1,
        engine_commit: "0000000".into(),
        detected: Detection {
            version: "synthetic".into(),
            confidence: Confidence::Structural,
        },
        provenance: PackProvenance {
            executable: PackIdentity {
                sha256: [0x11; 32],
                length: 64,
            },
            sources: vec![PackSource {
                id: 1,
                component: "executable".into(),
                identity: PackIdentity {
                    sha256: [0x11; 32],
                    length: 64,
                },
            }],
            locale: "en".into(),
            patches: Vec::new(),
        },
        methods: vec![PackMethod {
            id: 1,
            name: "synthetic".into(),
        }],
        item_count: 1,
        missing: Vec::new(),
        dependencies: Vec::new(),
    };
    let items = vec![PackItem {
        key,
        minor: 0,
        kind: 1,
        codec: CODEC_NONE,
        availability: Availability::Resolved,
        source_id: 1,
        method_id: 1,
        payload: b"synthetic-payload-bytes".to_vec(),
    }];
    Pack::encode(&manifest, &items).expect("synthetic Pack::encode must succeed")
}

fn recompute_pack_digest(buf: &mut [u8]) {
    if buf.len() >= PREFIX_LEN {
        let hash = Sha256::digest(&buf[PREFIX_LEN..]);
        buf[64..96].copy_from_slice(&hash);
    }
}

fn seed_wire_frames() -> Vec<Vec<u8>> {
    let session = [0x42u8; 16];
    let content = Content {
        level: 300_000,
        parameter_bits: 0,
        difficulty: 1,
        map_checksum: 0x1234_5678,
        fingerprint: [0xaa; 32],
    };
    let rows = std::array::from_fn(|i| Row {
        kind: if i == 0 {
            RowKind::Human
        } else {
            RowKind::Closed
        },
        token: if i == 0 { 0 } else { -1 },
        ready: i == 0,
        name: if i == 0 { b"Host".to_vec() } else { Vec::new() },
    });
    let lobby_rows = std::array::from_fn(|i| LobbySlot {
        player: rows[i].clone(),
        peer: if i == 0 { Some(0) } else { None },
        difficulty: 1,
    });
    let mut player_msg = [0u8; 48];
    player_msg[4..8].copy_from_slice(&0x21u32.to_le_bytes());
    player_msg[0x14] = 0;
    player_msg[0x15] = 0xff;
    let frames = vec![
        Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::Hello,
        },
        Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::Probe,
        },
        Frame {
            session,
            sequence: 0,
            message: Message::Welcome { slot: 1 },
        },
        Frame {
            session,
            sequence: 1,
            message: Message::Roster { content, rows },
        },
        Frame {
            session,
            sequence: 2,
            message: Message::Start(Start { content, seed: 7 }),
        },
        Frame {
            session,
            sequence: 3,
            message: Message::Transfer(Transfer {
                category: 0,
                owner: 1,
                amount: 500,
                due: 10,
            }),
        },
        Frame {
            session,
            sequence: 4,
            message: Message::Lobby(LobbySnapshot {
                settings: LobbySettings {
                    name: b"Room".to_vec(),
                    level: 300_000,
                    parameter_bits: 0,
                    difficulty: 1,
                    map: b"synth_map.lua".to_vec(),
                    map_checksum: 0,
                    release: Release::V1_4,
                },
                revision: 1,
                rows: lobby_rows,
            }),
        },
        Frame {
            session,
            sequence: 5,
            message: Message::LobbyRequest(LobbyRequest::Join {
                name: b"Guest".to_vec(),
                token: 1,
                release: Release::V1_4,
            }),
        },
        Frame {
            session,
            sequence: 6,
            message: Message::LobbyRequest(LobbyRequest::Edit {
                token: 2,
                ready: true,
            }),
        },
        Frame {
            session,
            sequence: 7,
            message: Message::LobbyRequest(LobbyRequest::Character { direction: 1 }),
        },
        Frame {
            session,
            sequence: 8,
            message: Message::LobbyRequest(LobbyRequest::ToggleReady),
        },
        Frame {
            session,
            sequence: 9,
            message: Message::LobbyRequest(LobbyRequest::Name {
                name: b"Renamed".to_vec(),
            }),
        },
        Frame {
            session,
            sequence: 10,
            message: Message::StartReady {
                content,
                standby_port: 2310,
            },
        },
        Frame {
            session,
            sequence: 11,
            message: Message::CommandRequest(WireRequest::player_removal(1, 0)),
        },
        Frame {
            session,
            sequence: 12,
            message: Message::CommandCommit(WireCommit {
                order: 1,
                due: 10,
                request: WireRequest::player_removal(1, 0),
            }),
        },
        Frame {
            session,
            sequence: 13,
            message: Message::CommandDeadline {
                after: 1,
                tick: 120,
            },
        },
        Frame {
            session,
            sequence: 14,
            message: Message::CommandRejected {
                serial: 1,
                unsupported: false,
            },
        },
        Frame {
            session,
            sequence: 15,
            message: Message::Barrier {
                sender: 0,
                complete: 1,
            },
        },
        Frame {
            session,
            sequence: 16,
            message: Message::StateSample(SyncSample {
                sender: 0,
                available: 1,
                tick: 200,
                sums: [1, 2, 3, 4, 5],
                round: 1,
                precision: 0,
            }),
        },
        Frame {
            session,
            sequence: 17,
            message: Message::Chat(ChatPacket {
                sender: 0,
                recipients: 0b11,
                text: b"hello".to_vec(),
            }),
        },
        Frame {
            session,
            sequence: 18,
            message: Message::PlayerMessage(player_msg),
        },
        Frame {
            session,
            sequence: 19,
            message: Message::MapRequest(b"synth_map.lua".to_vec()),
        },
        Frame {
            session,
            sequence: 20,
            message: Message::MapChunk(MapChunk {
                name: b"synth_map.lua".to_vec(),
                data: b"-- map".to_vec(),
                last: true,
            }),
        },
        Frame {
            session,
            sequence: 21,
            message: Message::CommandDropped(WireRequest::player_removal(2, 0)),
        },
        Frame {
            session,
            sequence: 22,
            message: Message::Directory {
                entries: vec![
                    (1, 1, SocketAddr::from((Ipv4Addr::LOCALHOST, 2310))),
                    (
                        2,
                        2,
                        SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::LOCALHOST, 2311, 0, 0)),
                    ),
                ],
            },
        },
        Frame {
            session,
            sequence: 0,
            message: Message::Resume {
                slot: 1,
                next_enqueued: 3,
                deadline: 40,
            },
        },
        Frame {
            session,
            sequence: 23,
            message: Message::Authority {
                slot: 1,
                deadline: 40,
            },
        },
        Frame {
            session,
            sequence: 24,
            message: Message::ResumeRejected { ahead: false },
        },
        Frame {
            session,
            sequence: 0,
            message: Message::ResumeTail { from: 0 },
        },
        Frame {
            session,
            sequence: 0,
            message: Message::ResumeVerdict { follow: true },
        },
        Frame {
            session,
            sequence: 25,
            message: Message::Ping,
        },
        Frame {
            session,
            sequence: 26,
            message: Message::Pong,
        },
    ];
    frames
        .iter()
        .map(|f| openmt2001::network::codec::encode(f).expect("valid synthetic wire frame"))
        .collect()
}

// ---------------------------------------------------------------------------
// 1. Save files (.sav), V2 extensions, demolition dust, skirmish, auction,
//    history, pending world, pulse lights, scenario objectives, primary camera
// ---------------------------------------------------------------------------

#[test]
fn adversarial_save_files_and_records() {
    let start = Instant::now();
    let mut rng = Rng::new(0x5a7e_f00d_0001);

    let seed = seed_save_file();
    let parsed_seed = SaveFile::parse(&seed).expect("synthetic save seed must parse");
    assert!(parsed_seed.level_metadata().is_ok());
    assert!(extension::Extension::parse(&parsed_seed).unwrap().is_some());

    let mut inputs = generic_binary_corpus(&mut rng);
    inputs.extend(mutate_seed(&seed, &mut rng, 120));

    // Add explicit huge-section-length save framing witnesses.
    for &len in &INTERESTING_U32S {
        for &tag in &[
            0u32,
            4,
            0x10,
            0x20,
            0x40,
            0x100,
            0x2000,
            0x4000,
            extension::TAG,
            extension::LEGACY_TAG,
        ] {
            let mut framed = Vec::with_capacity(24);
            framed.extend_from_slice(&tag.to_le_bytes());
            framed.extend_from_slice(&len.to_le_bytes());
            framed.extend_from_slice(&[0x55; 16]);
            inputs.push(framed);
        }
    }

    // Crafted V2 extension payloads with huge inner lengths and duplicate tags.
    for &inner_len in &INTERESTING_U32S {
        let mut ext = Vec::new();
        ext.extend_from_slice(b"OMT2SAVE");
        ext.extend_from_slice(&6u32.to_le_bytes());
        ext.extend_from_slice(&1u32.to_le_bytes());
        ext.extend_from_slice(&inner_len.to_le_bytes());
        let mut save = Vec::new();
        save.extend_from_slice(&extension::TAG.to_le_bytes());
        save.extend_from_slice(&(ext.len() as u32).to_le_bytes());
        save.extend_from_slice(&ext);
        save.extend_from_slice(&u32::MAX.to_le_bytes());
        save.extend_from_slice(&0u32.to_le_bytes());
        inputs.push(save);
    }

    for bytes in &inputs {
        let _ = read_level_metadata(bytes);
        if let Ok(save) = SaveFile::parse(bytes) {
            let _ = save.level_metadata();
            let _ = save.cameras();
            let _ = save.scheduled();
            let _ = save.auction();
            let _ = save.session_option_word();
            let _ = save.scenario_objective();
            let _ = save.player_history();
            let _ = save.pending_world();
            let _ = save.residents();
            let _ = save.difficulty();
            let _ = save.category_owner(0);
            let _ = save.category_owner(52);
            let _ = save.category_countdowns(0);
            let _ = save.category_ownership_state(0);
            let _ = save.category_commodity_mask(0);
            let _ = save.category_resident_counter(0);
            let _ = save.category_prestige(0);
            let _ = save.utility_owners();
            let _ = save.income_property_owners();
            let _ = save.clock();
            let _ = save.players();
            let _ = save.economy();
            let _ = save.business_catalog();
            let _ = save.commodity_rows();
            let _ = save.building_record();
            let _ = save.buildings();
            if let Ok(Some(ext)) = extension::Extension::parse(&save) {
                let _ = ext.validate_runtime_section_set();
                let _ = ext.required(1);
            }
        }

        // Fixed-size / binary save sub-record decoders.
        let _ = save_demolition::decode(bytes);
        for version in [0u32, 4, 5, 6, 7, u32::MAX] {
            let _ = SkirmishSelection::decode(version, bytes);
        }
        let _ = PlayerHistoryState::from_bytes(bytes);
        let _ = PendingWorldState::from_bytes(bytes);
        if let Ok(mut pulse) = PulseLightsState::from_bytes(bytes) {
            pulse.tick();
        }
        let _ = ScenarioObjectiveState::from_bytes(bytes);
        #[cfg(feature = "lua4")]
        {
            let _ = openmt2001::session_save::auction::AuctionContinuation::decode(bytes);
        }
    }

    // Mutate valid fixed-size records directly (NaN/Inf, boundary integers).
    let mut dust_seed = save_demolition::encode(&openmt2001::demolition_effect::Manager::new(42))
        .expect("empty dust manager encodes");
    for buf in mutate_seed(&dust_seed, &mut rng, 80) {
        let _ = save_demolition::decode(&buf);
    }
    dust_seed.truncate(40);
    let _ = save_demolition::decode(&dust_seed);

    let cam_seed = *PrimaryCamera::flyby([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])
        .unwrap()
        .raw();
    for buf in mutate_seed(&cam_seed, &mut rng, 120) {
        if buf.len() >= 196 {
            let raw: [u8; 196] = buf[..196].try_into().unwrap();
            if let Ok(mut cam) = PrimaryCamera::decode(raw) {
                let _ = cam.view();
                let _ = cam.common();
                let _ = cam.clone().sample(0.5);
                let _ = cam.clone().sample(f32::NAN);
                let _ = cam.clone().sample(f32::INFINITY);
            }
        }
    }
    for &bits in &INTERESTING_F32_BITS {
        let mut raw = cam_seed;
        for chunk in raw[4..196].as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&bits.to_le_bytes());
        }
        if let Ok(cam) = PrimaryCamera::decode(raw) {
            let _ = cam.view();
        }
    }

    // Mutate valid SkirmishSelection v5 & v6 seeds (including NaN/Inf target & invalid UTF-8).
    let sk_v5 = SkirmishSelection {
        level_id: 300_000,
        target: 10_000.0,
        map: MapIdentity::LegacyEmpty,
    }
    .encode(5)
    .expect("v5 skirmish encodes");
    let sk_v6 = SkirmishSelection {
        level_id: 300_001,
        target: 25_000.0,
        map: MapIdentity::Named {
            basename: "city.lua".into(),
            checksum: 42,
            source_len: 128,
        },
    }
    .encode(6)
    .expect("v6 skirmish encodes");
    assert!(SkirmishSelection::decode(5, &sk_v5).is_ok());
    assert!(SkirmishSelection::decode(6, &sk_v6).is_ok());
    for buf in mutate_seed(&sk_v5, &mut rng, 50)
        .into_iter()
        .chain(mutate_seed(&sk_v6, &mut rng, 60))
    {
        let _ = SkirmishSelection::decode(5, &buf);
        let _ = SkirmishSelection::decode(6, &buf);
    }

    // Exercise fixed-length decoders on exact-length mutated payloads.
    let obj_seed = ScenarioObjectiveState::default().to_bytes();
    for buf in mutate_seed(&obj_seed, &mut rng, 40) {
        let _ = ScenarioObjectiveState::from_bytes(&buf);
    }
    let pulse_seed = [0u8; 96];
    for buf in mutate_seed(&pulse_seed, &mut rng, 40) {
        if let Ok(mut state) = PulseLightsState::from_bytes(&buf) {
            state.tick();
        }
    }
    let pending_seed = vec![0u8; 0xe04];
    for buf in mutate_seed(&pending_seed, &mut rng, 30) {
        let _ = PendingWorldState::from_bytes(&buf);
    }
    let history_seed = vec![0u8; openmt2001::player_history::RECORD_BYTES];
    for _ in 0..8 {
        let mut buf = history_seed.clone();
        for _ in 0..16 {
            let off = rng.range(buf.len() - 4);
            let v = INTERESTING_U32S[rng.range(INTERESTING_U32S.len())];
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        if let Ok(h) = PlayerHistoryState::from_bytes(&buf) {
            let _ = h.cursor(0, 0);
            let _ = h.count(0, 0);
            let _ = h.ring(0, 0);
        }
    }

    // Full-table synthetic save: include buildings (tag 4), economy tables
    // (0x20, 0x40000, 0x200000), and resident pool/accounts (0x10, 0x1000)
    // populated with boundary integers and NaN/Inf floats so secondary
    // table accessors are exercised past the missing-table fast path.
    {
        let mut full_tables = Vec::new();
        let push = |out: &mut Vec<u8>, tag: u32, payload: &[u8]| {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(payload);
        };
        let mut bldg_table = vec![0u8; 0xb270];
        // Category 0: count = 2, IDs [0, -1], building 0 with extreme height & lot endpoints.
        bldg_table[4..8].copy_from_slice(&[0, 0, 255, 255]);
        bldg_table[8] = 255;
        bldg_table[12..16].copy_from_slice(&f32::NAN.to_bits().to_le_bytes());
        bldg_table[16..20].copy_from_slice(&f32::INFINITY.to_bits().to_le_bytes());
        bldg_table[0x9600 + 8..0x9600 + 12].copy_from_slice(&2i32.to_le_bytes());
        bldg_table[0x9600 + 12..0x9600 + 16].copy_from_slice(&0i32.to_le_bytes());
        bldg_table[0x9600 + 16..0x9600 + 20].copy_from_slice(&(-1i32).to_le_bytes());

        let mut businesses = vec![0u8; 600 * 0x220];
        // Mark business 0 active on building 0, type 0, discriminator 0.
        businesses[0x21c] = 1;
        businesses[0x0a] = 1;
        let mut business_info = vec![0u8; 45 * 0x74];
        business_info[0x4c] = 1; // 1 commodity
        business_info[0x58..0x5c].copy_from_slice(&f32::NAN.to_bits().to_le_bytes());
        business_info[0x70..0x74].copy_from_slice(&1u32.to_le_bytes()); // single bit mask
        let mut commodities = vec![0u8; 32 * 0x1c];
        commodities[0x14..0x18].copy_from_slice(&f32::INFINITY.to_bits().to_le_bytes());
        let resident_node = rng.random_vec(0x14a);
        let resident_accounts = vec![0u8; 2000 * 0x90];

        push(&mut full_tables, 4, &bldg_table);
        push(&mut full_tables, 0x20, &businesses);
        push(&mut full_tables, 0x40000, &business_info);
        push(&mut full_tables, 0x200000, &commodities);
        push(&mut full_tables, 0x10, &resident_node);
        push(&mut full_tables, 0x1000, &resident_accounts);
        full_tables.extend_from_slice(&u32::MAX.to_le_bytes());
        full_tables.extend_from_slice(&0u32.to_le_bytes());

        let save = SaveFile::parse(&full_tables).expect("full-table save parses");
        let bldgs = save.buildings().expect("synthetic buildings parse");
        let econ = save.economy().expect("synthetic economy parses");
        let _ = econ.daily_settings();
        let _ = econ.daily_business_parameters(&bldgs, &[0u8; 52]);
        for biz in econ.businesses().take(2) {
            let _ = econ.restock_lines(&biz, &[0]);
            let _ = econ.restock_lines(&biz, &[u32::MAX]);
            if let Some(b) = bldgs.first() {
                let _ = econ.stock_capacity(&biz, b);
            }
        }
        let _ = save.residents();

        // Also mutate category counts / building IDs / business types to boundary values.
        for _ in 0..24 {
            let mut mutated = full_tables.clone();
            let off = 8 + rng.range(0xb270 - 4);
            let v = INTERESTING_U32S[rng.range(INTERESTING_U32S.len())];
            mutated[off..off + 4].copy_from_slice(&v.to_le_bytes());
            if let Ok(s) = SaveFile::parse(&mutated) {
                let _ = s.buildings();
                let _ = s.economy();
                let _ = s.category_prestige(0);
            }
        }
    }

    // Mutate a synthetic valid AuctionContinuation record (feature = "lua4").
    #[cfg(feature = "lua4")]
    {
        use openmt2001::session_save::auction::AuctionContinuation;

        let mut auc = Vec::new();
        let w = |v: u32, out: &mut Vec<u8>| out.extend_from_slice(&v.to_le_bytes());
        w(2, &mut auc); // game_mode = 2
        w(3, &mut auc); // prior_mode = 3
        w(1, &mut auc); // active_count
        w(0, &mut auc); // opening
        w(1, &mut auc); // visible = true
        w(10, &mut auc); // countdown
        w(10, &mut auc); // countdown_last
        let mut record = [0u8; 344];
        record[0x7c] = 1;
        record[0x150..0x154].copy_from_slice(&3u32.to_le_bytes());
        auc.extend_from_slice(&record);
        for _ in 0..(7 + 7 + 2 + 3) {
            w(0, &mut auc);
        }
        w(1, &mut auc); // host = Some(...)
        w(1, &mut auc); // host.visible
        w(0, &mut auc); // interface_ticks lo
        w(0, &mut auc); // interface_ticks hi
        w(0, &mut auc); // announcement_seconds = None
        w(1, &mut auc); // buttons_enabled
        w(10, &mut auc); // timer.remaining
        w(10, &mut auc); // timer.last
        w(1, &mut auc); // timer_visible
        w(0, &mut auc); // turn_notice_count
        w(0, &mut auc); // details
        w(0, &mut auc); // ticks
        w(0, &mut auc); // blink
        w(100, &mut auc); // displayed_increment
        w(0, &mut auc); // timer_text = None
        w(0, &mut auc); // price_label = None
        assert!(
            AuctionContinuation::decode(&auc).is_ok(),
            "synthetic AuctionContinuation seed must decode"
        );
        for buf in mutate_seed(&auc, &mut rng, 100) {
            let _ = AuctionContinuation::decode(&buf);
        }
    }

    assert!(
        start.elapsed().as_secs_f32() < 2.0,
        "save fuzz exceeded time budget: {:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------------
// 2. Archives, ISO 9660, InstallShield cabinets, Microsoft CAB patches,
//    PE32 executables, instruction decoder, data packs, packed language
// ---------------------------------------------------------------------------

#[test]
fn adversarial_archives_containers_and_executables() {
    let start = Instant::now();
    let mut rng = Rng::new(0x0a1c_cafe_0002);
    let generic = generic_binary_corpus(&mut rng);

    // --- ArchiveIndex ---
    let (dir_seed, payload_len) = seed_archive_dir();
    let idx = ArchiveIndex::parse(&dir_seed, payload_len).expect("seed archive.DIR parses");
    assert!(idx.find("synthetic/mesh0.tm").is_some());

    for bytes in generic.iter().chain(&mutate_seed(&dir_seed, &mut rng, 100)) {
        for len in [0u64, 64, 1024, u64::MAX] {
            if let Ok(parsed) = ArchiveIndex::parse(bytes, len) {
                let _ = parsed.find("synthetic/mesh0.tm");
                let _ = parsed.find("");
            }
        }
    }

    // --- PE32 / RawPe / PeImage / x86 instruction decoder / controller ---
    let pe_seed = seed_pe32_with_relocs();
    assert!(RawPe::parse(&pe_seed).is_ok());
    assert!(PeImage::parse(&pe_seed).is_ok());

    for bytes in generic.iter().chain(&mutate_seed(&pe_seed, &mut rng, 120)) {
        if let Ok(raw) = RawPe::parse(bytes) {
            let _ = raw.at(raw.base(), 4);
            let _ = raw.file_offset(UserVa(u32::MAX), 4);
            let _ = raw.contains_virtual(UserVa(u32::MAX), u32::MAX);
            let _ = CharacterNameBindings::extract(&raw);
            let _ = PeopleModelReferences::extract(&raw);
            let _ = RoadModelReferences::extract(&raw);
            let _ = TransportModelReferences::extract(&raw);
            let _ = MapNames::extract(&raw);
            let _ = topology::extract(&raw);
        }
        if let Ok(image) = PeImage::parse(bytes) {
            let _ = image.at(0x0040_1000, 4);
            let _ = image.release();
            let _ = image.registration_data();
        }
        let _ = Controller::from_record(bytes);
        let _ = decode_instruction(bytes, UserVa(0x0040_1000));
    }
    // Exhaustive single-byte and 6-byte instruction prefixes across all 256 opcodes.
    for opcode in 0u8..=255 {
        let _ = decode_instruction(&[opcode], UserVa(0x0040_1000));
        let mut insn = [opcode, 0, 0, 0, 0, 0, 0, 0];
        rng.fill_bytes(&mut insn[1..]);
        let _ = decode_instruction(&insn, UserVa(u32::MAX));
    }

    // --- ISO 9660 / Joliet ---
    let iso_seed = seed_iso9660();
    let iso = IsoImage::new(Cursor::new(iso_seed.as_slice())).expect("seed ISO parses");
    assert!(!iso.uses_joliet());
    assert_eq!(iso.list_dir("").unwrap().len(), 1);

    let joliet_seed = seed_iso9660_joliet();
    let joliet =
        IsoImage::new(Cursor::new(joliet_seed.as_slice())).expect("seed Joliet ISO parses");
    assert!(joliet.uses_joliet());
    assert_eq!(joliet.list_dir("").unwrap().len(), 1);

    let mut iso_cases: Vec<Vec<u8>> = generic.clone();
    // Mutate PVD (sector 16), terminator (sector 17), and root dir (sector 18).
    for _ in 0..80 {
        let mut img = iso_seed.clone();
        let region = match rng.range(3) {
            0 => 16 * 2048..17 * 2048,
            1 => 17 * 2048..18 * 2048,
            _ => 18 * 2048..19 * 2048,
        };
        let ops = 1 + rng.range(6);
        for _ in 0..ops {
            let off = region.start + rng.range(region.len() - 4);
            let v = INTERESTING_U32S[rng.range(INTERESTING_U32S.len())];
            img[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        iso_cases.push(img);
    }
    // Mutate Joliet SVD (sector 17) & Joliet UTF-16BE root dir (sector 19),
    // including unpaired UTF-16 surrogates (0xd800) and odd byte lengths.
    for _ in 0..40 {
        let mut img = joliet_seed.clone();
        let off = 19 * 2048 + rng.range(64);
        img[off] = rng.next_u8();
        iso_cases.push(img);
    }
    {
        let mut bad_utf16 = joliet_seed.clone();
        bad_utf16[19 * 2048 + 33..19 * 2048 + 35].copy_from_slice(&0xd800u16.to_be_bytes());
        iso_cases.push(bad_utf16);
    }
    // Explicit directory loop ISO (child directory pointing back to root sector 18).
    {
        let mut loop_iso = iso_seed.clone();
        let dir = &mut loop_iso[18 * 2048..19 * 2048];
        let at = 68; // entry 2 ("HELLO.TXT;1")
        dir[at + 2..at + 6].copy_from_slice(&18u32.to_le_bytes());
        dir[at + 6..at + 10].copy_from_slice(&18u32.to_be_bytes());
        dir[at + 10..at + 14].copy_from_slice(&2048u32.to_le_bytes());
        dir[at + 14..at + 18].copy_from_slice(&2048u32.to_be_bytes());
        dir[at + 25] = 2; // mark as directory -> self-loop!
        iso_cases.push(loop_iso);
    }
    for img in &iso_cases {
        if let Ok(parsed) = IsoImage::new(Cursor::new(img.as_slice())) {
            let _ = parsed.list_dir("");
            let _ = parsed.lookup("../escape");
            let _ = parsed.lookup("CON");
            let _ = parsed.plan_subtree("");
            if let Ok(mut file) = parsed.open_file("HELLO.TXT") {
                let mut sink = Vec::new();
                let _ = file.by_ref().take(4096).read_to_end(&mut sink);
            }
        }
    }

    // --- InstallShield 6..17 Cabinet (ASCII v6 + UTF-16LE v17) ---
    let hdr_seed = seed_installshield_header(false);
    let hdr_v17 = seed_installshield_header(true);
    let vol_seed = seed_installshield_volume();
    let cab_limits = CabinetLimits {
        max_file_bytes: 1 << 20,
        max_total_bytes: 2 << 20,
        max_volumes: 4,
    };
    {
        let mut files = HashMap::new();
        files.insert("data1.hdr".into(), hdr_seed.clone());
        files.insert("data1.cab".into(), vol_seed.clone());
        let cab = Cabinet::with_limits(MemoryCabinetSource { files }, cab_limits)
            .expect("seed InstallShield v6 cabinet opens");
        assert_eq!(cab.files().len(), 1);
        let mut sink = Vec::new();
        cab.extract_file(0, &mut sink)
            .expect("seed empty file extracts");
    }
    {
        let mut files = HashMap::new();
        files.insert("data1.hdr".into(), hdr_v17.clone());
        let cab = Cabinet::with_limits(MemoryCabinetSource { files }, cab_limits)
            .expect("seed InstallShield v17 UTF-16 cabinet opens");
        assert_eq!(cab.files().len(), 1);
    }

    let mut cab_hdr_cases = generic.clone();
    cab_hdr_cases.extend(mutate_seed(&hdr_seed, &mut rng, 100));
    cab_hdr_cases.extend(mutate_seed(&hdr_v17, &mut rng, 60));
    // Explicit cyclic descriptor list & invalid UTF-16 surrogate in v17.
    {
        let mut cyc = hdr_seed.clone();
        let node_at = 0x200 + 0x280;
        cyc[node_at + 8..node_at + 12].copy_from_slice(&0x280u32.to_le_bytes()); // self-next
        cab_hdr_cases.push(cyc);
    }
    {
        let mut bad_u16 = hdr_v17.clone();
        let name_at = 0x200 + 0x340 + 16;
        bad_u16[name_at..name_at + 2].copy_from_slice(&0xd800u16.to_le_bytes());
        cab_hdr_cases.push(bad_u16);
    }
    for hdr in &cab_hdr_cases {
        let mut files = HashMap::new();
        files.insert("data1.hdr".into(), hdr.clone());
        files.insert("data1.cab".into(), vol_seed.clone());
        if let Ok(cab) = Cabinet::with_limits(MemoryCabinetSource { files }, cab_limits) {
            let _ = cab.plan(CabinetSelection::All);
            if !cab.files().is_empty() {
                let mut sink = io::sink();
                let _ = cab.extract_file(0, &mut sink);
            }
        }
    }

    // Compressed chunk extraction fuzz against valid header + mutated data1.cab.
    {
        let mut comp_hdr = hdr_seed.clone();
        let rec = 0x200 + 0x340 + 48;
        comp_hdr[rec..rec + 2].copy_from_slice(&4u16.to_le_bytes()); // compressed flag
        comp_hdr[rec + 2..rec + 10].copy_from_slice(&16u64.to_le_bytes()); // expanded_bytes
        comp_hdr[rec + 10..rec + 18].copy_from_slice(&20u64.to_le_bytes()); // stored_bytes
        for _ in 0..40 {
            let mut vol = vol_seed.clone();
            vol.extend_from_slice(&rng.random_vec(32));
            let mut files = HashMap::new();
            files.insert("data1.hdr".into(), comp_hdr.clone());
            files.insert("data1.cab".into(), vol);
            if let Ok(cab) = Cabinet::with_limits(MemoryCabinetSource { files }, cab_limits) {
                let mut sink = io::sink();
                let _ = cab.extract_file(0, &mut sink);
            }
        }
    }

    // --- Patch (embedded Microsoft CAB scanner/validator) ---
    let tmp = tempfile::tempdir().expect("tempdir for synthetic patch fuzz");
    let patch_path = tmp.path().join("synthetic_patch.exe");
    let patch_limits = PatchLimits {
        max_source_bytes: 256 * 1024,
        max_outer_bytes: 256 * 1024,
        inner: cab_limits,
    };
    let mut patch_inputs: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"MSCF".repeat(70), // > 64 candidates limit
    ];
    // Crafted MSCF headers with valid magic/version [3, 1] and mutated folder/file/block tables.
    for _ in 0..40 {
        let mut mscf = vec![0u8; 128];
        mscf[0..4].copy_from_slice(b"MSCF");
        let mscf_len = mscf.len() as u32;
        mscf[8..12].copy_from_slice(&mscf_len.to_le_bytes());
        mscf[16..20].copy_from_slice(&44u32.to_le_bytes()); // file_offset
        mscf[24..26].copy_from_slice(&[3, 1]);
        mscf[26..28].copy_from_slice(&1u16.to_le_bytes()); // folders
        mscf[28..30].copy_from_slice(&1u16.to_le_bytes()); // files
        rng.fill_bytes(&mut mscf[30..]);
        patch_inputs.push(mscf);
    }
    for bytes in &patch_inputs {
        std::fs::write(&patch_path, bytes).expect("write synthetic patch");
        let _ = Patch::with_limits(&patch_path, patch_limits);
    }

    // --- Game Data Pack (OMTDPACK) with checksum-fixing mutations ---
    let pack_seed = seed_data_pack();
    assert!(Pack::decode(pack_seed.clone()).is_ok());
    for bytes in generic
        .iter()
        .chain(&mutate_seed(&pack_seed, &mut rng, 100))
    {
        let _ = Pack::decode(bytes.clone());
        // Also recompute whole-file SHA-256 so mutations reach manifest JSON & directory parsing!
        let mut rehashed = bytes.clone();
        recompute_pack_digest(&mut rehashed);
        if let Ok(pack) = Pack::decode(rehashed) {
            for entry in pack.entries() {
                let _ = pack.payload(&entry.key);
            }
        }
    }

    // --- PackedLanguage (.off + .bin) ---
    let off_seed: Vec<u8> = [4u16, 5u16]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    let bin_seed = b"ABCDHello".to_vec();
    let lang = PackedLanguage::parse(&off_seed, bin_seed.clone()).expect("seed packed language");
    let _ = lang.row(0);
    let _ = lang.row(u32::MAX);

    for (i, bytes) in generic.iter().enumerate() {
        let bin = &generic[(i * 7 + 3) % generic.len()];
        if let Ok(p) = PackedLanguage::parse(bytes, bin.clone()) {
            let _ = p.row(0);
            let _ = p.row(i32::MAX as u32);
            let _ = p.row(u32::MAX);
        }
        let _ = PackedLanguage::parse_board(bytes, bin.clone());
    }
    for off in mutate_seed(&off_seed, &mut rng, 40) {
        let _ = PackedLanguage::parse(&off, bin_seed.clone());
    }
    for bin in mutate_seed(&bin_seed, &mut rng, 40) {
        let _ = PackedLanguage::parse(&off_seed, bin);
    }

    assert!(
        start.elapsed().as_secs_f32() < 2.0,
        "archive/container fuzz exceeded time budget: {:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------------
// 3. Models (.tm), BuildFile (fBmL), Flyby, SunColors / Daylight TGA,
//    RegisteredModel, RoadRoutes
// ---------------------------------------------------------------------------

#[test]
fn adversarial_models_meshes_and_world_data() {
    let start = Instant::now();
    let mut rng = Rng::new(0x3e54_beef_0003);
    let generic = generic_binary_corpus(&mut rng);

    // --- CachedMesh (.tm unpacked & packed), ui_mesh, traffic::RouteGeometry ---
    let mesh_unpacked = seed_cached_mesh(false);
    let mesh_packed = seed_cached_mesh(true);
    let m0 = CachedMesh::parse(&mesh_unpacked).expect("unpacked seed mesh parses");
    assert!(m0.positions(0).is_ok());
    assert!(m0.model_definition().is_ok());
    assert!(parent_bounds(&m0, 0).is_ok());
    assert!(regions(&m0, 0).is_ok());
    assert!(RouteGeometry::from_mesh(&m0).is_ok());
    let m1 = CachedMesh::parse(&mesh_packed).expect("packed seed mesh parses");
    assert!(m1.positions(0).is_ok());

    let mut mesh_cases = generic.clone();
    mesh_cases.extend(mutate_seed(&mesh_unpacked, &mut rng, 100));
    mesh_cases.extend(mutate_seed(&mesh_packed, &mut rng, 100));

    for bytes in &mesh_cases {
        if let Ok(mesh) = CachedMesh::parse(bytes) {
            let _ = mesh.positions(0);
            let _ = mesh.positions(usize::MAX);
            let _ = mesh.uvs();
            let _ = mesh.model_definition();
            let _ = parent_bounds(&mesh, 0);
            let _ = regions(&mesh, 0);
            let _ = RouteGeometry::from_mesh(&mesh);
        }
        let _ = model_definition(bytes);
    }

    // Mesh math helpers with NaN / ±Inf / subnormal / out-of-range indices.
    for &bits in &INTERESTING_F32_BITS {
        let f = f32::from_bits(bits);
        let _ = decode_position(u32::MAX, [f; 3], [f; 3]);
        let _ = decode_position(0, [f; 3], [f; 3]);
        let pts = [[f, f, f], [0.0, f, 1.0], [1.0, 0.0, f]];
        let _ = generate_normals(
            &pts,
            &[NormalPart {
                first_vertex: 0,
                last_vertex: 2,
                triangles: &[[0, 1, 2], [0, 0, 0]],
            }],
        );
        let _ = generate_normals(
            &pts,
            &[NormalPart {
                first_vertex: 2,
                last_vertex: 0,
                triangles: &[[0, 1, 2]],
            }],
        );
        let _ = RegisteredPart::new(&pts, &[[0, 1, 2], [0, 1, u32::MAX]]);
    }

    // --- BuildFile (fBmL v9) ---
    let bf_seed = seed_build_file();
    let bf = BuildFile::parse(&bf_seed).expect("seed BuildFile parses");
    let query = ModelQuery {
        width: 1,
        depth: 1,
        height: 1,
        category: 1,
        quality: 1,
        placement: 1,
        limit: 4,
    };
    assert_eq!(bf.search(query).unwrap().len(), 1);
    assert!(bf.profile(0, 6).is_ok());

    for bytes in generic.iter().chain(&mutate_seed(&bf_seed, &mut rng, 120)) {
        if let Ok(parsed) = BuildFile::parse(bytes) {
            let _ = parsed.search(query);
            let _ = parsed.profile(0, 1);
            let _ = parsed.profile(0, 249);
            let _ = parsed.profile(0, 255);
            let _ = parsed.profile(usize::MAX, 4);
        }
    }

    // --- Flyby ---
    let flyby_seed = seed_flyby();
    let fb = Flyby::parse(&flyby_seed).expect("seed flyby parses");
    assert!(fb.sample(1).is_ok());
    for bytes in generic
        .iter()
        .chain(&mutate_seed(&flyby_seed, &mut rng, 100))
    {
        if let Ok(parsed) = Flyby::parse(bytes) {
            let _ = parsed.sample(0);
            let _ = parsed.sample(1);
            let _ = parsed.sample(parsed.frame_count());
        }
    }

    // --- SunColors & Daylight TGA ---
    let sun_seed = seed_suncols_tga();
    let sun = SunColors::parse(&sun_seed).expect("seed SunColors parses");
    assert!(sun.sample(0, 0).is_ok());
    for bytes in &generic {
        let _ = Daylight::from_suncols(bytes);
        let _ = SunColors::parse(bytes);
    }
    // Mutate header & marker rows of valid suncols TGA.
    for _ in 0..40 {
        let mut buf = sun_seed.clone();
        let off = rng.range(18);
        buf[off] = rng.next_u8();
        if let Ok(parsed) = SunColors::parse(&buf) {
            for (phase, counter) in [(0, 0), (23, 0), (u32::MAX, u32::MAX), (0x8000_0000, 0)] {
                let _ = parsed.sample(phase, counter);
            }
        }
        let _ = Daylight::from_suncols(&buf);
    }

    // --- RegisteredModel::from_definition ---
    for &bits in &INTERESTING_F32_BITS {
        let mut def = [0u8; 116];
        def[88..92].copy_from_slice(&bits.to_le_bytes());
        let _ = RegisteredModel::from_definition(0, &def);
        let _ = RegisteredModel::from_definition(1, &def);
    }

    // --- RoadRoutes ---
    for bytes in &generic {
        let _ = RoadRoutes::from_bytes(bytes, 0);
    }
    let route_table = rng.random_vec(65_536);
    let routes = RoadRoutes::from_bytes(&route_table, 10).expect("64 KiB route table loads");
    for src in [0, 10, 73, 74, u32::MAX] {
        for dir in [0, 1, 2, 4, 8, 15, u32::MAX] {
            let _ = routes.direction(src, dir, 10, 2, true);
            let _ = routes.direction(src, dir, 10, 2, false);
        }
    }

    assert!(
        start.elapsed().as_secs_f32() < 2.0,
        "model/world fuzz exceeded time budget: {:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------------
// 4. Textures (.tt / .gtd), Fonts (.tab), line wrapping, frontend list layout
// ---------------------------------------------------------------------------

#[test]
fn adversarial_textures_fonts_and_images() {
    let start = Instant::now();
    let mut rng = Rng::new(0x7e47_f047_0004);
    let generic = generic_binary_corpus(&mut rng);

    // --- TextureSet (.gtd) and Texture (.tt) ---
    let tex1 = seed_texture(1, 2, 2);
    let tex2 = seed_texture(2, 1, 3);
    assert!(Texture::parse(&tex1).is_ok());
    assert!(TextureSet::parse(&tex2).is_ok());

    let mut tex_cases = generic.clone();
    tex_cases.extend(mutate_seed(&tex1, &mut rng, 100));
    tex_cases.extend(mutate_seed(&tex2, &mut rng, 100));

    // Explicit huge count / width / height / NaN / Inf float-dimension witnesses.
    for &bits in &INTERESTING_F32_BITS {
        let mut buf = tex1.clone();
        buf[4 + 12..4 + 16].copy_from_slice(&bits.to_le_bytes()); // float_width
        buf[4 + 16..4 + 20].copy_from_slice(&bits.to_le_bytes()); // float_height
        tex_cases.push(buf);
    }
    for &huge in &INTERESTING_U32S {
        let mut buf = tex1.clone();
        buf[0..4].copy_from_slice(&huge.to_le_bytes());
        tex_cases.push(buf);
    }

    let mut atlas_page = vec![0u8; 16 * 16 * 4];
    for bytes in &tex_cases {
        let _ = Texture::parse(bytes);
        if let Ok(set) = TextureSet::parse(bytes) {
            for rec in set.textures.iter().take(4) {
                let _ = loader_flags(rec);
                if rec.texels.len() <= 4096 {
                    let _ = loader_pixels(rec);
                    let _ = write_atlas_region(rec, &mut atlas_page, 16, [0, 0], 1);
                    let _ = write_atlas_region(rec, &mut atlas_page, 16, [u32::MAX, u32::MAX], 255);
                }
            }
        }
    }

    // --- Font (.tab), level_text::wrap_lines, frontend_list::Layout ---
    let font_seed = seed_font(96);
    let f = Font::parse(&font_seed).expect("seed font parses");
    assert!(f.contains_glyph(0));
    assert!(wrap_lines(&font_seed, &[1, 2, 0, 3, 4], 100.0).is_ok());
    assert!(ListLayout::from_font([0., 0., 200., 100.], &font_seed).is_ok());

    for bytes in generic
        .iter()
        .chain(&mutate_seed(&font_seed, &mut rng, 120))
    {
        if let Ok(font) = Font::parse(bytes) {
            for &bits in &[
                0x3f80_0000u32,
                0x7fc0_0000,
                0x7f80_0000,
                0x8000_0000,
                0x7f7f_ffff,
            ] {
                let scale = f32::from_bits(bits);
                let _ = font.layout(
                    &[0, 1, 95, 255],
                    FontLayout {
                        origin: [scale, scale],
                        depth: 0.5,
                        scale,
                        gap: i32::MAX,
                        baseline: i32::MIN,
                    },
                );
            }
        }
        let _ = wrap_lines(bytes, &[0, 1, 2, 0, 255], 64.0);
        let _ = wrap_lines(bytes, &[1, 2, 3], f32::NAN);
        let _ = wrap_lines(bytes, &[1, 2, 3], -1.0);
        let _ = ListLayout::from_font([0., 0., 100., 100.], bytes);
        let _ = ListLayout::from_font_with_insets(
            [f32::NAN, 0., 100., 100.],
            bytes,
            [f32::INFINITY, -1.0],
        );
    }

    assert!(
        start.elapsed().as_secs_f32() < 2.0,
        "texture/font fuzz exceeded time budget: {:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------------
// 5. Text config, .map, JSON, environment mounts, timetables, Lua 4 scripts
// ---------------------------------------------------------------------------

#[test]
fn adversarial_text_configs_maps_and_scripts() {
    let start = Instant::now();
    let mut rng = Rng::new(0x7e47_c0af_0005);
    let texts = generic_text_corpus(&mut rng);

    // Valid seeds for each text parser.
    let valid_map = "\
        -- synthetic static map\n\
        index = AddBuilding(\"BLOCK_A\", 0, 0, 1, 1, 2, \"RETAIL\", 0, \"medium\");\n\
        AddBusiness(index, \"Bakery\");\n";
    assert_eq!(parse_static_map(valid_map).unwrap().len(), 1);

    let valid_cfg = r#"{"version":1}"#;
    assert!(PlayerConfig::parse(valid_cfg).is_ok());

    let valid_tt = "TIMETABLE 0 HOUR1 SLEEP // comment\nTIMETABLE 0 HOUR24 GO_HOME\n";
    assert!(Timetables::from_timetable(valid_tt).is_ok());

    let valid_obj = "\
        Add_Daily_Objective 0 ADULT\n\
        Add_Daily_Objective 0 UNHOUSED\n\
        Add_Daily_Objective 0 SENIOR_CITIZENS\n\
        Add_Daily_Objective 0 CHILDREN_SCHOOL\n\
        Add_Daily_Objective 0 TEENAGER_UNI\n\
        Add_Daily_Objective 0 TOURIST\n";
    assert!(DailyObjectives::from_timetable(valid_obj).is_ok());

    let mut all_texts = texts;
    for seed in [valid_map, valid_cfg, valid_tt, valid_obj] {
        for mutated in mutate_seed(seed.as_bytes(), &mut rng, 40) {
            all_texts.push(String::from_utf8_lossy(&mutated).into_owned());
        }
    }

    // Deeply nested JSON & large repeated lines.
    all_texts.push(format!(
        "{{\"version\":1,\"extensions\":{}{}}}",
        "{\"a\":".repeat(128),
        "0".to_string() + &"}".repeat(128)
    ));
    all_texts.push("Add_Daily_Objective 0 ADULT\n".repeat(40));
    all_texts.push("TIMETABLE 99999999999999999999 HOUR25 SLEEP\n".into());
    all_texts.push("InitialValue.AssociatePreference(LOW_CLASS_CHILD, 999);\n".into());
    all_texts.push("People.Welfare(AGE_CHILD, CLASS_LOW, NaN);\n".into());

    for text in &all_texts {
        let _ = parse_static_map(text);
        let _ = PlayerConfig::parse(text);
        let _ = PreferenceGroups::from_v14_defaults(text);
        let _ = Timetables::from_timetable(text);
        let _ = DailyObjectives::from_timetable(text);
        let _ = Welfare::from_v14_defaults(text);
        let _ = check_name(text);
        let _ = code_page(text);
    }

    // windows_1252 and decimal2 edge values.
    for ch in [
        '\0',
        '\x1f',
        ' ',
        '~',
        '\u{7f}',
        '\u{80}',
        '\u{a0}',
        '\u{20ac}',
        '\u{10ffff}',
    ] {
        let _ = windows_1252(ch);
    }
    for &bits in &INTERESTING_F32_BITS {
        let _ = decimal2(f32::from_bits(bits));
    }
    for v in [
        0.005f32,
        -0.005,
        1e16,
        1e17,
        -1e17,
        9.999_999e17,
        1e38,
        -1e38,
    ] {
        let _ = decimal2(v);
    }

    // Lua 4 parser / VM hardening (text-script interface, binary chunk rejection,
    // malformed syntax, embedded NULs, invalid UTF-8, deeply nested expressions).
    #[cfg(feature = "lua4")]
    {
        use openmt2001::lua4::Runtime;
        use openmt2001::player_script;

        let reg_fn = ["Frontend", ".RegisterPlayer"].concat();
        let lua_cases: Vec<Vec<u8>> = vec![
            Vec::new(),
            b"\x1bLuaQ\x00\x01\x04\x04\x04\x08\x00".to_vec(), // binary chunk must be rejected
            b"\x1b".to_vec(),
            b"\x00\x00\x00".to_vec(),
            b"z=1\x00bad".to_vec(),
            b"\xff\xfe\xfd\x80".to_vec(),
            format!("z={}1{}", "(".repeat(180), ")".repeat(180)).into_bytes(),
            format!("{} z=1 {}", "if 1 then ".repeat(120), "end ".repeat(120)).into_bytes(),
            "function z() return z() end; z()".as_bytes().to_vec(),
            "z=\"unterminated".as_bytes().to_vec(),
            format!("{reg_fn}(1/0, -1/0, 0/0, \"nan\")").into_bytes(),
            format!("{reg_fn}()").into_bytes(),
            format!("{reg_fn}(999999999999999999999, -999999999999999999999, 1e308, -1e308)")
                .into_bytes(),
        ];

        let mut rt = Runtime::new().expect("Lua 4 runtime initializes");
        for (i, src) in lua_cases.iter().enumerate() {
            let name = format!("adv_{i}");
            let _ = rt.script_buffer(&name, src);
            let _ = rt.execute(&name, src, &mut |_, _| Ok(None));
            let _ = player_script::evaluate(&name, src, i as i32);
        }

        // Random non-looping syntax garbage fed to Lua 4 lexer/parser.
        for i in 0..40 {
            let raw_len = 1 + rng.range(128);
            let mut raw = rng.random_vec(raw_len);
            // Keep first byte non-ESC on half the cases so the lexer actually parses them.
            if i % 2 == 0 && raw[0] == 27 {
                raw[0] = b' ';
            }
            let _ = rt.execute("fuzz_bin", &raw, &mut |_, _| Ok(None));
        }

        // Embedded NULs in Lua identifiers / names must return Err, never panic.
        assert!(rt.register("bad\0name", 1).is_err());
        assert!(rt.script_buffer("bad\0path", b"local a = 1").is_err());
        assert!(
            rt.execute("bad\0chunk", b"local a = 1", &mut |_, _| Ok(None))
                .is_err()
        );
    }

    assert!(
        start.elapsed().as_secs_f32() < 2.0,
        "text/config/script fuzz exceeded time budget: {:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------------
// 6. Audio / PCM WAV header parser
// ---------------------------------------------------------------------------

#[test]
fn adversarial_audio_parsers() {
    let start = Instant::now();
    let mut rng = Rng::new(0xa0d1_0000_0006);
    let generic = generic_binary_corpus(&mut rng);

    let wav_seed = seed_wav_mono16(&[0, 1000, -1000, i16::MAX, i16::MIN]);
    assert_eq!(mono16(&wav_seed).unwrap().len(), 5);

    let mut cases = generic;
    cases.extend(mutate_seed(&wav_seed, &mut rng, 120));

    // Explicit WAV header boundary witnesses: huge data lengths including
    // values that would wrap `44 + length` on 32-bit platforms.
    for &len in &INTERESTING_U32S {
        let mut buf = wav_seed.clone();
        buf[40..44].copy_from_slice(&len.to_le_bytes());
        cases.push(buf);
    }

    for bytes in &cases {
        let _ = mono16(bytes);
    }

    assert!(
        start.elapsed().as_secs_f32() < 2.0,
        "audio fuzz exceeded time budget: {:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------------
// 7. Multiplayer wire codec, command payloads, native command packets, chat ring
// ---------------------------------------------------------------------------

#[test]
fn adversarial_network_wire_and_command_packets() {
    let start = Instant::now();
    let mut rng = Rng::new(0x0e70_c0de_0007);
    let generic = generic_binary_corpus(&mut rng);

    let seed_frames = seed_wire_frames();
    for frame in &seed_frames {
        assert!(decode_wire(frame).is_ok());
    }

    let mut wire_cases = generic.clone();
    for frame in &seed_frames {
        wire_cases.extend(mutate_seed(frame, &mut rng, 40));
    }

    // Crafted OMT1 v2 frames for every tag 0..=40 with varied payload lengths and contents.
    for tag in 0u16..=40 {
        for payload_len in [0usize, 1, 2, 4, 8, 16, 48, 128, 260] {
            let mut frame = Vec::with_capacity(36 + payload_len);
            frame.extend_from_slice(b"OMT1");
            frame.extend_from_slice(&2u16.to_le_bytes()); // version 2
            frame.extend_from_slice(&tag.to_le_bytes());
            frame.extend_from_slice(&(payload_len as u32).to_le_bytes());
            frame.extend_from_slice(&[0x11; 16]); // session
            frame.extend_from_slice(&0u64.to_le_bytes()); // sequence
            frame.extend(rng.random_vec(payload_len));
            wire_cases.push(frame);
        }
    }

    // Oversized frame > MAX_FRAME and huge declared lengths.
    wire_cases.push(vec![0u8; MAX_FRAME + 16]);
    for &huge in &INTERESTING_U32S {
        let mut frame = seed_frames[0].clone();
        frame[8..12].copy_from_slice(&huge.to_le_bytes());
        wire_cases.push(frame);
    }

    let mut decoder = WireDecoder::new([0x42; 16]).expect("non-zero session");
    for bytes in &wire_cases {
        let _ = decode_wire(bytes);
        let _ = decoder.decode(bytes);
    }
    assert!(WireDecoder::new([0; 16]).is_err());

    // Command Request payload decoders (all gameplay command kinds + malformed sizes + NaN/Inf).
    let kinds = [
        0u32,
        0x09,
        0x0a,
        0x0f,
        0x10,
        0x11,
        0x12,
        0x13,
        0x15,
        0x16,
        0x18,
        0x1a,
        u32::MAX,
    ];
    for &kind in &kinds {
        for payload in generic.iter().take(80) {
            let req = WireRequest {
                serial: rng.next_u64(),
                owner: rng.next_u8() % 8,
                kind,
                payload: payload.clone(),
            };
            let _ = req.player_status_payload();
            let _ = req.player_removal_payload();
            let _ = req.demolition_payload();
            let _ = req.business_open_payload();
            let _ = req.conversion_payload();
            let _ = req.business_sale_payload();
            let _ = req.takeover_payload();
            let _ = req.terms_payload();
            let _ = req.event_card_payload();
            let _ = req.construction_payload();
            let _ = req.transfer_payload();
        }
    }

    // Direct native packet decoders: demolition (0x1c), business_open (0x24), construction (0x3c).
    let demo_seed = DemolitionCommand {
        category: 0,
        building: 1,
        amount: 100.0,
    }
    .packet();
    let mut open_seed = [0u8; 0x24];
    BusinessOpenCommand {
        kind: 0,
        building: 1,
        owner: 1,
        stock_argument: 0,
    }
    .write_packet(&mut open_seed);
    let cons_seed = ConstructionCommand {
        category: 0,
        rectangle: [0, 0, 1, 1],
        height: 1,
        kind: 0,
        business: 0,
        variation: 0,
        quality: 1,
        owner: 1,
        components: [10.0, 20.0, 30.0, 40.0],
    }
    .packet();

    for bytes in generic
        .iter()
        .chain(&mutate_seed(&demo_seed, &mut rng, 40))
        .chain(&mutate_seed(&open_seed, &mut rng, 40))
        .chain(&mutate_seed(&cons_seed, &mut rng, 40))
    {
        let _ = DemolitionCommand::from_packet(bytes);
        let _ = BusinessOpenCommand::from_packet(bytes);
        let _ = ConstructionCommand::from_packet(bytes);
    }

    // ChatRing bounds and NUL-termination handling.
    let slots =
        [[0u8; openmt2001::network::chat_ring::SLOT_BYTES]; openmt2001::network::chat_ring::SLOTS];
    for head in [i32::MIN, -1, 0, 10, 11, i32::MAX] {
        for tail in [i32::MIN, -1, 0, 10, 11, i32::MAX] {
            if let Ok(mut ring) = ChatRing::from_source(slots, head, tail) {
                let _ = ring.append452070(0, b"");
                let _ = ring.append452070(u32::MAX, &[b'a'; 300]);
                let _ = ring.append452070(SLOTS as u32, b"hi\0");
            }
        }
    }

    assert!(
        start.elapsed().as_secs_f32() < 2.0,
        "network fuzz exceeded time budget: {:?}",
        start.elapsed()
    );
}
