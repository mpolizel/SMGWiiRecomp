//! Graphics settings chosen for the computer: a first guess from what its graphics card is, then
//! by what the game's pictures are measured to cost as it is played. Only in the games whose
//! profile says so ([`crate::Profile::automatic`]): what one setting costs beside another is the
//! game's own.
//!
//! The settings are on a ladder of steps, each with what its pictures cost beside the others'.
//! So one measurement, of the step in effect, tells what every other would cost, and the finest
//! that fits is found at once. Nothing changes while the game is played: what was found is put in
//! effect at the next start, or from the settings menu.
//!
//! The costs are Super Mario Galaxy's, of recorded frames drawn again at 3440x1440 on an RTX 5070
//! (2 January 2027), in milliseconds a picture: 0.77 as the window is, with no anti-aliasing;
//! 1.02 with 4x MSAA; 2.28 at 1.5 times its size; 4.10 at twice; 5.72 at twice with 8x MSAA. DLSS
//! at its "quality" takes 1.88 and FSR at "performance" 1.14: the game is so light that an
//! upscaler makes it slower, and none is used but for path tracing.
//!
//! Path traced, for one game frame, the picture traced and two between: 8.7 with DLSS at
//! "performance", 10.4 at "quality", 14.1 and 21 with Ray Reconstruction. Two bounces cost what one
//! does, to what can be measured.

use crate::{GraphicsSettings, InternalResolution, UpscaleQuality, Upscaler};
use serde::{Deserialize, Serialize};

/// Whether the graphics settings follow what the computer is found to manage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Automatic {
    /// The game's own picture, as fine as fits.
    Picture,
    /// Path traced, as fine as fits.
    Traced,
    /// The player's own settings.
    Off,
    /// Not said yet: a game not started since it has the choice. Also what any word not known
    /// reads as.
    #[default]
    #[serde(other)]
    Undecided,
}

/// What is known of the computer before anything is measured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Machine {
    /// The graphics card, by name.
    pub card: String,
    /// Its own memory, in megabytes, and whether it is part of the processor.
    pub memory_mb: u32,
    pub integrated: bool,
    /// The window's picture, in pixels.
    pub pixels: u64,
    /// The upscaler path tracing goes with, where there is one.
    pub upscaler: Option<Upscaler>,
}

/// One step of a ladder.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    /// What a game frame's pictures cost, beside the ladder's other steps.
    cost: f32,
    values: Values,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Values {
    Picture { scale: f32, msaa: u8, anisotropy: u8 },
    Traced { quality: UpscaleQuality, bounces: u8, reconstruction: bool },
}

const fn picture(cost: f32, scale: f32, msaa: u8, anisotropy: u8) -> Step {
    Step { cost, values: Values::Picture { scale, msaa, anisotropy } }
}

const fn traced(cost: f32, quality: UpscaleQuality, bounces: u8, reconstruction: bool) -> Step {
    Step { cost, values: Values::Traced { quality, bounces, reconstruction } }
}

const PICTURES: [Step; 7] = [
    picture(0.55, 0.75, 1, 4),
    picture(0.77, 1.0, 1, 8),
    picture(0.93, 1.0, 2, 16),
    picture(1.02, 1.0, 4, 16),
    picture(2.28, 1.5, 4, 16),
    picture(4.10, 2.0, 4, 16),
    picture(5.72, 2.0, 8, 16),
];

const TRACED: [Step; 5] = [
    traced(6.5, UpscaleQuality::UltraPerformance, 1, false),
    traced(8.7, UpscaleQuality::Performance, 2, false),
    traced(10.4, UpscaleQuality::Quality, 2, false),
    traced(14.1, UpscaleQuality::Performance, 2, true),
    traced(21.0, UpscaleQuality::Quality, 2, true),
];

/// A step is too heavy where a game frame's pictures take more than this share of the time
/// between two (where the window gives up drawing frames between the game's: `KEEPS_UP`)...
const TOO_MUCH: f32 = 0.85;
/// ...and another is taken up where they would take less than this.
const FITS: f32 = 0.72;

/// No step is known to be too much.
pub const ANY_STEP: u8 = u8::MAX;

impl Automatic {
    /// The choice is made for the player, one way or the other.
    pub fn is_on(self) -> bool {
        matches!(self, Self::Picture | Self::Traced)
    }

