use daw_core::{Clip, ClipEdge, ClipFade, Edit, Error, Id, Project, Result};
use serde::Deserialize;
use std::ops::RangeInclusive;

pub fn loop_bounds(project: &Project, ids: &[Id], left: bool) -> Option<RangeInclusive<u64>> {
    let edge = if left {
        ClipEdge::Left
    } else {
        ClipEdge::Right
    };
    let mut lower = i128::from(i64::MIN);
    let mut upper = i128::from(i64::MAX);
    let mut primary = None;
    for id in ids {
        let clip = project
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == *id)?;
        let minimum = project.looped_clip(clip, edge, if left { i128::MAX } else { i128::MIN })?;
        let original = i128::from(if left { clip.start_frame } else { clip.end() });
        let (first, last) = if left {
            (0, minimum.start_frame)
        } else {
            (minimum.end(), u64::MAX)
        };
        lower = lower.max(i128::from(first) - original);
        upper = upper.min(i128::from(last) - original);
        primary.get_or_insert(original);
    }
    let primary = primary?;
    let first = u64::try_from(primary + lower).ok()?;
    let last = u64::try_from(primary + upper).ok()?;
    (first <= last).then_some(first..=last)
}

pub fn beat_clip_length_bounds(project: &Project, id: Id) -> Option<RangeInclusive<u64>> {
    let clip = project
        .tracks
        .iter()
        .filter(|track| track.kind == daw_core::TrackKind::Beat)
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == id)?;
    let (minimum, maximum) = if clip.repeat.is_some() {
        let minimum = project
            .looped_clip(clip, ClipEdge::Right, -i128::from(clip.length_frames))?
            .length_frames;
        (minimum, u64::MAX - clip.start_frame)
    } else {
        let bounds = project.pattern_trim_bounds(clip, ClipEdge::Right).ok()?;
        let maximum = bounds.frame_limits().end().checked_sub(clip.start_frame)?;
        (1, maximum)
    };
    // The native edge edit sends a signed frame delta.
    let maximum_delta = i64::MAX as u64;
    let lower = minimum.max(clip.length_frames.saturating_sub(maximum_delta));
    let upper = maximum.min(clip.length_frames.saturating_add(maximum_delta));
    (lower <= upper).then_some(lower..=upper)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Trim,
    Repeat,
    Stretch,
    Boundary,
    FadeDuration,
    FadeShape,
}

#[derive(Deserialize)]
pub struct Request {
    kind: Kind,
    primary: Id,
    clips: Vec<Id>,
    left: bool,
    delta: i64,
    level_delta: f32,
}

