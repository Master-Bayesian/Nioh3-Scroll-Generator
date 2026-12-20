use super::{atomic_write, invalid, io, read_file};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub(super) const NAME: &str = "renodx-nioh3-sdr-studio.json";
pub(super) const WORD_COUNT: usize = 22;
pub(super) const VERSION: u32 = 1;
const PRESET_ONE: &str = include_str!("../../../../../packages/renodx-nioh3-sdr/preset-1.json");

// ShaderInjectData after its packed flag word. Units are shader units.
const RANGES: [(f32, f32); WORD_COUNT - 1] = [
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 2.),
    (0.75, 1.25),
    (0., 2.),
    (0., 2.),
    (0., 2.),
    (0., 2.),
    (0., 2.),
    (0., 1.),
    (0., 1.),
    (0., 64.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
    (0., 1.),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    version: u32,
    groups: [bool; 6],
    tone_map: u8,
    emissive_red: u8,
    perceptual_grain: bool,
    values: [f32; WORD_COUNT - 1],
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Preset {
    One,
    Off,
}

impl Settings {
    pub(super) fn preset(preset: Preset) -> Self {
        let mut value: Self = serde_json::from_str(PRESET_ONE).expect("embedded RenoDX preset");
        if matches!(preset, Preset::Off) {
            value.groups.fill(false);
        }
        value
    }

    pub(super) fn apply(&mut self, preset: Preset) {
        match preset {
            Preset::One => *self = Self::preset(Preset::One),
            Preset::Off => self.groups.fill(false),
        }
    }

    pub(super) fn words(&self) -> Result<[u32; WORD_COUNT], String> {
        if self.version != VERSION
            || self.tone_map > 5
            || self.emissive_red > 3
            || self
                .values
                .iter()
                .zip(RANGES)
                .any(|(value, (min, max))| !(min..=max).contains(value))
        {
            return Err(invalid("VISUAL_SETTINGS_INVALID"));
        }
        let mut words = [0; WORD_COUNT];
        words[0] = self
            .groups
            .iter()
            .enumerate()
            .fold(0, |mask, (bit, enabled)| {
                mask | (u32::from(*enabled) << bit)
            })
            | (u32::from(self.perceptual_grain) << 7)
            | (u32::from(self.emissive_red) << 8)
            | (u32::from(self.tone_map) << 10);
        for (word, value) in words[1..].iter_mut().zip(self.values) {
            *word = value.to_bits();
        }
        Ok(words)
    }
}

pub(super) fn load(game: &Path) -> Result<Option<Settings>, String> {
    read_file(&game.join(NAME), 4096)?
        .map(|bytes| {
            let settings: Settings =
                serde_json::from_slice(&bytes).map_err(|_| invalid("VISUAL_SETTINGS_INVALID"))?;
            settings.words()?;
            Ok(settings)
        })
        .transpose()
}

pub(super) fn save(game: &Path, settings: &Settings) -> Result<[u32; WORD_COUNT], String> {
    let words = settings.words()?;
    let bytes = serde_json::to_vec_pretty(settings).map_err(io)?;
    atomic_write(&game.join(NAME), &bytes)?;
    Ok(words)
}
