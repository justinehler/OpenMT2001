//! UI owner for v1.4 card/ledger cues and the auction ambient handle.
//! Original 4ad760 accepts a high-sound filename and five playback words.
use crate::audio_bus::effects::{Handle, Request as VoiceRequest};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{game_data::audio::AuctionVoice, pe::PeImage};
#[cfg(test)]
use rodio::Source;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub use openmt2001::audio_requests::gameplay::{
    Operation, Request, card_open_positive, enqueue, request,
};

#[derive(Clone, Default)]
pub struct Assets {
    weapon: Vec<f32>,
    spell: Vec<f32>,
    auction_murmur: Vec<f32>,
    positive_pluck: Vec<f32>,
    negative_boing: Vec<f32>,
    firework_launch1: Vec<f32>,
    firework_launch2: Vec<f32>,
    firework_echo_crackle: Vec<f32>,
    firework_echo_single: Vec<f32>,
    firework_whistle: Vec<f32>,
    auction_voices: Vec<[Vec<f32>; 3]>,
    auction_voice_names: Vec<[String; 3]>,
    auction_applause: Vec<f32>,
    buy: Vec<f32>,
    sell: Vec<f32>,
    ui_light_click: Vec<f32>,
    script_directory: PathBuf,
}

fn checked_name(image: &PeImage<'_>, address: u32, expected: &str) -> Result<(), String> {
    if image.at(address, expected.len() + 1)? != [expected.as_bytes(), &[0]].concat() {
        return Err(format!(
            "v1.4 gameplay sound string changed at {address:08x}"
        ));
    }
    Ok(())
}

pub fn pcm16(path: &Path) -> Result<Vec<f32>, String> {
    let path = crate::transport_audio::original_case_path(path)?;
    let bytes = openmt2001::stall::read(&path, openmt2001::stall_site!("scenario/audio file read"))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() < 44
        || &bytes[..4] != b"RIFF"
        || &bytes[8..12] != b"WAVE"
        || &bytes[12..16] != b"fmt "
        || u32::from_le_bytes(bytes[16..20].try_into().unwrap()) != 16
        || u16::from_le_bytes(bytes[20..22].try_into().unwrap()) != 1
        || u16::from_le_bytes(bytes[22..24].try_into().unwrap()) != 1
        || u32::from_le_bytes(bytes[24..28].try_into().unwrap()) != 22_050
        || u16::from_le_bytes(bytes[34..36].try_into().unwrap()) != 16
        || &bytes[36..40] != b"data"
    {
        return Err(format!(
            "{}: unsupported original gameplay PCM format",
            path.display()
        ));
    }
    let length = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    if length == 0 || !length.is_multiple_of(2) || bytes.len() < 44 + length {
        return Err(format!(
            "{}: invalid original gameplay PCM length",
            path.display()
        ));
    }
    Ok(bytes[44..44 + length]
        .chunks_exact(2)
        .map(|sample| f32::from(i16::from_le_bytes(sample.try_into().unwrap())) / 32768.)
        .collect())
}