impl Request {
    pub fn apply(&self, project: &Project) -> Result<Project> {
        let edge = if self.left {
            ClipEdge::Left
        } else {
            ClipEdge::Right
        };
        let delta = i128::from(self.delta);
        let find = |id| {
            project
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == id)
                .ok_or_else(|| Error("Clip was not found".into()))
        };
        let primary = find(self.primary)?;
        let clips = self
            .clips
            .iter()
            .map(|id| find(*id))
            .collect::<Result<Vec<_>>>()?;
        match self.kind {
            Kind::Boundary => project.trimmed_boundary(self.primary, &self.clips, edge, delta),
            Kind::FadeDuration | Kind::FadeShape => self.fades(project, primary, &clips),
            Kind::Trim => {
                let candidates = clips
                    .iter()
                    .map(|clip| {
                        let asset = project
                            .assets
                            .iter()
                            .find(|asset| asset.id == clip.asset_id)?;
                        if asset.is_audio() {
                            clip.trimmed_by(edge, delta, asset.decoded_frame_count)
                        } else {
                            let mut next = (*clip).clone();
                            let (start, length) = coordinates(clip, edge, delta)?;
                            next.start_frame = start;
                            next.length_frames = length;
                            Some(next)
                        }
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| Error("Clip trim exceeds its limits".into()))?;
                project.trimmed_clips(&candidates, edge)
            }
            Kind::Repeat => {
                let candidates = clips
                    .iter()
                    .map(|clip| project.looped_clip(clip, edge, delta))
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| Error("Clip repeat exceeds its limits".into()))?;
                project.resized_clips(&candidates, edge)
            }
            Kind::Stretch => {
                let length = (i128::from(primary.length_frames)
                    + if self.left { -delta } else { delta })
                .max(1);
                let ratio = (length as f64) / primary.length_frames as f64;
                let mut min_ratio: f64 = 0.0;
                let mut max_ratio: f64 = f64::INFINITY;
                for clip in &clips {
                    let current = clip.stretch.map_or(1.0, |stretch| stretch.ratio());
                    let limit = if self.left {
                        clip.end()
                    } else {
                        u64::MAX - clip.start_frame
                    };
                    min_ratio = min_ratio
                        .max(0.125 / current)
                        .max(1.0 / clip.length_frames as f64);
                    max_ratio = max_ratio
                        .min(8.0 / current)
                        .min(limit as f64 / clip.length_frames as f64);
                }
                if min_ratio > max_ratio {
                    return Err(Error("The clips have no common stretch range".into()));
                }
                let ratio = ratio.clamp(min_ratio, max_ratio);
                let candidates = clips
                    .iter()
                    .map(|clip| {
                        let length = (clip.length_frames as f64 * ratio).round() as u64;
                        let start = if self.left {
                            clip.end().checked_sub(length)?
                        } else {
                            clip.start_frame
                        };
                        let mut next = project.stretched_clip(clip, start, length)?;
                        let asset = project
                            .assets
                            .iter()
                            .find(|asset| asset.id == clip.asset_id)?;
                        let available = next.source_length(asset.decoded_frame_count)?;
                        let used = next.repeat.map_or_else(
                            || {
                                if asset.is_audio() {
                                    length
                                } else {
                                    project.midi_reference_position(&next, next.end())
                                }
                            },
                            |repeat| repeat.length_frames,
                        );
                        next.source_offset_frame =
                            next.source_offset_frame.min(available.checked_sub(used)?);
                        Some(next)
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| Error("Clip stretch exceeds its limits".into()))?;
                project.stretched_clips(&candidates, edge)
            }
        }
    }

    fn fades(&self, project: &Project, primary: &Clip, clips: &[&Clip]) -> Result<Project> {
        let mut next = project.clone();
        let primary_fade = if self.left {
            primary.fades.fade_in
        } else {
            primary.fades.fade_out
        };
        let direction = if self.left { 1.0 } else { -1.0 };
        for original in clips {
            if !project
                .assets
                .iter()
                .any(|asset| asset.id == original.asset_id && asset.is_audio())
            {
                continue;
            }
            let mut fade = if self.left {
                original.fades.fade_in
            } else {
                original.fades.fade_out
            };
            let previous = fade;
            match self.kind {
                Kind::FadeShape if fade.length_frames > 0 => {
                    let horizontal =
                        self.delta as f64 * direction / primary_fade.length_frames.max(1) as f64;
                    fade.midpoint = (fade.midpoint + self.level_delta)
                        .clamp(ClipFade::MIN_LEVEL, ClipFade::MAX_LEVEL);
                    fade.midpoint_position = (fade.midpoint_position + horizontal as f32)
                        .clamp(ClipFade::MIN_POSITION, ClipFade::MAX_POSITION);
                }
                Kind::FadeDuration => {
                    let old = fade.length_frames as f64 * if fade.crossfade { -1.0 } else { 1.0 };
                    let signed = old + self.delta as f64 * direction;
                    let outward = signed < 0.0;
                    fade.length_frames = (signed.abs().round() as u64)
                        .min(project.clip_fade_limit(original.id, self.left, outward));
                    fade.crossfade = outward && fade.length_frames > 0;
                }
                _ => continue,
            }
            if fade == previous {
                continue;
            }
            let mut fades = next
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == original.id)
                .ok_or_else(|| Error("Clip was not found".into()))?
                .fades;
            if self.left {
                fades.fade_in = fade;
            } else {
                fades.fade_out = fade;
            }
            next.edit(Edit::SetClipFades {
                clip_id: original.id,
                fades,
            })?;
        }
        Ok(next)
    }
}

fn coordinates(clip: &Clip, edge: ClipEdge, delta: i128) -> Option<(u64, u64)> {
    let start = i128::from(clip.start_frame);
    let end = i128::from(clip.end());
    let (a, b) = match edge {
        ClipEdge::Left => ((start + delta).max(0), end),
        ClipEdge::Right => (start, (end + delta).min(i128::from(u64::MAX))),
    };
    (b > a).then_some((a as u64, (b - a) as u64))
}
