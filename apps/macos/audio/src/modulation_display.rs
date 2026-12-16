//! Display-only readings from the prepared modulation monitors.
use daw_core::{Id, InstrumentSettings, Modulation, ModulationParameter as P, Project};
use daw_engine::ModulationTarget;
use daw_output::AudioOutput;
use daw_unit_core::{HostedSettings, ModulationRange, ModulationScope, ModulationSourceInfo};
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Serialize)]
pub(super) struct Indicator<T = f32> {
    pub range: Option<[T; 2]>,
    pub live: Option<T>,
    pub high: Option<T>,
}

pub(super) struct Sources<'a> {
    project: &'a Project,
    providers: Vec<ModulationSourceInfo<'a>>,
}

impl<'a> Sources<'a> {
    pub(super) fn new(project: &'a Project, settings: Option<&'a InstrumentSettings>) -> Self {
        Self {
            project,
            providers: settings
                .into_iter()
                .flat_map(InstrumentSettings::modulation_sources)
                .filter(|source| source.present && source.enabled)
                .collect(),
        }
    }

    pub(super) fn offsets(
        &self,
        routes: &[Modulation],
        parameter: P,
        target: Option<Id>,
        enabled: bool,
        scope: ModulationScope,
    ) -> (bool, Option<[f32; 2]>) {
        let mut assigned = false;
        let mut sources = Vec::new();
        for route in routes
            .iter()
            .filter(|route| route.parameter == parameter && route.target == target)
        {
            assigned = true;
            if !enabled || !route.enabled || route.amount == 0.0 {
                continue;
            }
            let range = if let Some(sidechain) = route.sidechain {
                self.project
                    .tracks
                    .iter()
                    .any(|track| track.id == sidechain.track)
                    .then_some(ModulationRange::Unipolar)
            } else {
                self.providers
                    .iter()
                    .find(|source| Some(source.id) == route.source && scope.accepts(source.scope))
                    .map(|source| source.output.range)
            };
            let (Some(range), Some(source)) = (range, route.effective_source()) else {
                continue;
            };
            if let Some((_, _, amount)) = sources.iter_mut().find(|(id, _, _)| *id == source) {
                *amount += route.amount;
            } else {
                sources.push((source, range, route.amount));
            }
        }
        (
            assigned,
            (!sources.is_empty()).then(|| {
                sources
                    .into_iter()
                    .fold([0.0, 0.0], |[low, high], (_, range, amount)| {
                        let [a, b] = range.bounds().map(|value| value * amount);
                        [low + a.min(b), high + a.max(b)]
                    })
            }),
        )
    }

    pub(super) fn hosted(
        &self,
        output: Option<&AudioOutput>,
        hosted: &HostedSettings,
    ) -> Map<String, Value> {
        if hosted.modulations.is_empty() {
            return Map::new();
        }
        hosted
            .parameters
            .iter()
            .filter_map(|parameter| {
                let (assigned, offsets) = self.offsets(
                    &hosted.modulations,
                    P::HostedValue,
                    Some(parameter.target),
                    hosted.enabled,
                    ModulationScope::Shared,
                );
                if !assigned {
                    return None;
                }
                let (minimum, maximum) = parameter.definition.domain.bounds();
                let to_domain = |value: f32| minimum + f64::from(value) * (maximum - minimum);
                let live = offsets.and_then(|_| {
                    output?.modulation_snapshot(ModulationTarget::Hosted {
                        unit: hosted.id,
                        parameter: parameter.target,
                    })
                });
                Some((
                    parameter.target.to_string(),
                    serde_json::json!(Indicator {
                        range: offsets.map(|offsets| offsets.map(|offset| {
                            (parameter.base_value + f64::from(offset)).clamp(minimum, maximum)
                        })),
                        live: live
                            .map(|values| to_domain(values[0]))
                            .filter(|v| v.is_finite()),
                        high: live
                            .map(|values| to_domain(values[1]))
                            .filter(|v| v.is_finite()),
                    }),
                ))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_unit_core::{
        AudioSidechain, HostedParameter, HostedParameterBinding, HostedParameterDomain,
        HostedPluginDescriptor, HostedRole, PluginIdentity,
    };

    #[test]
    fn hosted_range_uses_plain_parameter_units_and_keeps_bypassed_assignment() {
        let mut project = Project::default();
        let track = project.add_track().unwrap();
        let parameter = HostedParameterBinding::new(
            HostedParameter {
                id: 17,
                name: "Output".into(),
                module: String::new(),
                domain: HostedParameterDomain::Plain {
                    minimum: -24.0,
                    maximum: 12.0,
                    stepped: false,
                },
                default_value: -4.0,
                automatable: true,
                modulatable: true,
                read_only: false,
                hidden: false,
            },
            -4.0,
        );
        let target = parameter.target;
        let mut hosted = HostedSettings::new(
            HostedPluginDescriptor {
                identity: PluginIdentity::Clap("org.sounddesk.modulation-display-fixture".into()),
                name: "Display fixture".into(),
                vendor: "SoundDesk".into(),
                version: "1".into(),
                role: HostedRole::Effect,
            },
            vec![parameter],
        );
        let mut route = Modulation::new(P::HostedValue);
        route.target = Some(target);
        route.amount = -30.0;
        route.sidechain = Some(AudioSidechain::new(track));
        hosted.modulations.push(route);
        let sources = Sources::new(&project, None);
        let key = target.to_string();
        let marker = &sources.hosted(None, &hosted)[&key];
        assert_eq!(marker["range"], serde_json::json!([-24.0, -4.0]));
        assert!(marker["live"].is_null());
        hosted.enabled = false;
        let reading = sources.hosted(None, &hosted);
        assert!(reading[&key]["range"].is_null());
        assert!(reading[&key]["high"].is_null());
    }
}