impl Assets {
    pub fn load(image: &PeImage<'_>, installer: &Path) -> Result<Self, String> {
        use openmt2001::{executable::notice::State, game_data::audio::AUCTION_VOICES};
        let data = image.game_data()?;
        let report = data.capabilities();
        // Legacy effect names are still pending migration. Their failure must
        // not disable the independently discovered actor voice family.
        let mut assets = report
            .optional(
                "Gameplay sound effects",
                "gameplay resources",
                State::Missing,
                Self::load_effects(image, installer),
            )
            .unwrap_or_else(|| Self {
                script_directory: installer.content_join("Standard/sound/high"),
                ..Self::default()
            });
        if let Ok(voices) = data.get(AUCTION_VOICES) {
            let directory = installer
                .content_join("Standard/sound/high")
                .content_join("auction");
            let load = || -> Result<Vec<[Vec<f32>; 3]>, String> {
                voices
                    .rows
                    .iter()
                    .map(|row| {
                        Ok([
                            pcm16(&directory.content_join(&row[0]))?,
                            pcm16(&directory.content_join(&row[1]))?,
                            pcm16(&directory.content_join(&row[2]))?,
                        ])
                    })
                    .collect()
            };
            if let Some(samples) = report.optional(
                "Auction voices",
                "auction voice audio files",
                State::Missing,
                load(),
            ) {
                assets.auction_voices = samples;
                assets.auction_voice_names = voices.rows.to_vec();
            }
        }
        Ok(assets)
    }
    fn load_effects(image: &PeImage<'_>, installer: &Path) -> Result<Self, String> {
        checked_name(image, 0x5349ec, "weaponfired.wav")?;
        checked_name(image, 0x5349fc, "spell.wav")?;
        checked_name(image, 0x53c518, "auction\\auctionmurmer.wav")?;
        checked_name(image, 0x53c50c, "auction\\%s")?;
        checked_name(image, 0x53c6ec, "auction\\ambi_any_applausehigh.wav")?;
        checked_name(image, 0x5348e4, "Positivepluck.wav")?;
        checked_name(image, 0x5348f8, "Negativeboing.wav")?;
        for (address, name) in [
            (0x53a184, "launch1.wav"),
            (0x53a190, "echosingle.wav"),
            (0x53a1a0, "echocrackle.wav"),
            (0x53a1b0, "launch2.wav"),
            (0x53a1bc, "launchwhistle.wav"),
        ] {
            checked_name(image, address, name)?;
        }
        checked_name(image, 0x541cb4, "spot_any_buy.wav")?;
        checked_name(image, 0x541cc8, "spot_any_sell.wav")?;
        checked_name(image, 0x535870, "spot_any_ui_lightclick.wav")?;
        let directory = installer.content_join("Standard/sound/high");
        Ok(Self {
            weapon: pcm16(&directory.content_join("weaponfired.wav"))?,
            spell: pcm16(&directory.content_join("spell.wav"))?,
            auction_murmur: pcm16(&directory.content_join("auction/auctionmurmer.wav"))?,
            positive_pluck: pcm16(&directory.content_join("Positivepluck.wav"))?,
            negative_boing: pcm16(&directory.content_join("Negativeboing.wav"))?,
            firework_launch1: pcm16(&directory.content_join("launch1.wav"))?,
            firework_launch2: pcm16(&directory.content_join("launch2.wav"))?,
            firework_echo_crackle: pcm16(&directory.content_join("echocrackle.wav"))?,
            firework_echo_single: pcm16(&directory.content_join("echosingle.wav"))?,
            firework_whistle: pcm16(&directory.content_join("launchwhistle.wav"))?,
            auction_voices: Vec::new(),
            auction_voice_names: Vec::new(),
            auction_applause: pcm16(&directory.content_join("auction/ambi_any_applausehigh.wav"))?,
            buy: pcm16(&directory.content_join("spot_any_buy.wav"))?,
            sell: pcm16(&directory.content_join("spot_any_sell.wav"))?,
            ui_light_click: pcm16(&directory.content_join("spot_any_ui_lightclick.wav"))?,
            script_directory: directory,
        })
    }
}

pub struct Player {
    assets: Assets,
    bus: crate::audio_bus::Bus,
    one_shots: Vec<Handle>,
    ledger_cues: Vec<LedgerCue>,
    ui_click_cues: Vec<UiClickCue>,
    audio: crate::audio_bus::focus::SharedAudio,
    scripted: HashMap<String, Vec<f32>>,
    ambient: Option<(u32, Handle)>,
    firework_bursts: Vec<Handle>,
    firework_whistles: Vec<Handle>,
    auction_bid_sinks: [Option<Handle>; 6],
    auction_withdraw_sinks: [Option<Handle>; 6],
    next_handle: u32,
}

/// Raw original +438 source word remains separate from applied Sink gain.
struct LedgerCue {
    #[cfg(test)]
    source_level: i32,
    sink: Handle,
}

/// Raw UI source word, independent of the applied gain just like +438.
struct UiClickCue {
    #[cfg(test)]
    source_level: i32,
    sink: Handle,
}

/// 4ab420/4abad0: factor was already stored binary32 by 4aa750.
/// Only the fixed q60 ledger and q100 UI/card-open callers are qualified here.
/// No binary32 spill of q*c is allowed before the final combined store.
/// Each q*c needs at most 27 significant bits; multiplying a binary32 factor
/// needs at most 51, exact in f64. This is not a general raw32/x87 API.
fn fixed_cue_normalized(factor: f32, source_level: i32) -> f32 {
    crate::music_gain::source_normalized(factor, source_level)
}

fn play_bounded(
    audio: &crate::audio_bus::focus::SharedAudio,
    request: VoiceRequest<'_>,
    mixer: &rodio::mixer::Mixer,
    pool: &mut Vec<Handle>,
    capacity: usize,
    samples: Vec<f32>,
    gain: f32,
) -> bool {
    pool.retain(|sink| !sink.empty());
    if samples.is_empty() || pool.len() >= capacity {
        return false;
    }
    let Some(sink) = audio.effect(mixer, request, &samples, gain) else {
        return false;
    };
    pool.push(sink);
    true
}

fn replace_auction_voice(
    slot: &mut Option<Handle>,
    audio: &crate::audio_bus::focus::SharedAudio,
    request: VoiceRequest<'_>,
    mixer: Option<&rodio::mixer::Mixer>,
    samples: Vec<f32>,
    suppressed: bool,
    gain: f32,
) {
    // Native 465a8b/4647a5 release the previous retained handle before
    // testing panel+858. A muted callback still stops the earlier voice.
    if let Some(prior) = slot.take() {
        prior.stop();
    }
    if suppressed {
        return;
    }
    if let Some(mixer) = mixer {
        *slot = audio.effect(mixer, request, &samples, gain);
    }
}

