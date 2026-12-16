//! Shared source eligibility and the combined audio/control dependency graph.
use crate::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub struct SidechainSource {
    pub id: Id,
    pub name: String,
    pub group: &'static str,
    /// The Beat track shared by the All choice and its subtrack choices.
    pub beat: Option<Id>,
    pub available: bool,
}

impl Project {
    pub fn audio_bus_owner(&self, id: Id) -> Id {
        self.tracks
            .iter()
            .find(|t| {
                t.beat
                    .as_ref()
                    .is_some_and(|b| b.output.id == id || b.subtracks.iter().any(|s| s.id == id))
            })
            .map_or(id, |t| t.id)
    }

    /// Saved connection owners use the same bus IDs as the prepared render graph.
    pub fn audio_sidechain_routes(&self) -> Vec<(Id, Modulation)> {
        let mut routes = Vec::new();
        for t in &self.tracks {
            routes.extend(
                t.effects
                    .iter()
                    .flat_map(|e| e.unit.modulations())
                    .chain(t.instrument.iter().flat_map(|i| i.modulation_routes()))
                    .filter(|r| r.sidechain.is_some())
                    .map(|r| (t.id, *r)),
            );
            if let Some(beat) = &t.beat {
                routes.extend(
                    beat.output
                        .modulation_routes()
                        .filter(|r| r.sidechain.is_some())
                        .map(|r| (beat.output.id, *r)),
                );
                routes.extend(beat.subtracks.iter().flat_map(|s| {
                    s.instrument
                        .modulation_routes()
                        .chain(
                            s.effects
                                .iter()
                                .flat_map(|effect| effect.unit.modulations()),
                        )
                        .filter(|r| r.sidechain.is_some())
                        .map(|r| (s.id, *r))
                }));
            }
        }
        routes.extend(
            self.master
                .effects
                .iter()
                .flat_map(|e| e.unit.modulations())
                .filter(|r| r.sidechain.is_some())
                .map(|r| (self.project_id, *r)),
        );
        routes
    }
    fn sidechain_edges(&self) -> Vec<(Id, Id)> {
        self.tracks
            .iter()
            .flat_map(|t| {
                t.group_id
                    .into_iter()
                    .map(|p| (t.id, p))
                    .chain(t.sends.iter().map(|s| (t.id, s.return_id)))
                    .chain(t.beat.iter().flat_map(|beat| {
                        std::iter::once((beat.output.id, t.id))
                            .chain(beat.subtracks.iter().map(|s| (s.id, beat.output.id)))
                    }))
            })
            .chain(self.rendered_return_routes())
            .chain(
                self.audio_sidechain_routes()
                    .into_iter()
                    .filter_map(|(dest, r)| r.sidechain.map(|s| (s.track, dest))),
            )
            .chain(self.hosted_units().into_iter().flat_map(|(owner, unit)| {
                unit.audio_inputs
                    .iter()
                    .map(move |route| (route.source_track, owner))
            }))
            .chain(self.hosted_units().into_iter().flat_map(|(dest, unit)| {
                unit.audio_inputs.iter().flat_map(move |route| {
                    let provider = route.source_track;
                    self.tracks
                        .iter()
                        .filter(move |t| {
                            self.tracks.iter().any(|s| s.id == provider)
                                && self.rendered_providers(t).contains(&provider)
                        })
                        .map(move |t| (t.id, dest))
                })
            }))
            .chain(
                self.audio_sidechain_routes()
                    .into_iter()
                    .flat_map(|(dest, route)| {
                        let provider = route.sidechain.unwrap().track;
                        self.tracks
                            .iter()
                            .filter(move |t| {
                                self.has_sidechain_source(provider)
                                    && self.rendered_providers(t).contains(&provider)
                            })
                            .map(move |t| (t.id, dest))
                    }),
            )
            .collect()
    }
    /// Missing identities remain saved and neutral; existing edges must form an acyclic graph.
    pub fn sidechain_order(&self) -> Result<Vec<usize>> {
        let track_count = self.tracks.len();
        let buses: Vec<_> = self
            .tracks
            .iter()
            .map(|t| t.id)
            .chain(
                self.tracks
                    .iter()
                    .filter_map(|t| t.beat.as_ref())
                    .flat_map(|beat| {
                        std::iter::once(beat.output.id).chain(beat.subtracks.iter().map(|s| s.id))
                    }),
            )
            .collect();
        let index: HashMap<_, _> = buses
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        if index.len() != buses.len() {
            return Err(Error("Duplicate track ID in audio/control graph".into()));
        }
        let edges = self.sidechain_edges();
        let mut incoming = vec![0usize; index.len()];
        let mut outgoing = vec![Vec::new(); index.len()];
        for (source, dest) in edges {
            if let (Some(&s), Some(&d)) = (index.get(&source), index.get(&dest)) {
                incoming[d] += 1;
                outgoing[s].push(d);
            }
        }
        let mut ids = HashSet::new();
        for (_, route) in self.audio_sidechain_routes() {
            if !route.valid()
                || !ids.insert(route.id)
                || route.sidechain.is_some_and(|s| s.track == self.project_id)
            {
                return Err(Error(
                    "Invalid audio sidechain settings or duplicate connection identity".into(),
                ));
            }
        }
        let mut pending: Vec<_> = incoming
            .iter()
            .enumerate()
            .filter_map(|(i, n)| (*n == 0).then_some(i))
            .collect();
        let mut order = Vec::with_capacity(index.len());
        while let Some(i) = pending.pop() {
            order.push(i);
            for &d in &outgoing[i] {
                incoming[d] -= 1;
                if incoming[d] == 0 {
                    pending.push(d);
                }
            }
        }
        if order.len() != index.len() {
            return Err(Error(
                "Audio sidechain creates an audio/control feedback cycle".into(),
            ));
        }
        order.retain(|&i| i < track_count);
        Ok(order)
    }

