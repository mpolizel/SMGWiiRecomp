//! What the game's pictures cost as it is played, for the graphics settings chosen for the
//! computer ([`sb4_settings::Automatic`]).

use sb4_settings::{Automatic, GraphicsSettings, Machine};

/// The last seconds looked at, and the fewest to go by: a level's start, a menu or one heavy view
/// says little of the game.
const MOST: usize = 600;
const FEWEST: usize = 120;
/// Left out after the settings changed: shaders are compiled and the averages settle. (The path
/// tracer's take 14 seconds.)
const SETTLE: u32 = 25;
/// The seconds as heavy as this share of them, or less, have to fit.
const SHARE: f64 = 0.85;

#[derive(Default)]
pub(super) struct Measured {
    /// The step the seconds are of.
    kind: Automatic,
    step: Option<usize>,
    settle: u32,
    loads: std::collections::VecDeque<f32>,
    /// What was found: a step that suits better, and the finest to try from then on.
    found: Option<(usize, u8)>,
}

impl Measured {
    pub(super) fn found(&self) -> Option<(usize, u8)> {
        self.found
    }

    /// What was found, if it was of the settings in effect: the player may have changed them since.
    pub(super) fn found_of(&self, graphics: &GraphicsSettings, machine: &Machine) -> Option<(usize, u8)> {
        let kind = graphics.automatic;
        self.found.filter(|_| kind.is_on() && self.kind == kind && kind.step(graphics, machine) == self.step)
    }

    /// Counts a second of the game, whose pictures took `load` of the time between two of its
    /// frames. True where what was found changed.
    pub(super) fn second(&mut self, load: f32, graphics: &GraphicsSettings, machine: &Machine) -> bool {
        let kind = graphics.automatic;
        let step = kind.step(graphics, machine).filter(|_| kind.is_on());
        if kind != self.kind || step != self.step || step.is_none() {
            let had = self.found.is_some();
            *self = Self { kind, step, settle: SETTLE, ..Default::default() };
            return had;
        }
        if self.settle > 0 {
            self.settle -= 1;
            return false;
        }
        self.loads.push_back(load);
        if self.loads.len() > MOST {
            self.loads.pop_front();
        }
        let (Some(now), true) = (step, self.loads.len() >= FEWEST) else { return false };
        let mut sorted: Vec<f32> = self.loads.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let heavy = sorted[((sorted.len() - 1) as f64 * SHARE) as usize];
        let suits = kind.suits(now, heavy, graphics.automatic_most, machine);
        let found = (suits.0 != now).then_some(suits);
        if found == self.found {
            return false;
        }
        match found {
            Some((step, _)) => eprintln!("[automatic] step {now} takes {:.0}% of the time between game frames: step {step} suits this computer better", heavy * 100.0),
            None => eprintln!("[automatic] step {now} suits this computer after all ({:.0}% of the time between game frames)", heavy * 100.0),
        }
        self.found = found;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> Machine {
        Machine { card: "A card".into(), memory_mb: 12_000, integrated: false, pixels: 3440 * 1440, upscaler: None }
    }

    fn play(m: &mut Measured, g: &GraphicsSettings, seconds: usize, load: f32) -> bool {
        (0..seconds).fold(false, |was, _| m.second(load, g, &machine()) || was)
    }

    #[test]
    fn two_minutes_of_play_find_what_suits() {
        let (mut m, mut g) = (Measured::default(), GraphicsSettings::default());
        g.automatic_begin(Automatic::Picture, &machine());
        assert!(!play(&mut m, &g, 1 + SETTLE as usize + FEWEST - 1, 0.18));
        assert!(play(&mut m, &g, 1, 0.18) && m.found().is_some_and(|(step, _)| step == 4));
        // What the player set since is not gone over as the game closes.
        assert!(m.found_of(&g, &machine()).is_some());
        let own = GraphicsSettings { automatic: Automatic::Off, msaa: 2, ..g.clone() };
        assert!(m.found_of(&own, &machine()).is_none());
        let mut traced = g.clone();
        traced.automatic_begin(Automatic::Traced, &machine());
        assert!(m.found_of(&traced, &machine()).is_none());
        // Taken up, it is measured anew.
        Automatic::Picture.put(4, &machine(), &mut g);
        assert!(play(&mut m, &g, 1, 0.45) && m.found().is_none());
        assert!(!play(&mut m, &g, 400, 0.45));
        // A heavy view now and then does not count; where the game stays heavy, it does.
        assert!(!play(&mut m, &g, 40, 1.3) && play(&mut m, &g, 60, 1.3));
        assert!(m.found().is_some_and(|(step, most)| step < 4 && most == 3));
    }

    #[test]
    fn the_players_own_settings_are_not_measured() {
        let (mut m, g) = (Measured::default(), GraphicsSettings { automatic: Automatic::Off, ..Default::default() });
        assert!(!play(&mut m, &g, 500, 3.0) && m.found().is_none());
    }
}