impl Player {
    pub fn new(assets: Assets) -> Self {
        Self {
            assets,
            bus: crate::audio_bus::Bus::new(),
            one_shots: Vec::new(),
            ledger_cues: Vec::new(),
            ui_click_cues: Vec::new(),
            // Preserve the existing Player/Bus initial 100-percent policy.
            audio: crate::audio_bus::focus::SharedAudio::new(100, 100),
            scripted: HashMap::new(),
            ambient: None,
            firework_bursts: Vec::new(),
            firework_whistles: Vec::new(),
            auction_bid_sinks: std::array::from_fn(|_| None),
            auction_withdraw_sinks: std::array::from_fn(|_| None),
            next_handle: 1,
        }
    }

    fn mixer(&mut self) -> Option<&rodio::mixer::Mixer> {
        self.bus.combined_mixer()
    }
    fn voice(
        &mut self,
        name: &str,
        samples: &[f32],
        streamed: bool,
        looping: bool,
        unique: bool,
        gain: f32,
    ) -> Option<Handle> {
        if samples.is_empty() {
            return None;
        }
        let mixer = self.mixer()?.clone();
        self.audio.effect(
            &mixer,
            VoiceRequest {
                name,
                streamed,
                looping,
                unique,
            },
            samples,
            gain,
        )
    }
    pub fn bind_audio(&mut self, audio: crate::audio_bus::focus::SharedAudio) {
        self.audio = audio;
    }
    pub fn set_level(&mut self, effects: u8) {
        self.audio.set_effects(effects);
    }

    pub fn output_pending(&mut self) -> bool {
        self.bus.output_pending()
    }

    /// Both new and restored auction activation reach this UI-owned entry.
    pub fn enter_auction(
        &mut self,
        transport: &mut crate::transport_audio::Player,
    ) -> Result<u32, String> {
        // 464aaa -> 4af140 stops cached/streamed effects and clears city
        // owner slots before 464ac5 requests the murmur. Music is retained.
        transport.apply(crate::transport_audio::Operation::Reset);
        self.apply(Operation::Reset)?;
        self.ambient = None;
        self.apply(Operation::AuctionAmbientCreate)
    }