    pub fn has_sidechain_source(&self, source: Id) -> bool {
        self.tracks.iter().any(|t| t.id == source) || self.beat_subtrack(source).is_some()
    }

    pub fn sidechain_source_name(&self, source: Id) -> Option<String> {
        if let Some(t) = self.tracks.iter().find(|t| t.id == source) {
            return Some(t.name.clone());
        }
        let (parent, row) = self.beat_subtrack(source)?;
        self.tracks
            .iter()
            .find(|t| t.id == parent)
            .map(|t| format!("{} · {}", t.name, row.name))
    }

    pub fn sidechain_sources(&self, destination: Id) -> Vec<SidechainSource> {
        let excluded = self.sidechain_downstream(destination);
        let excluded = &excluded;
        self.tracks
            .iter()
            .flat_map(|t| {
                let group = match t.kind {
                    TrackKind::Group => "Groups",
                    TrackKind::Return => "Returns",
                    _ => "Tracks",
                };
                let make = move |id, name: &str| SidechainSource {
                    id,
                    name: name.to_owned(),
                    group,
                    beat: t.beat.as_ref().map(|_| t.id),
                    available: id != self.project_id && !excluded.contains(&id),
                };
                std::iter::once(make(t.id, &t.name)).chain(
                    t.beat
                        .iter()
                        .flat_map(|beat| &beat.subtracks)
                        .map(move |s| make(s.id, &s.name)),
                )
            })
            .collect()
    }

    /// Use this predicate for both source browsing and final transaction validation.
    pub fn sidechain_source_available(&self, destination: Id, source: Id) -> bool {
        source != self.project_id
            && self.has_sidechain_source(source)
            && !self.sidechain_downstream(destination).contains(&source)
    }

