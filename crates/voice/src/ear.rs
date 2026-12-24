//! What a call hears: Nemo's own voice taken out of the microphone's sound, and the rest cut where the person has
//! finished. All of it at 16 kHz, a hundredth of a second at a time.

use std::collections::VecDeque;

use anyhow::{Result, anyhow};
use realfft::{RealFftPlanner, num_complex::Complex};
use sonora::{
    AudioProcessing, Config, StreamConfig,
    config::{EchoCanceller, HighPassFilter},
};

const RATE: usize = crate::resample::MODEL_RATE as usize;
/// Samples taken at a time.
pub(crate) const STEP: usize = RATE / 100;
const fn ms(ms: usize) -> usize {
    ms * RATE / 1000
}

/// The microphone is heard this much later than it could be, so that what the speakers played is always known first.
const BEHIND: usize = ms(100);
/// How long after the played sound the canceller is given its echo: with less or much more, it finds it badly.
const APART: usize = ms(40);
/// The echo looked for: from this much before the played sound (the two are counted apart) to this much after.
const EARLIEST: usize = ms(60);
const LATEST: usize = ms(600);
const COMPARED: usize = RATE;
const FFT: usize = 32_768;
/// How far above the rest an echo stands out, when there is one.
const CLEAR: f32 = 9.;

/// How much later than the played sound the microphone gets it, counted from `-EARLIEST`; None when nothing stands
/// out. Both end at the same moment.
fn echo_delay(played: &[f32], heard: &[f32]) -> Option<usize> {
    let (span, range) = (EARLIEST + LATEST, EARLIEST + LATEST);
    let played = &played[played.len().checked_sub(COMPARED + span)?..];
    let heard = &heard[heard.len().checked_sub(COMPARED)?..];
    let power = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32;
    if power(played) < 1e-6 || power(heard) < 1e-8 {
        return None;
    }
    let mut planner = RealFftPlanner::<f32>::new();
    let (there, back) = (planner.plan_fft_forward(FFT), planner.plan_fft_inverse(FFT));
    let spectrum = |sound: &[f32], from: usize| {
        let mut time = vec![0.; FFT];
        time[from..from + sound.len()].copy_from_slice(sound);
        let mut out = there.make_output_vec();
        there.process(&mut time, &mut out).ok()?;
        Some(out)
    };
    // Placed so that an echo as early as can be is at 0.
    let a = spectrum(played, 0)?;
    let mut b = spectrum(heard, span + EARLIEST)?;
    for (i, (x, y)) in a.iter().zip(&mut b).enumerate() {
        let both = *y * x.conj();
        let size = both.norm();
        let hz = i * RATE / FFT;
        *y = if (200..4_000).contains(&hz) && size > 1e-12 {
            both / size
        } else {
            Complex::new(0., 0.)
        };
    }
    let mut alike = vec![0.; FFT];
    back.process(&mut b, &mut alike).ok()?;
    let alike = &alike[..range];
    let (at, peak) = (alike.iter().map(|v| v.abs()).enumerate())
        .fold((0, 0.), |best, now| if now.1 > best.1 { now } else { best });
    (peak > CLEAR * power(alike).sqrt()).then_some(at)
}

/// Whether Nemo's voice comes back through the microphone.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Echo {
    /// Until this is known, what comes while Nemo speaks isn't listened to: it could be Nemo.
    #[default]
    Unknown,
    /// As with headphones.
    None,
    /// This much after it is played, counted from `-EARLIEST`.
    After(usize),
}

/// Compared every quarter of a second in which Nemo speaks, until known, then less often: speakers can change.
const OFTEN: usize = 25;
const SELDOM: usize = 200;
/// Without an echo in this many comparisons, there is none.
const NONE_AFTER: usize = 8;

struct Canceller {
    apm: AudioProcessing,
    echo: Echo,
    /// Found once, waiting for a second time.
    maybe: Option<usize>,
    missed: usize,
    since: usize,
    played: VecDeque<f32>,
    heard: VecDeque<f32>,
}

impl Canceller {
    fn new(echo: Echo) -> Self {
        let mono = StreamConfig::new(RATE as u32, 1);
        Self {
            apm: AudioProcessing::builder()
                .config(Config {
                    echo_canceller: Some(EchoCanceller::default()),
                    high_pass_filter: Some(HighPassFilter::default()),
                    ..Default::default()
                })
                .capture_config(mono)
                .render_config(mono)
                .build(),
            echo,
            maybe: None,
            missed: 0,
            since: 0,
            played: vec![0.; COMPARED + EARLIEST + LATEST + BEHIND].into(),
            heard: vec![0.; COMPARED.max(BEHIND + STEP)].into(),
        }
    }

    fn look(&mut self) {
        self.since += 1;
        let every = if self.echo == Echo::Unknown {
            OFTEN
        } else {
            SELDOM
        };
        if self.since < every || !loud(self.played.iter().rev().take(COMPARED)) {
            return;
        }
        self.since = 0;
        let found = echo_delay(self.played.make_contiguous(), self.heard.make_contiguous());
        let Some(at) = found else {
            self.missed += 1;
            if self.echo == Echo::Unknown && self.missed >= NONE_AFTER {
                self.echo = Echo::None;
            }
            return;
        };
        self.missed = 0;
        if let Echo::After(known) = self.echo
            && known.abs_diff(at) < ms(10)
        {
            self.maybe = None;
        } else if self.maybe.is_some_and(|m| m.abs_diff(at) < ms(5)) {
            self.echo = Echo::After(at);
            self.maybe = None;
        } else {
            self.maybe = Some(at);
        }
    }

