//! Dry device input, sampled at the project's render rate.
use daw_core::Id;

pub const INPUT_CHANNELS: usize = 64;
pub type InputFrame = [f32; INPUT_CHANNELS];

#[derive(Clone, Copy, Debug)]
pub struct LiveAudioRoute {
    pub track: Id,
    pub left: usize,
    pub right: usize,
    pub mono: bool,
}

pub trait LiveAudioInput {
    fn next_frame(&mut self) -> InputFrame;
    fn routes(&self) -> &[LiveAudioRoute];
}

pub(super) type Input<'a> = (&'a [LiveAudioRoute], &'a InputFrame);

pub(super) fn mix(track: Id, input: Option<Input<'_>>, source: &mut ([f32; 2], Option<bool>)) {
    let Some((routes, frame)) = input else { return };
    let Some(route) = routes.iter().find(|route| route.track == track) else {
        return;
    };
    let Some((&left, &right)) = frame.get(route.left).zip(frame.get(route.right)) else {
        return;
    };
    source.0[0] += left;
    source.0[1] += right;
    source.1 = Some(route.mono && source.1.unwrap_or(true));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Renderer;

    struct Source {
        routes: [LiveAudioRoute; 1],
        frame: InputFrame,
    }

    impl LiveAudioInput for Source {
        fn next_frame(&mut self) -> InputFrame {
            self.frame
        }

        fn routes(&self) -> &[LiveAudioRoute] {
            &self.routes
        }
    }

    #[test]
    fn monitor_uses_track_gain_without_advancing_transport_or_entering_offline_mix() {
        let mut plan = crate::tests::plan();
        let track = &mut plan.project.tracks[0];
        track.gain_db = -6.0;
        let mut input = Source {
            routes: [LiveAudioRoute {
                track: track.id,
                left: 0,
                right: 1,
                mono: false,
            }],
            frame: [0.0; INPUT_CHANNELS],
        };
        input.frame[..2].copy_from_slice(&[0.5, 0.25]);
        let mut renderer = Renderer::new(plan.clone());
        assert_eq!(renderer.next_sample(), [0.0; 2]);
        assert_eq!(renderer.playhead, 0);
        let gain = 10.0_f32.powf(-6.0 / 20.0);
        let sample = renderer.next_sample_with_input(Some(&mut input));
        assert!((sample[0] - 0.5 * gain).abs() < 1e-6, "{sample:?}");
        assert!((sample[1] - 0.25 * gain).abs() < 1e-6, "{sample:?}");
        assert_eq!(renderer.playhead, 0);
        let dry = plan.sample_at(1000);
        assert!((dry[0] - 0.25 * gain).abs() < 1e-6, "{dry:?}");
        assert!((dry[1] + 0.25 * gain).abs() < 1e-6, "{dry:?}");
        assert_eq!(renderer.next_sample(), [0.0; 2]);
    }
}
