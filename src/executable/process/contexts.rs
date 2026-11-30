//! Process reference metadata: addresses and digests of 192-byte code contexts.
//! Relocation operands and relative-transfer encodings are masked. No payloads.

use super::{Anchor, KnownCode};

pub(super) const ANCHORS: &[Anchor] = &[
    Anchor {
        root: 0,
        operand: 0x491721,
        adjust: 0,
        digest: digest("a4d5ea69a7431703531053e93df85ff93f59486e4985b9051ee0369695c43bdf"),
    },
    Anchor {
        root: 0,
        operand: 0x4ba6d8,
        adjust: 0,
        digest: digest("4f9ec5ff68af4d7012fc76052609cdf79ecfc4b5e98002b623cb13cbe8d5aa66"),
    },
    Anchor {
        root: 1,
        operand: 0x415706,
        adjust: 0,
        digest: digest("bde89daf02abea477c164e8428e679a92926154958e762887088be0951a1bed8"),
    },
    Anchor {
        root: 1,
        operand: 0x4c75d4,
        adjust: 0,
        digest: digest("7db61b4057f03fe0fa04db7a40e76b75351308efea659deab7c319bc0f45b77c"),
    },
    Anchor {
        root: 2,
        operand: 0x434b8f,
        adjust: 0,
        digest: digest("c9a8798d3b28d27134c71b42fcea897a08533d22737c06df110b0637b311d39e"),
    },
    Anchor {
        root: 2,
        operand: 0x4c766c,
        adjust: 0,
        digest: digest("5ce6c83ca5cc4b67cb6e2ff2a7961120dd2943646e5045441fbf586537e8ca57"),
    },
    Anchor {
        root: 3,
        operand: 0x4ba764,
        adjust: 0,
        digest: digest("7178fc9f70bee857526460d73bffa7cb2313d31cc875a234648c026bcd0331e5"),
    },
    Anchor {
        root: 4,
        operand: 0x43c0c3,
        adjust: 0,
        digest: digest("0fbbce39d812cb1019e2b9e536b6f5cab47746d4b6d91fb6ef083932e1818ea5"),
    },
    Anchor {
        root: 4,
        operand: 0x4ba5ec,
        adjust: 0,
        digest: digest("49902a9b85f634e31a86e7e8289fb6faa4a0a46e1abb706a8500e2fa7d0227b8"),
    },
    Anchor {
        root: 5,
        operand: 0x41426d,
        adjust: 0,
        digest: digest("0d2f7a570fe063cd1993134767c9cc3047ddf961686501049c1f2b5782ab72f1"),
    },
    Anchor {
        root: 5,
        operand: 0x4d7fb2,
        adjust: 0,
        digest: digest("2dcf787d33727fc9c808b446e9fc6c0a4f7d200c1096410b1a4a1d0b3ad8643a"),
    },
    Anchor {
        root: 6,
        operand: 0x41a99e,
        adjust: 0,
        digest: digest("a0150718d3117039caf4ce5ce1309d9393222d4f97aebd5f9ecf1eb4f88dfab4"),
    },
    Anchor {
        root: 6,
        operand: 0x4dba27,
        adjust: 0,
        digest: digest("43e3474cc8f7bcae35a3a3a5fb3063d0b6d839a592f4b6ba257927892393e250"),
    },
    Anchor {
        root: 7,
        operand: 0x48205f,
        adjust: 0,
        digest: digest("ab1977719d04df6532c0bf605b32afa89b76a6707bd03a2de0d23d709b14bb3d"),
    },
    Anchor {
        root: 7,
        operand: 0x4dba62,
        adjust: 0,
        digest: digest("ccea34e7e55c3d62e418a7e7546d282febafd15b497b4cf6b9cabe1bc65d06d1"),
    },
    Anchor {
        root: 8,
        operand: 0x43dee2,
        adjust: 0,
        digest: digest("b219d40d97c70a2e49d0c3348e85942f70714bb6ecb6a777523a81cfacbb59eb"),
    },
    Anchor {
        root: 8,
        operand: 0x4dba3e,
        adjust: 0,
        digest: digest("207560e3c34ffc5f2064b5fd711541353731780404c6dd150f0a5b82cce1006a"),
    },
    Anchor {
        root: 9,
        operand: 0x4c3070,
        adjust: 0,
        digest: digest("293e2ea088bdcf5ccbb62caa097733aa0295a91f531b5383e00302fa6e889202"),
    },
    Anchor {
        root: 9,
        operand: 0x4dba2d,
        adjust: 0,
        digest: digest("e047a979a3dd971632d225fb1e9b0f0cab019beae6d12b40318623d5e88a3bc4"),
    },
    Anchor {
        root: 10,
        operand: 0x451eaf,
        adjust: 0,
        digest: digest("55db612f43d3801c7120ca35a94efc706678da2bcaf09df4b32b92b3117e338a"),
    },
    Anchor {
        root: 10,
        operand: 0x4c8530,
        adjust: 0,
        digest: digest("4431582bffd15304d57dc20e2b8431941fa6354012a159f0d0357836981529a5"),
    },
    Anchor {
        root: 11,
        operand: 0x4824b0,
        adjust: 0,
        digest: digest("864f53a9edf10bc7f1bf2005521544e49df01d4289680f258e52ec068ffef8c1"),
    },
    Anchor {
        root: 11,
        operand: 0x4c684c,
        adjust: 0,
        digest: digest("b8be0e42f1b569ee78cf5df90452b58fe54523a82a7c958c1781eb87861bd029"),
    },
    Anchor {
        root: 12,
        operand: 0x42ea74,
        adjust: 0,
        digest: digest("2a347b07e4206ca37587ace606968a274977ecee9748c4d9100d4f46de4feef7"),
    },
    Anchor {
        root: 12,
        operand: 0x4ba9bf,
        adjust: 0,
        digest: digest("cc57c58d9d578e2dc925e9715bb3dbb11062b9c1df4debe2ace6deed51a78dde"),
    },
    Anchor {
        root: 13,
        operand: 0x4ba6b3,
        adjust: 0,
        digest: digest("3e604e9fd346d3f2af5c609db1b718e6b049db3e4fdb4368cb3e32b7830414e1"),
    },
    Anchor {
        root: 13,
        operand: 0x4c2bdd,
        adjust: 0,
        digest: digest("bbe3a2a338dba59d4c2dc3ef2270b45d556dcab78db4cdaadc78deaa948f01c6"),
    },
    Anchor {
        root: 14,
        operand: 0x4ba6b8,
        adjust: 0,
        digest: digest("f84f1afc2dce07a6f9190a7a89fbf98c308881bb6665a1c6f49dd9586f730de3"),
    },
    Anchor {
        root: 15,
        operand: 0x435211,
        adjust: 0,
        digest: digest("cd7236bfde3d820760ca33fa791498b97a80b9e0bdbfaced4942c93dc3fcfc69"),
    },
    Anchor {
        root: 15,
        operand: 0x4ad02d,
        adjust: 0,
        digest: digest("18a88760753e1f10148130e9b70af95e42a11f7bb297d0fe649709cbfdd8c39a"),
    },
    Anchor {
        root: 16,
        operand: 0x4a97e0,
        adjust: -1,
        digest: digest("b7f005d0d7745b53dbcb03c6164148aa3eee38c9abcb051f20c3afdf7807194e"),
    },
    Anchor {
        root: 16,
        operand: 0x4ba4a0,
        adjust: 0,
        digest: digest("409aaeaa659412dcff0b656ae11adc69b3cbdd98e8bab9b1095a6fe3f739c7fc"),
    },
    Anchor {
        root: 17,
        operand: 0x41da1a,
        adjust: -8,
        digest: digest("d35a9fc8959806f22d60e145588a82ca8b81d6dd200dfbcc9d8b48a34b884de5"),
    },
    Anchor {
        root: 17,
        operand: 0x4dab63,
        adjust: 0,
        digest: digest("7f26ab27790daa1d8e7cd08e744f59e6d66d5fd8e7b7443bb5f17c6716127969"),
    },
    Anchor {
        root: 18,
        operand: 0x415d0d,
        adjust: 377,
        digest: digest("0da7a3c486e6566a47972cb01f0bb7a981483a2cdc4af228a7887383782c3abe"),
    },
    Anchor {
        root: 18,
        operand: 0x4c2a22,
        adjust: 377,
        digest: digest("6ff8b52283a96e67bdb91fc8b69ceeda3c372e419d85cedcfb0d7de383a505ff"),
    },
    Anchor {
        root: 19,
        operand: 0x4ba5f9,
        adjust: 0,
        digest: digest("9dd0fecc08c32a3b67550cd1fd7ad3f1ee3632d494b97593eee75cfcfc1d5fd5"),
    },
    Anchor {
        root: 19,
        operand: 0x4c7dea,
        adjust: 0,
        digest: digest("d38a804bdaa9bdb1adb7c291289e23df3a122be88f6942339ad5a61b9d1c910e"),
    },
    Anchor {
        root: 20,
        operand: 0x4b2b7d,
        adjust: 0,
        digest: digest("ab6bf57c828f38f1174329a837a89733a12e8405486cd6d527a78ba28948fa7c"),
    },
    Anchor {
        root: 20,
        operand: 0x4c6aef,
        adjust: 0,
        digest: digest("724110c05636ec41020ca6d022480dd708ec5433a9f35af213ebe51daad7ddb5"),
    },
    Anchor {
        root: 21,
        operand: 0x415713,
        adjust: -409,
        digest: digest("7619a8f29ab34843b4f7fda223640ad42804a656a719b42f6f0a5f8b0a89718b"),
    },
    Anchor {
        root: 21,
        operand: 0x5001c5,
        adjust: -40,
        digest: digest("78d2bb6a7565c455f9ce91de1f3faa52f1d93b3ceeda6968e14871091122f345"),
    },
];