    pub fn apply(&mut self, operation: Operation) -> Result<u32, String> {
        self.one_shots.retain(|sink| !sink.empty());
        self.ledger_cues.retain(|cue| !cue.sink.empty());
        self.ui_click_cues.retain(|cue| !cue.sink.empty());
        match operation {
            Operation::StopResultFireworks => {
                for sink in self
                    .firework_bursts
                    .drain(..)
                    .chain(self.firework_whistles.drain(..))
                {
                    sink.stop();
                }
                Ok(0)
            }
            Operation::Reset => {
                self.audio.reset_effects();
                for cue in self.ui_click_cues.drain(..) {
                    cue.sink.stop();
                }
                for cue in self.ledger_cues.drain(..) {
                    cue.sink.stop();
                }
                for sink in self.one_shots.drain(..) {
                    sink.stop();
                }
                if let Some((_, sink)) = &self.ambient {
                    sink.stop();
                }
                for sink in self
                    .firework_bursts
                    .drain(..)
                    .chain(self.firework_whistles.drain(..))
                {
                    sink.stop();
                }
                for sink in self.auction_bid_sinks.iter_mut().filter_map(Option::take) {
                    sink.stop();
                }
                for sink in self
                    .auction_withdraw_sinks
                    .iter_mut()
                    .filter_map(Option::take)
                {
                    sink.stop();
                }
                Ok(0)
            }
            Operation::Targeted { actor_is_current } => {
                let samples = if actor_is_current {
                    self.assets.weapon.clone()
                } else {
                    self.assets.spell.clone()
                };
                let gain = self.audio.source_gain(100);
                let name = if actor_is_current {
                    "weaponfired.wav"
                } else {
                    "spell.wav"
                };
                if let Some(sink) = self.voice(name, &samples, true, false, false, gain) {
                    self.one_shots.push(sink);
                }
                // The 41bf6c caller discards the returned 4ad760 handle.
                Ok(0)
            }
            Operation::AuctionAmbientCreate => {
                if self.ambient.is_some() {
                    return Err("auction ambient handle already active".into());
                }
                let samples = self.assets.auction_murmur.clone();
                let gain = self.audio.source_gain(100);
                let Some(sink) = self.voice(
                    "auction\\auctionmurmer.wav",
                    &samples,
                    true,
                    true,
                    true,
                    gain,
                ) else {
                    return Ok(0);
                };
                let handle = self.next_handle;
                self.next_handle = handle
                    .checked_add(1)
                    .ok_or("auction ambient handle overflow")?;
                self.ambient = Some((handle, sink));
                Ok(handle)
            }
            Operation::AuctionAmbientRelease(handle) => {
                if handle == 0 {
                    return Ok(0);
                }
                let Some((stored, sink)) = self.ambient.take() else {
                    return Err("auction ambient handle missing".into());
                };
                if stored != handle {
                    self.ambient = Some((stored, sink));
                    return Err(format!(
                        "auction ambient handle {handle} does not match {stored}"
                    ));
                }
                sink.stop();
                Ok(0)
            }
            Operation::CardOpen { positive } => {
                let samples = if positive {
                    self.assets.positive_pluck.clone()
                } else {
                    self.assets.negative_boing.clone()
                };
                let factor = self.audio.factor();
                let name = if positive {
                    "Positivepluck.wav"
                } else {
                    "Negativeboing.wav"
                };
                let gain =
                    crate::music_gain::normalized_amplitude(fixed_cue_normalized(factor, 100));
                if let Some(sink) = self.voice(name, &samples, true, false, false, gain) {
                    self.one_shots.push(sink);
                }
                Ok(0)
            }
            Operation::ResultFirework(cue) => {
                use crate::result_presentation::fireworks::Cue;
                let (samples, source_level, whistle) = match cue {
                    Cue::Launch1 => (&self.assets.firework_launch1, 100, false),
                    Cue::Launch2 => (&self.assets.firework_launch2, 100, false),
                    Cue::EchoCrackle => (&self.assets.firework_echo_crackle, 100, false),
                    Cue::EchoSingle => (&self.assets.firework_echo_single, 100, false),
                    Cue::LaunchWhistle => (&self.assets.firework_whistle, 80, true),
                };
                let samples = samples.clone();
                let gain = self.audio.source_gain(source_level);
                let Some(mixer) = self.mixer().cloned() else {
                    return Ok(0);
                };
                let pool = if whistle {
                    &mut self.firework_whistles
                } else {
                    &mut self.firework_bursts
                };
                // 453290 scans six burst handles, 454965 scans four whistles;
                // the original reuses a slot when handle+42c reports inactive.
                // Sink::empty() is the available backend end-of-playback signal.
                let name = match cue {
                    Cue::Launch1 => "launch1.wav",
                    Cue::Launch2 => "launch2.wav",
                    Cue::EchoCrackle => "echocrackle.wav",
                    Cue::EchoSingle => "echosingle.wav",
                    Cue::LaunchWhistle => "launchwhistle.wav",
                };
                play_bounded(
                    &self.audio,
                    VoiceRequest {
                        name,
                        streamed: false,
                        looping: false,
                        unique: false,
                    },
                    &mixer,
                    pool,
                    if whistle { 4 } else { 6 },
                    samples,
                    gain,
                );
                Ok(0)
            }
            Operation::AuctionActor(cue) => {
                use crate::auction_scene::ActorCue;
                if self.assets.auction_voices.is_empty() && !matches!(cue, ActorCue::Applause) {
                    return Ok(0);
                }
                match cue {
                    ActorCue::Bid {
                        participant,
                        character,
                        suppressed,
                    } => {
                        let samples = self
                            .assets
                            .auction_voices
                            .get(character as usize)
                            .ok_or("Auction bid character outside original roster")?[0]
                            .clone();
                        let gain = self.audio.source_gain(100);
                        let mixer = self.mixer().cloned();
                        let slot = self
                            .auction_bid_sinks
                            .get_mut(participant as usize)
                            .ok_or("Auction bid participant outside original roster")?;
                        replace_auction_voice(
                            slot,
                            &self.audio,
                            VoiceRequest {
                                name: &format!(
                                    "auction\\{}",
                                    self.assets.auction_voice_names[character as usize]
                                        [AuctionVoice::Bid.index()]
                                ),
                                streamed: true,
                                looping: false,
                                unique: false,
                            },
                            mixer.as_ref(),
                            samples,
                            suppressed,
                            gain,
                        );
                    }
                    ActorCue::Withdraw {
                        participant,
                        character,
                        suppressed,
                    } => {
                        let samples = self
                            .assets
                            .auction_voices
                            .get(character as usize)
                            .ok_or("Auction withdraw character outside original roster")?[2]
                            .clone();
                        let gain = self.audio.source_gain(100);
                        let mixer = self.mixer().cloned();
                        let slot = self
                            .auction_withdraw_sinks
                            .get_mut(participant as usize)
                            .ok_or("Auction withdraw participant outside original roster")?;
                        replace_auction_voice(
                            slot,
                            &self.audio,
                            VoiceRequest {
                                name: &format!(
                                    "auction\\{}",
                                    self.assets.auction_voice_names[character as usize]
                                        [AuctionVoice::Withdraw.index()]
                                ),
                                streamed: true,
                                looping: false,
                                unique: true,
                            },
                            mixer.as_ref(),
                            samples,
                            suppressed,
                            gain,
                        );
                    }
                    ActorCue::Win { character } => {
                        let samples = self
                            .assets
                            .auction_voices
                            .get(character as usize)
                            .ok_or("Auction win character outside original roster")?[1]
                            .clone();
                        let gain = self.audio.source_gain(100);
                        if let Some(sink) = self.voice(
                            &format!(
                                "auction\\{}",
                                self.assets.auction_voice_names[character as usize]
                                    [AuctionVoice::Win.index()]
                            ),
                            &samples,
                            true,
                            false,
                            true,
                            gain,
                        ) {
                            self.one_shots.push(sink);
                        }
                    }
                    ActorCue::Applause => {
                        let samples = self.assets.auction_applause.clone();
                        let gain = self.audio.source_gain(100);
                        if let Some(sink) = self.voice(
                            "auction\\ambi_any_applausehigh.wav",
                            &samples,
                            true,
                            false,
                            true,
                            gain,
                        ) {
                            self.one_shots.push(sink);
                        }
                    }
                }
                Ok(0)
            }
            Operation::Script { name } => {
                if name.len() > 128
                    || !name.ends_with(".wav")
                    || !name.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
                    })
                    || name.contains("..")
                {
                    return Err("script sound name is outside original high-sound catalog".into());
                }
                if !self.scripted.contains_key(&name) {
                    let samples = pcm16(&self.assets.script_directory.content_join(&name))?;
                    self.scripted.insert(name.clone(), samples);
                }
                let samples = self.scripted.get(&name).unwrap().clone();
                let gain = self.audio.source_gain(100);
                if let Some(sink) = self.voice(&name, &samples, true, false, true, gain) {
                    self.one_shots.push(sink);
                }
                Ok(0)
            }
            Operation::Ledger { sale } => {
                let samples = if sale {
                    self.assets.sell.clone()
                } else {
                    self.assets.buy.clone()
                };
                let factor = self.audio.factor();
                let source_level = 60;
                let gain = crate::music_gain::normalized_amplitude(fixed_cue_normalized(
                    factor,
                    source_level,
                ));
                if let Some(sink) = self.voice(
                    if sale {
                        "spot_any_sell.wav"
                    } else {
                        "spot_any_buy.wav"
                    },
                    &samples,
                    false,
                    false,
                    true,
                    gain,
                ) {
                    self.ledger_cues.push(LedgerCue {
                        #[cfg(test)]
                        source_level,
                        sink,
                    });
                }
                Ok(0)
            }
            Operation::UiLightClick => {
                let samples = self.assets.ui_light_click.clone();
                let factor = self.audio.factor();
                let source_level = 100;
                let gain = crate::music_gain::normalized_amplitude(fixed_cue_normalized(
                    factor,
                    source_level,
                ));
                if let Some(sink) = self.voice(
                    "spot_any_ui_lightclick.wav",
                    &samples,
                    false,
                    false,
                    true,
                    gain,
                ) {
                    self.ui_click_cues.push(UiClickCue {
                        #[cfg(test)]
                        source_level,
                        sink,
                    });
                }
                Ok(0)
            }
        }
    }
}