    fn sidechain_downstream(&self, destination: Id) -> HashSet<Id> {
        let edges = self.sidechain_edges();
        let mut pending = vec![destination];
        let mut visited = HashSet::new();
        while let Some(id) = pending.pop() {
            if visited.insert(id) {
                pending.extend(edges.iter().filter(|(s, _)| *s == id).map(|(_, d)| *d));
            }
        }
        visited
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn effect(source: Id) -> EffectInstance {
        let mut e = EffectInstance::drive_v2();
        let mut route = Modulation::new(ModulationParameter::Level);
        route.sidechain = Some(daw_unit_core::AudioSidechain::new(source));
        let EffectSettings::DriveV2(s) = &mut e.unit else {
            unreachable!()
        };
        s.modulations.push(route);
        e
    }
    #[test]
    fn sidechain_cycles_include_disabled_routes_groups_and_returns_and_edits_are_atomic() {
        let mut p = Project::default();
        let a = p.add_track().unwrap();
        let b = p.add_track().unwrap();
        p.edit(Edit::SetEffects {
            track_id: b,
            effects: vec![effect(a)],
            compact: false,
        })
        .unwrap();
        assert!(!p.sidechain_source_available(a, b));
        assert!(!p.sidechain_source_available(a, a));
        let original = p.clone();
        assert!(
            p.edit(Edit::SetEffects {
                track_id: a,
                effects: vec![effect(b)],
                compact: false
            })
            .is_err()
        );
        assert_eq!(p, original);
        let group = Id::new_v4();
        p.edit(Edit::GroupTracks {
            track_ids: vec![a],
            group_id: group,
            name: "Drums".into(),
        })
        .unwrap();
        assert!(!p.sidechain_source_available(a, group));
        let ret = p.add_return_track().unwrap();
        let mut send = TrackSend::new(ret);
        send.enabled = false;
        p.tracks
            .iter_mut()
            .find(|t| t.id == b)
            .unwrap()
            .sends
            .push(send);
        assert!(!p.sidechain_source_available(a, ret));
        assert!(p.validate().is_ok());
    }
    #[test]
    fn beat_subtrack_sources_follow_the_render_graph_and_keep_their_identity() {
        let mut project = Project::default();
        let beat = project.add_beat_track().unwrap();
        let kick = BeatSubtrack::new("Kick".into());
        let snare = BeatSubtrack::new("Snare".into());
        let (kick_id, snare_id) = (kick.id, snare.id);
        for (index, row) in [kick, snare].into_iter().enumerate() {
            project
                .edit(Edit::Beat {
                    track_id: beat,
                    edit: BeatEdit::Add {
                        subtrack: Box::new(row),
                        index,
                    },
                })
                .unwrap();
        }
        let sources = project.sidechain_sources(snare_id);
        let beat_choices = sources
            .iter()
            .filter(|s| s.beat == Some(beat))
            .map(|s| (s.id, s.available))
            .collect::<Vec<_>>();
        assert_eq!(
            beat_choices,
            [(beat, false), (kick_id, true), (snare_id, false)]
        );
        assert!(project.sidechain_source_available(beat, kick_id));
        let set_effect = |track_id, source| Edit::SetEffects {
            track_id,
            effects: vec![effect(source)],
            compact: false,
        };
        project.edit(set_effect(snare_id, kick_id)).unwrap();
        assert!(!project.sidechain_source_available(kick_id, snare_id));
        let before = project.clone();
        assert!(project.edit(set_effect(kick_id, snare_id)).is_err());
        assert_eq!(project, before);
        let saved = serde_json::to_string(&project).unwrap();
        let restored: Project = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            restored.audio_sidechain_routes()[0]
                .1
                .sidechain
                .unwrap()
                .track,
            kick_id
        );
    }
    #[test]
    fn sidechain_copy_delete_missing_and_save_round_trip_retain_source_identity() {
        let mut p = Project::default();
        let a = p.add_track().unwrap();
        let b = p.add_track().unwrap();
        p.edit(Edit::SetEffects {
            track_id: b,
            effects: vec![effect(a)],
            compact: false,
        })
        .unwrap();
        let copy = Id::new_v4();
        p.edit(Edit::DuplicateTrack {
            track_id: b,
            new_track_id: copy,
        })
        .unwrap();
        let routes = p.audio_sidechain_routes();
        assert_eq!(routes.len(), 2);
        assert_ne!(routes[0].1.id, routes[1].1.id);
        assert!(routes.iter().all(|(_, r)| r.sidechain.unwrap().track == a));
        let encoded = serde_json::to_string(&p).unwrap();
        let restored: Project = serde_json::from_str(&encoded).unwrap();
        assert_eq!(p, restored);
        p.edit(Edit::DeleteTrack(a)).unwrap();
        assert!(p.validate().is_ok());
        assert!(
            p.audio_sidechain_routes()
                .iter()
                .all(|(_, r)| r.sidechain.unwrap().track == a)
        );
    }
}