    fn steps(self) -> &'static [Step] {
        match self {
            Self::Traced => &TRACED,
            _ => &PICTURES,
        }
    }

    /// The steps the computer can take: Ray Reconstruction is DLSS's.
    fn can(self, step: usize, machine: &Machine) -> bool {
        match self.steps()[step].values {
            Values::Traced { reconstruction: true, .. } => machine.upscaler == Some(Upscaler::Dlss),
            _ => true,
        }
    }

    /// The step to begin with, before anything is measured: rather too light than too heavy.
    pub fn first(self, machine: &Machine) -> usize {
        // (A thousand megabytes for a million pixels: 1.7 at 1080p on a card of 3.5 GB.)
        let room = machine.memory_mb as f32 / 1000.0 / (machine.pixels.max(1) as f32 / 1e6);
        match (self, machine.integrated) {
            (Self::Traced, true) => 0,
            (Self::Traced, false) => usize::from(room >= 1.5),
            (_, true) => 1,
            (_, false) if room < 1.0 => 1,
            (_, false) if room < 1.5 => 2,
            (_, false) => 3,
        }
    }

    /// The step `graphics` is at, if it is at one.
    pub fn step(self, graphics: &GraphicsSettings, machine: &Machine) -> Option<usize> {
        (0..self.steps().len()).find(|i| {
            let mut put = graphics.clone();
            self.put(*i, machine, &mut put);
            mix(&put) == mix(graphics)
        })
    }

    /// Puts a step's values into `graphics`.
    pub fn put(self, step: usize, machine: &Machine, graphics: &mut GraphicsSettings) {
        let Some(step) = self.steps().get(step) else { return };
        graphics.internal_resolution = InternalResolution::Scale;
        match step.values {
            Values::Picture { scale, msaa, anisotropy } => {
                (graphics.internal_scale, graphics.msaa, graphics.anisotropy) = (scale, msaa, anisotropy);
                (graphics.upscaler, graphics.path_tracing) = (Upscaler::Off, false);
            }
            Values::Traced { quality, bounces, reconstruction } => {
                // (Anti-aliasing stays as it is: with an upscaler it is the upscaler's.)
                graphics.anisotropy = 16;
                (graphics.path_tracing, graphics.path_tracing_bounces, graphics.ray_reconstruction) = (true, bounces, reconstruction);
                graphics.upscale_quality = quality;
                graphics.upscaler = machine.upscaler.unwrap_or(Upscaler::Off);
                graphics.internal_scale = match machine.upscaler {
                    Some(_) => 1.0,
                    // (The size itself, from half the window's on.)
                    None => (1.0 / crate::upscale_ratio(quality, 1.0)).max(0.5),
                };
            }
        }
    }

    /// The step that suits a computer on which one game frame's pictures take `load` of the time
    /// between two at step `now`, none finer than `most`; and the finest to try from then on.
    /// `now` itself where nothing suits better.
    pub fn suits(self, now: usize, load: f32, most: u8, machine: &Machine) -> (usize, u8) {
        let steps = self.steps();
        let Some(at) = steps.get(now).filter(|_| load.is_finite() && load > 0.0) else { return (now, most) };
        let fits = |i: &usize| self.can(*i, machine) && load * steps[*i].cost / at.cost <= FITS;
        if load > TOO_MUCH {
            return ((0..now).rev().find(fits).unwrap_or(0), now.saturating_sub(1) as u8);
        }
        let finer = (now + 1..steps.len()).rev().filter(|i| *i <= usize::from(most)).find(fits);
        (finer.unwrap_or(now), most)
    }
}

/// The settings the steps set, and a player who changes one by hand has chosen for himself.
type Mix = (f32, u8, u8, Upscaler, UpscaleQuality, f32, bool, u8, bool);

/// What [`GraphicsSettings`] has of them; what has no effect now is left out.
pub fn mix(g: &GraphicsSettings) -> Mix {
    let scale = match g.internal_resolution {
        InternalResolution::Auto => 1.0,
        InternalResolution::Scale => g.internal_scale,
        // (A size by name is no step's.)
        named => -(named.lines().unwrap_or(0) as f32),
    };
    let (quality, own) = match (g.upscaler, g.upscale_quality) {
        (Upscaler::Off, _) => (UpscaleQuality::Quality, 0.0),
        (_, UpscaleQuality::Custom) => (UpscaleQuality::Custom, g.upscale_scale),
        (_, named) => (named, 0.0),
    };
    let (scale, msaa) = if g.upscaler == Upscaler::Off { (scale, g.msaa) } else { (1.0, 0) };
    let (bounces, reconstruction) = if g.path_tracing { (g.path_tracing_bounces, g.ray_reconstruction) } else { (0, false) };
    (scale, msaa, g.anisotropy, g.upscaler, quality, own, g.path_tracing, bounces, reconstruction)
}

impl GraphicsSettings {
    /// As the game starts, on `machine`: decides where nothing was said yet (a player who never
    /// changed any of it has it chosen for the computer; one who did keeps what is there), and
    /// begins anew on another graphics card or with a picture of another size. True where the
    /// settings changed.
    pub fn automatic_start(&mut self, machine: &Machine) -> bool {
        let before = self.clone();
        if self.automatic == Automatic::Undecided {
            self.automatic = if mix(self) == mix(&GraphicsSettings::default()) { Automatic::Picture } else { Automatic::Off };
        }
        if self.automatic.is_on() {
            // (A window drawn a little larger or smaller is the same.)
            let (was, now) = (self.automatic_pixels as f64, machine.pixels as f64);
            let same = self.automatic_card == machine.card && (was - now).abs() <= 0.1 * now;
            if !same || self.automatic.step(self, machine).is_none() {
                self.automatic_begin(self.automatic, machine);
            }
        }
        *self != before
    }