    /// The microphone's sound without Nemo's voice, `BEHIND` late.
    fn clean(&mut self, played: &[f32; STEP], heard: &[f32; STEP]) -> Result<[f32; STEP]> {
        for (kept, new) in [(&mut self.played, played), (&mut self.heard, heard)] {
            kept.drain(..STEP);
            kept.extend(new);
        }
        self.look();
        let ago = |kept: &VecDeque<f32>, samples: usize| {
            let from = kept.len() - STEP - samples;
            let mut out = [0.; STEP];
            for (to, from) in out.iter_mut().zip(kept.range(from..)) {
                *to = *from;
            }
            out
        };
        let after = match self.echo {
            Echo::After(at) => at,
            _ => EARLIEST,
        };
        // An echo that comes at `after - EARLIEST` is wanted `APART` after its sound.
        let far = ago(&self.played, BEHIND + after - EARLIEST - APART);
        let near = ago(&self.heard, BEHIND);
        let mut out = [0.; STEP];
        let mut nothing = [0.; STEP];
        (self.apm.process_render_f32(&[&far], &mut [&mut nothing]))
            .and_then(|()| self.apm.process_capture_f32(&[&near], &mut [&mut out]))
            .map_err(|_| anyhow!("The microphone's sound can't be used"))?;
        Ok(out)
    }
}

/// Whether something can be heard in this.
fn loud<'a>(sound: impl Iterator<Item = &'a f32>) -> bool {
    sound.fold(0f32, |most, s| most.max(s.abs())) > 0.005
}

const LOOK: usize = 256;
const LIKELY: f32 = 0.5;
const UNLIKELY: f32 = 0.35;
/// Looks with a voice, among the last ones, for someone to be speaking: a tenth of a second, or a quarter over Nemo.
const STARTS: (usize, usize) = (6, 8);
const STARTS_OVER: (usize, usize) = (15, 19);
/// Kept from before the voice was sure.
const BEFORE: usize = ms(500);
/// This long without a voice, the person has finished.
const ENDS: usize = ms(700);
/// This long, they may have finished: what they said so far can be recognised already.
const PAUSES: usize = ms(200);
/// A turn is cut here: the models take a minute at most.
const LONGEST: usize = ms(50_000);

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Heard {
    /// Someone began to speak.
    Voice,
    /// They paused: they may have finished.
    Pause,
    /// All they said, now that they have finished.
    Turn(Vec<f32>),
}

pub(crate) struct Ear {
    canceller: Canceller,
    detector: earshot::Detector,
    sound: Vec<f32>,
    looked: usize,
    voiced: VecDeque<bool>,
    quiet: usize,
    paused: bool,
    speaking: bool,
}

impl Ear {
    /// `echo`: as found in an earlier call.
    pub(crate) fn new(echo: Echo) -> Self {
        Self {
            canceller: Canceller::new(echo),
            detector: earshot::Detector::default(),
            sound: Vec::new(),
            looked: 0,
            voiced: VecDeque::new(),
            quiet: 0,
            paused: false,
            speaking: false,
        }
    }
    pub(crate) fn echo(&self) -> Echo {
        self.canceller.echo
    }
    /// The turn so far, while someone is speaking.
    pub(crate) fn so_far(&self) -> &[f32] {
        &self.sound
    }
    pub(crate) fn paused(&self) -> bool {
        self.paused
    }
    pub(crate) fn speaking(&self) -> bool {
        self.speaking
    }

    /// Takes what the speakers played and what the microphone got in the same hundredth of a second.
    pub(crate) fn hear(
        &mut self,
        played: &[f32; STEP],
        heard: &[f32; STEP],
    ) -> Result<Option<Heard>> {
        let mut clean = self.canceller.clean(played, heard)?;
        let recent = LATEST + BEHIND;
        let over = loud(self.canceller.played.iter().rev().take(recent));
        if over && self.canceller.echo == Echo::Unknown && !self.speaking {
            clean = [0.; STEP];
        }
        self.sound.extend(clean);
        let mut event = None;
        while self.sound.len() - self.looked >= LOOK {
            let look = &self.sound[self.looked..self.looked + LOOK];
            let voice = self.detector.predict(look).as_f32();
            self.looked += LOOK;
            if self.speaking {
                let still = voice > UNLIKELY;
                self.quiet = if still { 0 } else { self.quiet + LOOK };
                if self.quiet >= ENDS || self.sound.len() >= LONGEST {
                    (self.speaking, self.paused) = (false, false);
                    self.voiced.clear();
                    self.looked = 0;
                    event = Some(Heard::Turn(std::mem::take(&mut self.sound)));
                    break;
                }
                let paused = self.quiet >= PAUSES;
                if paused && !self.paused {
                    event = Some(Heard::Pause);
                }
                self.paused = paused;
                continue;
            }
            let (enough, among) = if over { STARTS_OVER } else { STARTS };
            self.voiced.push_back(voice > LIKELY);
            while self.voiced.len() > STARTS_OVER.1 {
                self.voiced.pop_front();
            }
            if self.voiced.iter().rev().take(among).filter(|v| **v).count() >= enough {
                self.speaking = true;
                self.quiet = 0;
                event = Some(Heard::Voice);
            } else if self.looked > BEFORE {
                let past = self.looked - BEFORE;
                self.sound.drain(..past);
                self.looked = BEFORE;
            }
        }
        Ok(event)
    }
}

#[cfg(test)]
#[path = "ear_tests.rs"]
pub(crate) mod tests;
