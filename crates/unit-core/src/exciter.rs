//! Variable-band excitation; audition state belongs to the live host, never the project.
use crate::{Modulation, ModulationDestinationSettings, ModulationParameter as P, ModulationScope};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
pub const EXCITER_TYPE_ID: &str = "daw.exciter";
pub const EXCITER_STATE_VERSION: u32 = 2;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExciterMode {
    #[default]
    Soft,
    Tube,
    Tape,
    Hard,
}
impl ExciterMode {
    pub const ALL: [Self; 4] = [Self::Soft, Self::Tube, Self::Tape, Self::Hard];
    pub fn label(self) -> &'static str {
        match self {
            Self::Soft => "Soft",
            Self::Tube => "Tube",
            Self::Tape => "Tape",
            Self::Hard => "Hard",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExciterShape {
    LowShelf,
    #[default]
    MidShelf,
    HighShelf,
    FullRange,
}

impl ExciterShape {
    pub const ALL: [Self; 4] = [
        Self::LowShelf,
        Self::MidShelf,
        Self::HighShelf,
        Self::FullRange,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::LowShelf => "Low Shelf",
            Self::MidShelf => "Mid Shelf",
            Self::HighShelf => "High Shelf",
            Self::FullRange => "Full Range",
        }
    }

    pub fn default_frequency(self) -> f32 {
        match self {
            Self::LowShelf => 250.0,
            Self::MidShelf => (250.0_f32 * 2500.0).sqrt(),
            Self::HighShelf => 2500.0,
            Self::FullRange => 1000.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExciterBand {
    pub id: Uuid,
    pub enabled: bool,
    pub mode: ExciterMode,
    pub shape: ExciterShape,
    pub frequency_hz: f32,
    /// Signed drive amount in the range −1 to +1.
    pub gain: f32,
    pub mix: f32,
    pub level_db: f32,
}
impl Default for ExciterBand {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled: true,
            mode: ExciterMode::Soft,
            shape: ExciterShape::default(),
            frequency_hz: ExciterShape::default().default_frequency(),
            gain: 0.0,
            mix: 0.0,
            level_db: 0.0,
        }
    }
}
impl ExciterBand {
    pub fn valid(&self) -> bool {
        !self.id.is_nil()
            && self.frequency_hz.is_finite()
            && (20.0..=20_000.0).contains(&self.frequency_hz)
            && self.gain.is_finite()
            && (-1.0..=1.0).contains(&self.gain)
            && self.mix.is_finite()
            && (0.0..=1.0).contains(&self.mix)
            && self.level_db.is_finite()
            && (crate::SILENT_GAIN_DB..=12.0).contains(&self.level_db)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "StoredExciterSettings")]
pub struct ExciterSettings {
    pub version: u32,
    pub enabled: bool,
    pub collapsed: bool,
    pub bands: Vec<ExciterBand>,
    pub level_db: f32,
    pub dry_wet: f32,
    #[serde(default)]
    pub modulation_open: bool,
    #[serde(default)]
    pub modulations: Vec<Modulation>,
}
impl Default for ExciterSettings {
    fn default() -> Self {
        Self {
            version: EXCITER_STATE_VERSION,
            enabled: true,
            collapsed: false,
            bands: [
                ExciterShape::LowShelf,
                ExciterShape::MidShelf,
                ExciterShape::HighShelf,
            ]
            .map(|shape| ExciterBand {
                shape,
                frequency_hz: shape.default_frequency(),
                ..Default::default()
            })
            .into(),
            level_db: 0.0,
            dry_wet: 1.0,
            modulation_open: false,
            modulations: Vec::new(),
        }
    }
}
impl ExciterSettings {
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        self.version == EXCITER_STATE_VERSION
            && !self.bands.is_empty()
            && self.bands.iter().all(|b| b.valid() && ids.insert(b.id))
            && self.level_db.is_finite()
            && (crate::SILENT_GAIN_DB..=12.0).contains(&self.level_db)
            && self.dry_wet.is_finite()
            && (0.0..=1.0).contains(&self.dry_wet)
            && self.valid_modulations()
    }
    /// Add an independent neutral band without moving any existing band.
    pub fn add_band(&mut self) -> Option<Uuid> {
        let band = ExciterBand::default();
        let id = band.id;
        self.bands.push(band);
        Some(id)
    }
    pub fn remove_band(&mut self, id: Uuid) {
        if self.bands.len() == 1 {
            return;
        }
        if let Some(i) = self.bands.iter().position(|b| b.id == id) {
            self.bands.remove(i);
            self.modulations.retain(|r| r.target != Some(id));
        }
    }
}
impl ModulationDestinationSettings for ExciterSettings {
    const MODULATION_PARAMETERS: &'static [P] = &P::EXCITER;
    const MODULATION_SCOPE: ModulationScope = ModulationScope::Shared;
    fn modulations(&self) -> &[Modulation] {
        &self.modulations
    }
    fn valid_modulations(&self) -> bool {
        crate::valid_mixed_modulations(
            &self.modulations,
            &P::EXCITER,
            &self.bands.iter().map(|b| b.id).collect::<Vec<_>>(),
            &[P::Level, P::DryWet],
        )
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredBand {
    Current(ExciterBand),
    Legacy {
        id: Uuid,
        enabled: bool,
        mode: ExciterMode,
        upper_hz: f32,
        drive_db: f32,
        mix: f32,
        level_db: f32,
    },
}

#[derive(Deserialize)]
struct StoredExciterSettings {
    version: u32,
    enabled: bool,
    collapsed: bool,
    bands: Vec<StoredBand>,
    level_db: f32,
    dry_wet: f32,
    #[serde(default)]
    modulation_open: bool,
    #[serde(default)]
    modulations: Vec<Modulation>,
}

impl TryFrom<StoredExciterSettings> for ExciterSettings {
    type Error = &'static str;

    fn try_from(mut stored: StoredExciterSettings) -> Result<Self, Self::Error> {
        let count = stored.bands.len();
        let mut lower_hz = 20.0_f32;
        let bands = stored
            .bands
            .into_iter()
            .enumerate()
            .map(|(index, band)| match (stored.version, band) {
                (EXCITER_STATE_VERSION, StoredBand::Current(band)) => Ok(band),
                (
                    1,
                    StoredBand::Legacy {
                        id,
                        enabled,
                        mode,
                        upper_hz,
                        drive_db,
                        mix,
                        level_db,
                    },
                ) => {
                    if !upper_hz.is_finite() || !(20.0..=20_000.0).contains(&upper_hz) {
                        return Err("Invalid legacy Exciter boundary");
                    }
                    let (shape, frequency_hz) = if count == 1 {
                        (
                            ExciterShape::FullRange,
                            ExciterShape::FullRange.default_frequency(),
                        )
                    } else if index == 0 {
                        (ExciterShape::LowShelf, upper_hz)
                    } else if index + 1 == count {
                        (ExciterShape::HighShelf, lower_hz)
                    } else {
                        (ExciterShape::MidShelf, (lower_hz * upper_hz).sqrt())
                    };
                    lower_hz = upper_hz;
                    Ok(ExciterBand {
                        id,
                        enabled,
                        mode,
                        shape,
                        frequency_hz,
                        gain: drive_db / 36.0,
                        mix,
                        level_db,
                    })
                }
                _ => Err("Unsupported Exciter band settings"),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if stored.version == 1 {
            for route in &mut stored.modulations {
                if route.parameter == P::SaturatorDrive {
                    route.parameter = P::ExciterGain;
                    route.amount /= 36.0;
                }
            }
        }
        Ok(Self {
            version: EXCITER_STATE_VERSION,
            enabled: stored.enabled,
            collapsed: stored.collapsed,
            bands,
            level_db: stored.level_db,
            dry_wet: stored.dry_wet,
            modulation_open: stored.modulation_open,
            modulations: stored.modulations,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EffectInstance, EffectSettings};
    #[test]
    fn legacy_crossover_settings_keep_band_and_route_ids() {
        let effect = EffectInstance::exciter();
        let mut value = serde_json::to_value(&effect).unwrap();
        let state = &mut value["unit"]["state"];
        let ids: Vec<_> = state["bands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|band| serde_json::from_value::<Uuid>(band["id"].clone()).unwrap())
            .collect();
        let mut route = Modulation::new(P::SaturatorDrive);
        route.target = Some(ids[1]);
        route.amount = -18.0;
        state["version"] = 1.into();
        state["modulations"] = serde_json::json!([route]);
        state["bands"] = serde_json::json!(
            ids.iter()
                .zip([150.0, 2000.0, 20_000.0])
                .map(|(id, upper_hz)| {
                    serde_json::json!({
                        "id": id, "enabled": true, "mode": "tube", "upper_hz": upper_hz,
                        "drive_db": 18.0, "mix": 0.25, "level_db": -3.0,
                    })
                })
                .collect::<Vec<_>>()
        );
        let restored: EffectInstance = serde_json::from_value(value).unwrap();
        let EffectSettings::Exciter(settings) = restored.unit else {
            unreachable!()
        };
        assert!(settings.valid());
        assert_eq!(
            settings
                .bands
                .iter()
                .map(|band| band.id)
                .collect::<Vec<_>>(),
            ids
        );
        assert_eq!(settings.bands[0].frequency_hz, 150.0);
        assert_eq!(settings.bands[2].frequency_hz, 2000.0);
        assert_eq!(settings.bands[1].shape, ExciterShape::MidShelf);
        assert_eq!(settings.bands[1].gain, 0.5);
        assert_eq!(settings.modulations[0].id, route.id);
        assert_eq!(settings.modulations[0].target, route.target);
        assert_eq!(settings.modulations[0].parameter, P::ExciterGain);
        assert_eq!(settings.modulations[0].amount, -0.5);
    }

    #[test]
    fn identities_routes_edits_and_future_versions_round_trip() {
        let mut effect = EffectInstance::exciter();
        let EffectSettings::Exciter(s) = &mut effect.unit else {
            unreachable!()
        };
        let id = s.bands[1].id;
        let mut route = Modulation::new(P::ExciterGain);
        route.target = Some(id);
        s.modulations.push(route);
        for _ in 0..20 {
            assert!(s.add_band().is_some());
            assert!(s.valid());
        }
        s.remove_band(s.bands[0].id);
        assert!(s.valid());
        let saved = serde_json::to_value(&effect).unwrap();
        assert_eq!(
            serde_json::from_value::<EffectInstance>(saved.clone()).unwrap(),
            effect
        );
        let copy = effect.duplicate();
        assert!(copy.unit.valid());
        assert!(
            effect
                .unit
                .band_ids()
                .all(|id| !copy.unit.band_ids().any(|new| id == new))
        );
        assert_ne!(
            effect.unit.modulations()[0].id,
            copy.unit.modulations()[0].id
        );
        let EffectSettings::Exciter(s) = &mut effect.unit else {
            unreachable!()
        };
        s.remove_band(id);
        assert!(s.modulations.is_empty());
        assert!(s.valid());
        for _ in 0..30 {
            s.remove_band(s.bands[0].id);
        }
        assert_eq!(s.bands.len(), 1);
        assert!(s.valid());
        let mut future = saved;
        future["unit"]["state"]["version"] = 999.into();
        let opaque: EffectInstance = serde_json::from_value(future.clone()).unwrap();
        assert!(matches!(opaque.unit, EffectSettings::Missing { .. }));
        assert!(opaque.unit.valid());
        assert_eq!(serde_json::to_value(opaque).unwrap(), future);
    }
    #[test]
    fn invalid_settings_reject_bad_frequencies_duplicate_ids_and_targets() {
        let good = ExciterSettings::default();
        assert!(good.valid());
        for case in 0..9 {
            let mut s = good.clone();
            match case {
                0 => s.bands.clear(),
                1 => s.bands[0].frequency_hz = 19.0,
                2 => s.bands[1].id = s.bands[0].id,
                3 => s.bands[0].mix = f32::NAN,
                4 => s.bands[0].gain = 1.01,
                5 => s.level_db = f32::INFINITY,
                6 => s.bands.last_mut().unwrap().frequency_hz = f32::INFINITY,
                7 => {
                    let mut r = Modulation::new(P::ExciterGain);
                    r.target = Some(Uuid::new_v4());
                    s.modulations.push(r);
                }
                _ => s.modulations.push(Modulation::new(P::ExciterGain)),
            }
            assert!(!s.valid(), "case {case}");
        }
    }
}
