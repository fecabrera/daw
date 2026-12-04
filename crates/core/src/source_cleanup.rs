//! Source reachability for explicit project maintenance.
use crate::{Id, Project};
use std::collections::{HashMap, HashSet};

impl Project {
    /// Report every asset without a live owner. Extra roots cover desktop
    /// owners such as the clip clipboard and staged media.
    pub fn unused_source_ids(&self, extra_roots: impl IntoIterator<Item = Id>) -> HashSet<Id> {
        let assets: HashMap<_, _> = self.assets.iter().map(|asset| (asset.id, asset)).collect();
        let mut pending: Vec<_> = extra_roots.into_iter().collect();
        pending.extend(
            self.tracks
                .iter()
                .flat_map(|track| track.clips.iter().map(|clip| clip.asset_id)),
        );
        pending.extend(
            self.samplers()
                .filter_map(|sampler| sampler.input.as_ref().map(|input| input.asset_id)),
        );
        // The renderer treats rendered metadata as a project-wide capability.
        // A feed can also depend on its owner's baked loop edges.
        pending.extend(
            self.assets
                .iter()
                .filter(|asset| asset.rendered_audio.is_some())
                .map(|asset| asset.id),
        );
        let mut used = HashSet::new();
        while let Some(id) = pending.pop() {
            if !used.insert(id) {
                continue;
            }
            if let Some(asset) = assets.get(&id) {
                if let Some(compound) = &asset.compound_audio {
                    pending.extend(compound.members.iter().map(|clip| clip.asset_id));
                }
                if let Some(rendered) = &asset.rendered_audio {
                    pending.extend(rendered.dependencies());
                }
            }
        }
        assets.into_keys().filter(|id| !used.contains(id)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Asset, RenderedAudio, RenderedFeed, RenderedReturnFeed, Source, SourceMetadata};
    use daw_unit_core::SamplerSettings;

    fn file_asset() -> Asset {
        Asset {
            id: Id::new_v4(),
            name: "Sample".into(),
            source: Source {
                storage: None,
                kind: "imported".into(),
                path: "sample.wav".into(),
                path_kind: "relative".into(),
            },
            source_metadata: SourceMetadata {
                sample_rate_hz: 48_000,
                channels: 1,
                sample_format: "ieee_float".into(),
                bits_per_sample: 32,
            },
            decoded_frame_count: 4_800,
            rendered_audio: None,
            compound_audio: None,
            midi_pattern: None,
            beat_pattern: None,
        }
    }

    #[test]
    fn source_cleanup_keeps_instrument_and_rendered_family_roots_without_clips() {
        let mut project = Project::default();
        project.add_midi_track().unwrap();

        let sample = file_asset();
        let raw = file_asset();
        let post = file_asset();
        let returned = file_asset();
        let unused = file_asset();
        let mut owner = file_asset();
        owner.rendered_audio = Some(RenderedAudio {
            version: 1,
            pre_send_asset: owner.id,
            feeds: vec![RenderedFeed {
                provider: Id::new_v4(),
                raw_asset: raw.id,
                post_asset: post.id,
            }],
            return_feeds: vec![RenderedReturnFeed {
                return_id: Id::new_v4(),
                asset: returned.id,
            }],
        });

        let input = crate::SamplerInput {
            asset_id: sample.id,
            name: sample.name.clone(),
            source_offset_frame: 0,
            length_frames: sample.decoded_frame_count,
            repeat: None,
            stretch: None,
            reversed: false,
        };
        let instrument = project.instruments_mut().next().unwrap();
        instrument.layers[0].sampler = Some(SamplerSettings {
            input: Some(input),
            ..Default::default()
        });
        let unused_id = unused.id;
        project
            .assets
            .extend([sample, raw, post, returned, owner, unused]);
        assert_eq!(project.unused_source_ids([]), HashSet::from([unused_id]));
    }
}