    /// Has the settings chosen from now on, beginning with the guess for `machine`.
    pub fn automatic_begin(&mut self, kind: Automatic, machine: &Machine) {
        self.automatic = kind;
        (self.automatic_card, self.automatic_pixels, self.automatic_most) = (machine.card.clone(), machine.pixels, ANY_STEP);
        kind.put(kind.first(machine), machine, self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(memory_mb: u32, pixels: u64) -> Machine {
        Machine { card: "A card".into(), memory_mb, integrated: false, pixels, upscaler: Some(Upscaler::Dlss) }
    }

    const WIDE: u64 = 3440 * 1440;
    const KINDS: [Automatic; 2] = [Automatic::Picture, Automatic::Traced];

    #[test]
    fn each_step_is_told_from_the_others_and_costs_more_than_the_one_before() {
        for kind in KINDS {
            for upscaler in [None, Some(Upscaler::Fsr), Some(Upscaler::Dlss)] {
                let m = Machine { upscaler, ..machine(12_000, WIDE) };
                for i in (0..kind.steps().len()).filter(|i| kind.can(*i, &m)) {
                    let mut g = GraphicsSettings::default();
                    kind.put(i, &m, &mut g);
                    let found = kind.step(&g, &m).unwrap();
                    // (With no upscaler path tracing has no smaller size than half the window's.)
                    assert!(found == i || upscaler.is_none(), "{kind:?} {i} {found} {upscaler:?}");
                    assert_eq!(g.path_tracing, kind == Automatic::Traced);
                }
            }
            assert!(kind.steps().windows(2).all(|w| w[0].cost < w[1].cost));
        }
    }

    #[test]
    fn what_is_measured_finds_the_finest_step_that_fits_at_once() {
        let m = machine(12_000, WIDE);
        // An RTX 5070 at 3440x1440: three pictures of 1.02 ms in 16.7.
        assert_eq!(Automatic::Picture.suits(3, 3.0 * 1.02 / 16.67, ANY_STEP, &m), (4, ANY_STEP));
        // And path traced with Ray Reconstruction at "quality", which did not fit.
        let (step, most) = Automatic::Traced.suits(4, 21.0 / 16.67, ANY_STEP, &m);
        assert_eq!((step, most), (2, 3));
        // A card of a tenth of that, at 1080p, is best as it began, and one slower goes down.
        assert_eq!(Automatic::Picture.suits(1, 0.6, ANY_STEP, &m).0, 1);
        assert_eq!(Automatic::Picture.suits(1, 1.5, ANY_STEP, &m), (0, 0));
        assert_eq!(Automatic::Picture.suits(0, 3.0, 0, &m), (0, 0));
    }

    #[test]
    fn a_step_found_too_heavy_is_not_tried_again() {
        let m = machine(12_000, WIDE);
        let (down, most) = Automatic::Picture.suits(5, 0.9, ANY_STEP, &m);
        assert_eq!((down, most), (4, 4));
        assert_eq!(Automatic::Picture.suits(4, 0.2, most, &m), (4, 4));
        // And one that says nothing changes nothing.
        for load in [f32::NAN, 0.0, f32::INFINITY] {
            assert_eq!(Automatic::Picture.suits(3, load, ANY_STEP, &m), (3, ANY_STEP));
        }
    }

    #[test]
    fn ray_reconstruction_is_for_dlss_alone() {
        let m = Machine { upscaler: Some(Upscaler::Fsr), ..machine(24_000, 1920 * 1080) };
        assert_eq!(Automatic::Traced.suits(2, 0.05, ANY_STEP, &m).0, 2);
        assert_eq!(Automatic::Traced.suits(2, 0.05, ANY_STEP, &machine(24_000, 1920 * 1080)).0, 4);
    }

    #[test]
    fn a_player_who_chose_for_himself_keeps_it() {
        let m = machine(12_000, WIDE);
        let mut own = GraphicsSettings { msaa: 2, ..Default::default() };
        assert!(own.automatic_start(&m));
        assert_eq!((own.automatic, own.msaa, own.internal_scale), (Automatic::Off, 2, 1.0));
        assert!(!own.automatic_start(&m));
        // One who never did has it chosen, and keeps what was found until the computer is another.
        let mut new = GraphicsSettings::default();
        assert!(new.automatic_start(&m) && new.automatic == Automatic::Picture);
        Automatic::Picture.put(4, &m, &mut new);
        assert!(!new.automatic_start(&m) && !new.automatic_start(&Machine { pixels: WIDE * 21 / 20, ..m.clone() }));
        assert!(new.automatic_start(&Machine { integrated: true, card: "Another".into(), ..m }));
        assert_eq!((new.internal_scale, new.msaa), (1.0, 1));
    }

    #[test]
    fn a_settings_file_keeps_it() {
        let mut s = crate::Settings::default();
        s.graphics.automatic_begin(Automatic::Traced, &machine(12_000, WIDE));
        assert_eq!(crate::Settings::from_toml(&s.to_toml().unwrap()).unwrap(), s);
        // One from before says nothing of it.
        assert_eq!(crate::Settings::from_toml("version = 6\n[graphics]\nmsaa = 2\n").unwrap().graphics.automatic, Automatic::Undecided);
    }
}