pub(super) const fn digest(hex: &str) -> [u8; 32] {
    let bytes = hex.as_bytes();
    let mut out = [0; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = (nibble(bytes[2 * i]) << 4) | nibble(bytes[2 * i + 1]);
        i += 1;
    }
    out
}

const fn nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        _ => panic!("invalid context digest"),
    }
}

// Whole initialized code-section fingerprints and native field addresses only.
// These shortcuts also work when a copy's base-relocation directory is stripped.
pub(super) const KNOWN_CODE: &[KnownCode] = &[
    KnownCode {
        start: 0x401000,
        len: 1_187_840,
        digest: digest("ea04eb7860bec4fab2c3a5230835a2ba5c086cecc9afc6b85d27c6bb0fa475c8"),
        fields: [
            0x89f5d1, 0x89f5dd, 0x89f5d4, 0x8e9cae, 0x8e9cb0, 0x928ccd, 0x90daa8, 0x90daa9,
            0x90daaa, 0x90dab0, 0x92164c, 0x89f8e4, 0x820328, 0x8e9cbc, 0x8e9cc0, 0x89c452,
            0x89f5d2, 0x89f4e8, 0x89c619, 0x89f58c, 0x89f4f5, 0x9296d0,
        ],
    },
    KnownCode {
        start: 0x401000,
        len: 1_196_032,
        digest: digest("27c835cb2e59a8a13543619be3bec38df4ce257a4785de0f1e9faea8f1caaead"),
        fields: [
            0x8b23b9, 0x8b23c5, 0x8b23bc, 0x8fca96, 0x8fca98, 0x93bbb9, 0x920888, 0x920889,
            0x92088a, 0x920890, 0x93442c, 0x8b26cc, 0x822d38, 0x8fcaa4, 0x8fcaa8, 0x8af23a,
            0x8b23ba, 0x8b22d0, 0x8af401, 0x8b2374, 0x8b22dd, 0x93c5c0,
        ],
    },
    // 1.0 and 1.2: the code contexts above find only part of these roots, so
    // their whole code sections carry the full set.
    KnownCode {
        start: 0x401000,
        len: 1_150_976,
        digest: digest("1c4c4beedb5cb36ef19684c00dc682bed4b9a937078b4e8e4312c3d8b071507c"),
        fields: [
            0x873931, 0x87393d, 0x873934, 0x8be00e, 0x8be010, 0x8fc3c5, 0x8e1db8, 0x8e1db9,
            0x8e1dba, 0x8e1dc0, 0x8f595c, 0x873c40, 0x80f008, 0x8be014, 0x8be018, 0x870b51,
            0x873932, 0x873848, 0x870d01, 0x8738ec, 0x873855, 0x8fc980,
        ],
    },
    KnownCode {
        start: 0x401000,
        len: 1_155_072,
        digest: digest("780c7f65b57b011e889e4e04790f7c96bac8cdbac4dd2df0204d0d013338d672"),
        fields: [
            0x878df9, 0x878e05, 0x878dfc, 0x8c34d6, 0x8c34d8, 0x9018b5, 0x8e7288, 0x8e7289,
            0x8e728a, 0x8e7290, 0x8fae2c, 0x87910c, 0x812590, 0x8c34e4, 0x8c34e8, 0x875c7a,
            0x878dfa, 0x878d10, 0x875e41, 0x878db4, 0x878d1d, 0x901e70,
        ],
    },
];