#[cfg(test)]
fn synthetic_voice_names() -> Vec<[String; 3]> {
    (0..10)
        .map(|character| std::array::from_fn(|role| format!("invented_{character}_{role}.wav")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_actor_voices_preserve_available_applause() {
        let assets = Assets {
            auction_applause: vec![0.5; 8192],
            ..Assets::default()
        };
        let (mixer, _output) = rodio::mixer::mixer(1, 22_050);
        let mut player = Player::new(assets);
        player.bus.connect_test_output(&mixer, 1, 22_050);
        player
            .apply(Operation::AuctionActor(
                crate::auction_scene::ActorCue::Applause,
            ))
            .unwrap();
        assert_eq!(player.one_shots.len(), 1);
    }
    #[test]
    fn unavailable_actor_voices_skip_only_the_voice_request() {
        let mut player = Player::new(Assets::default());
        for cue in [
            crate::auction_scene::ActorCue::Bid {
                participant: 0,
                character: 0,
                suppressed: false,
            },
            crate::auction_scene::ActorCue::Withdraw {
                participant: 0,
                character: 0,
                suppressed: false,
            },
            crate::auction_scene::ActorCue::Win { character: 0 },
        ] {
            assert_eq!(player.apply(Operation::AuctionActor(cue)).unwrap(), 0);
        }
        assert!(player.auction_bid_sinks.iter().all(Option::is_none));
        assert!(player.auction_withdraw_sinks.iter().all(Option::is_none));
    }
    #[test]
    fn result_firework_voice_caps_and_whistle_gain_without_device() {
        let (mixer, mut output) = rodio::mixer::mixer(1, 22_050);
        mixer.add(rodio::source::Zero::new(1, 22_050));
        let audio = crate::audio_bus::focus::SharedAudio::new(100, 100);
        let mut bursts = Vec::new();
        for _ in 0..6 {
            assert!(play_bounded(
                &audio,
                VoiceRequest {
                    name: "test.wav",
                    streamed: true,
                    looping: false,
                    unique: false
                },
                &mixer,
                &mut bursts,
                6,
                vec![0.05; 64],
                1.
            ));
        }
        assert!(!play_bounded(
            &audio,
            VoiceRequest {
                name: "test.wav",
                streamed: true,
                looping: false,
                unique: false
            },
            &mixer,
            &mut bursts,
            6,
            vec![0.05; 64],
            1.
        ));
        assert_eq!(bursts.len(), 6);
        assert!(bursts.iter().all(|sink| sink.volume() == 1.));
        assert!(
            (0..512)
                .filter_map(|_| output.next())
                .any(|sample| sample > 0.)
        );
        for _ in 0..512 {
            output.next();
        }
        assert!(play_bounded(
            &audio,
            VoiceRequest {
                name: "test.wav",
                streamed: true,
                looping: false,
                unique: false
            },
            &mixer,
            &mut bursts,
            6,
            vec![0.05; 64],
            1.
        ));
        assert_eq!(bursts.len(), 1, "finished retained handles must recycle");

        let (mixer, mut output) = rodio::mixer::mixer(1, 22_050);
        mixer.add(rodio::source::Zero::new(1, 22_050));
        let mut whistles = Vec::new();
        for _ in 0..4 {
            assert!(play_bounded(
                &audio,
                VoiceRequest {
                    name: "test.wav",
                    streamed: true,
                    looping: false,
                    unique: false
                },
                &mixer,
                &mut whistles,
                4,
                vec![0.125; 64],
                0.8
            ));
        }
        assert!(!play_bounded(
            &audio,
            VoiceRequest {
                name: "test.wav",
                streamed: true,
                looping: false,
                unique: false
            },
            &mixer,
            &mut whistles,
            4,
            vec![0.125; 64],
            0.8
        ));
        assert!(whistles.iter().all(|sink| sink.volume() == 0.8));
        assert!(
            (0..512)
                .filter_map(|_| output.next())
                .any(|sample| sample > 0.)
        );
    }

    #[test]
    fn end_fireworks_preserves_unrelated_sound_then_reset_silences_it() {
        let (mixer, mut output) = rodio::mixer::mixer(1, 22_050);
        mixer.add(rodio::source::Zero::new(1, 22_050));
        for _ in 0..512 {
            assert_eq!(output.next(), Some(0.));
        }
        let samples = vec![0.5; 64];
        let make_sink = || {
            let sink = rodio::Sink::connect_new(&mixer);
            sink.append(
                rodio::buffer::SamplesBuffer::new(1, 22_050, samples.clone()).repeat_infinite(),
            );
            Handle::from(sink)
        };
        let assets = Assets {
            weapon: samples.clone(),
            spell: samples.clone(),
            auction_murmur: samples.clone(),
            positive_pluck: samples.clone(),
            negative_boing: samples.clone(),
            firework_launch1: samples.clone(),
            firework_launch2: samples.clone(),
            firework_echo_crackle: samples.clone(),
            firework_echo_single: samples.clone(),
            firework_whistle: samples.clone(),
            auction_voices: vec![[samples.clone(), samples.clone(), samples.clone()]; 10],
            auction_voice_names: synthetic_voice_names(),
            auction_applause: samples.clone(),
            buy: samples.clone(),
            sell: samples.clone(),
            ui_light_click: samples.clone(),
            script_directory: PathBuf::new(),
        };
        let mut player = Player::new(assets);
        player.one_shots.push(make_sink());
        player.ambient = Some((7, make_sink()));
        player.firework_bursts.push(make_sink());
        player.firework_whistles.push(make_sink());
        player.auction_bid_sinks[0] = Some(make_sink());
        player.auction_withdraw_sinks[0] = Some(make_sink());
        assert!(
            (0..512)
                .filter_map(|_| output.next())
                .any(|sample| sample > 0.)
        );
        assert_eq!(player.apply(Operation::StopResultFireworks).unwrap(), 0);
        assert!(player.firework_bursts.is_empty());
        assert!(player.firework_whistles.is_empty());
        assert_eq!(player.one_shots.len(), 1);
        assert!(!player.one_shots[0].empty());
        assert!(player.auction_bid_sinks[0].is_some());
        assert!(
            (0..8192)
                .filter_map(|_| output.next())
                .any(|sample| sample > 0.)
        );
        assert_eq!(player.apply(Operation::Reset).unwrap(), 0);
        let tail: Vec<_> = (0..8192).map(|_| output.next()).collect();
        assert!(
            tail[tail.len() - 1024..]
                .iter()
                .all(|sample| *sample == Some(0.))
        );
        assert!(player.one_shots.is_empty());
        assert!(player.firework_bursts.is_empty());
        assert!(player.firework_whistles.is_empty());
        assert!(player.auction_bid_sinks.iter().all(Option::is_none));
        assert!(player.auction_withdraw_sinks.iter().all(Option::is_none));
        assert_eq!(player.ambient.as_ref().map(|(handle, _)| *handle), Some(7));
        assert_eq!(
            player.apply(Operation::AuctionAmbientRelease(7)).unwrap(),
            0
        );
        assert!(player.ambient.is_none());
    }

    #[test]
    fn auction_withdraw_releases_prior_voice_before_sound_gate() {
        let (mixer, mut output) = rodio::mixer::mixer(1, 22_050);
        mixer.add(rodio::source::Zero::new(1, 22_050));
        let audio = crate::audio_bus::focus::SharedAudio::new(100, 100);
        let previous = rodio::Sink::connect_new(&mixer);
        previous
            .append(rodio::buffer::SamplesBuffer::new(1, 22_050, vec![0.5; 64]).repeat_infinite());
        let mut slot = Some(previous.into());
        assert!(
            (0..512)
                .filter_map(|_| output.next())
                .any(|sample| sample > 0.)
        );
        replace_auction_voice(
            &mut slot,
            &audio,
            VoiceRequest {
                name: "test.wav",
                streamed: true,
                looping: false,
                unique: false,
            },
            Some(&mixer),
            vec![0.25; 64],
            true,
            1.,
        );
        assert!(
            slot.is_none(),
            "native 4647a5 releases even when +858 suppresses the new voice"
        );
        let silent: Vec<_> = (0..8192).map(|_| output.next()).collect();
        assert!(
            silent[silent.len() - 1024..]
                .iter()
                .all(|sample| *sample == Some(0.))
        );
        replace_auction_voice(
            &mut slot,
            &audio,
            VoiceRequest {
                name: "test.wav",
                streamed: true,
                looping: false,
                unique: false,
            },
            Some(&mixer),
            vec![0.25; 64],
            false,
            1.,
        );
        assert!(slot.is_some());
        assert!(
            (0..512)
                .filter_map(|_| output.next())
                .any(|sample| sample > 0.)
        );
    }

    #[test]
    fn original_targeted_and_auction_sound_assets() {
        let (Some(exe), Some(suncols)) = (
            openmt2001::fixtures::optional("EXE"),
            openmt2001::fixtures::optional("SUNCOLS"),
        ) else {
            return;
        };
        let exe = std::fs::read(exe).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        let installer = Path::new(&suncols).parent().unwrap().parent().unwrap();
        let assets = Assets::load(&image, installer).unwrap();
        assert_eq!(assets.weapon.len(), 66_338);
        assert_eq!(assets.spell.len(), 58_768);
        assert_eq!(assets.auction_murmur.len(), 77_543);
        assert_eq!(assets.positive_pluck.len(), 22_435);
        assert_eq!(assets.negative_boing.len(), 12_436);
        assert_eq!(assets.firework_launch1.len(), 33_460);
        assert_eq!(assets.firework_launch2.len(), 18_859);
        assert_eq!(assets.firework_echo_crackle.len(), 71_417);
        assert_eq!(assets.firework_echo_single.len(), 41_307);
        assert_eq!(assets.firework_whistle.len(), 39_388);
        assert_eq!(assets.auction_voices.len(), 10);
        assert!(
            assets
                .auction_voices
                .iter()
                .all(|pair| pair.iter().all(|samples| !samples.is_empty()))
        );
        assert!(!assets.auction_applause.is_empty());
        // Branch-specific filename pushes converge on 453c1c; 4549a9 is
        // the kind-3 emitter whistle. All are original high-sound assets.
        for (address, name) in [
            (0x453546, 0x53a1b0u32),
            (0x453754, 0x53a1a0),
            (0x45395e, 0x53a190),
            (0x453c12, 0x53a184),
            (0x45499f, 0x53a1bc),
        ] {
            let push = image.at(address, 5).unwrap();
            assert_eq!(push[0], 0x68);
            assert_eq!(u32::from_le_bytes(push[1..5].try_into().unwrap()), name);
        }
        for call_address in [0x453c1c, 0x4549a9] {
            let call = image.at(call_address, 5).unwrap();
            assert_eq!(call[0], 0xe8);
            assert_eq!(
                (call_address + 5)
                    .wrapping_add_signed(i32::from_le_bytes(call[1..5].try_into().unwrap())),
                0x4ad760
            );
        }
        assert!(card_open_positive(&image, 1).unwrap());
        assert!(card_open_positive(&image, 65).unwrap());
        assert!(!card_open_positive(&image, 10).unwrap());
        // 41b443 compares the fourth 32-bit word of 20-byte card rows.
        let pushes = image.at(0x41b436, 6).unwrap();
        for opcode in [0, 2, 4] {
            assert_eq!(pushes[opcode], 0x6a);
        }
        let compare = image.at(0x41b443, 8).unwrap();
        assert_eq!(compare[0], 0x83);
        assert_eq!(compare[1] & 0xf8, 0x38); // CMP group, variable address operands
        assert_eq!(compare[1] & 7, 4); // SIB addressing form
        assert_eq!(compare[2] & 7, 5); // disp32, variable index and scale
        for (push, name) in [(0x41b44d, 0x5348f8u32), (0x41b45d, 0x5348e4)] {
            let instruction = image.at(push, 5).unwrap();
            assert_eq!(instruction[0], 0x68);
            assert_eq!(
                u32::from_le_bytes(instruction[1..5].try_into().unwrap()),
                name
            );
        }
        for call_address in [0x41b457, 0x41b467] {
            let call = image.at(call_address, 5).unwrap();
            assert_eq!(call[0], 0xe8);
            assert_eq!(
                (call_address + 5)
                    .wrapping_add_signed(i32::from_le_bytes(call[1..5].try_into().unwrap())),
                0x4ad760
            );
        }
        assert!(!assets.buy.is_empty() && !assets.sell.is_empty());
        // The supplied RIFF has 562 PCM data bytes (281 samples) followed by
        // a separate LIST chunk; playback must stop at the data chunk.
        assert_eq!(assets.ui_light_click.len(), 281);
        for address in [0x42f33e, 0x42ca30, 0x4433e8] {
            let push = image.at(address, 5).unwrap();
            assert_eq!(push[0], 0x68);
            assert_eq!(u32::from_le_bytes(push[1..5].try_into().unwrap()), 0x535870);
        }
        for (address, name_address) in [(0x48a5f0, 0x541cc8u32), (0x48a627, 0x541cb4)] {
            let push = image.at(address, 5).unwrap();
            assert_eq!(push[0], 0x68);
            assert_eq!(
                u32::from_le_bytes(push[1..5].try_into().unwrap()),
                name_address
            );
        }
        assert!(
            pcm16(&assets.script_directory.join("harpstrum.wav"))
                .unwrap()
                .len()
                > 20_000
        );
        // 464abb names auction murmur and 464ac5 calls 4ad760.
        assert_eq!(image.at(0x464abb, 1).unwrap(), &[0x68]);
        assert_eq!(
            u32::from_le_bytes(image.at(0x464abc, 4).unwrap().try_into().unwrap()),
            0x53c518
        );
        let call = image.at(0x464ac5, 5).unwrap();
        assert_eq!(call[0], 0xe8);
        assert_eq!(
            0x464aca_u32.wrapping_add_signed(i32::from_le_bytes(call[1..5].try_into().unwrap())),
            0x4ad760
        );
    }
}

#[cfg(test)]
mod portable_pcm_tests {
    use super::pcm16;

    #[test]
    fn original_pcm_loads_despite_filename_case() {
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("TEST_SCRATCH");
        let root = scratch_root.0.clone();
        let mut wav = vec![0u8; 46];
        wav[..4].copy_from_slice(b"RIFF");
        wav[4..8].copy_from_slice(&38u32.to_le_bytes());
        wav[8..12].copy_from_slice(b"WAVE");
        wav[12..16].copy_from_slice(b"fmt ");
        wav[16..20].copy_from_slice(&16u32.to_le_bytes());
        wav[20..22].copy_from_slice(&1u16.to_le_bytes());
        wav[22..24].copy_from_slice(&1u16.to_le_bytes());
        wav[24..28].copy_from_slice(&22050u32.to_le_bytes());
        wav[28..32].copy_from_slice(&44100u32.to_le_bytes());
        wav[32..34].copy_from_slice(&2u16.to_le_bytes());
        wav[34..36].copy_from_slice(&16u16.to_le_bytes());
        wav[36..40].copy_from_slice(b"data");
        wav[40..44].copy_from_slice(&2u32.to_le_bytes());
        wav[44..46].copy_from_slice(&16384i16.to_le_bytes());
        std::fs::write(root.join("positivepluck.wav"), wav).unwrap();
        assert_eq!(pcm16(&root.join("Positivepluck.wav")).unwrap(), vec![0.5]);
        assert!(pcm16(&root.join("absent.wav")).is_err());
    }
}

// Bounded software-mixer regressions; no hardware output is opened.
#[cfg(test)]
mod ledger_gain_tests {
    include!("gameplay_sound_ledger_gain_tests.rs");
}

// UI-click-only actual-owner regressions; no device is opened.
#[cfg(test)]
mod ui_click_gain_tests {
    include!("gameplay_sound_ui_click_gain_tests.rs");
}

#[cfg(test)]
mod card_open_gain_tests {
    include!("gameplay_sound_card_open_gain_tests.rs");
}

#[cfg(test)]
mod focus_tests {
    include!("gameplay_sound_focus_tests.rs");
}

#[cfg(test)]
mod auction_entry_tests {
    include!("gameplay_sound_auction_entry_tests.rs");
}
