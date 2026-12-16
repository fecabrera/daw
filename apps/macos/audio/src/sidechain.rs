//! Control-thread access to visible sidechain plots.
use crate::TimelineAudio;
use daw_core::Id;
use daw_output::AudioOutput;
use daw_unit_core::{AudioSidechain, SidechainCurve};
use std::{collections::HashMap, ffi::CStr, os::raw::c_char, sync::Mutex};

#[derive(Default)]
pub struct Monitors(Mutex<HashMap<(Id, Id), Monitor>>);

#[derive(Default)]
struct Monitor {
    views: usize,
    reading: TimelineAudioSidechainReading,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TimelineAudioSidechainReading {
    input: f32,
    value: f32,
    peak_input: f32,
    peak_value: f32,
    active: bool,
}

impl Monitors {
    pub fn refresh(&self, output: Option<&AudioOutput>) {
        for (&(route, source), monitor) in self.0.lock().unwrap().iter_mut() {
            monitor.reading = output
                .and_then(|output| output.sidechain_reading(route, source))
                .filter(|values| values.iter().all(|value| value.is_finite()))
                .map(
                    |[input, value, peak_input, peak_value]| TimelineAudioSidechainReading {
                        input,
                        value,
                        peak_input,
                        peak_value,
                        active: true,
                    },
                )
                .unwrap_or_default();
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_monitor_sidechain(
    audio: *const TimelineAudio,
    route: *const c_char,
    source: *const c_char,
    enabled: bool,
) {
    let Ok(route) = Id::try_parse_ascii(unsafe { CStr::from_ptr(route) }.to_bytes()) else {
        return;
    };
    let Ok(source) = Id::try_parse_ascii(unsafe { CStr::from_ptr(source) }.to_bytes()) else {
        return;
    };
    let mut monitors = unsafe { &*audio }.shared.sidechains.0.lock().unwrap();
    if enabled {
        monitors.entry((route, source)).or_default().views += 1;
    } else if let std::collections::hash_map::Entry::Occupied(mut monitor) =
        monitors.entry((route, source))
    {
        if monitor.get().views == 1 {
            monitor.remove();
        } else {
            monitor.get_mut().views -= 1;
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_sidechain_reading(
    audio: *const TimelineAudio,
    route: *const c_char,
    source: *const c_char,
) -> TimelineAudioSidechainReading {
    let Ok(route) = Id::try_parse_ascii(unsafe { CStr::from_ptr(route) }.to_bytes()) else {
        return TimelineAudioSidechainReading::default();
    };
    let Ok(source) = Id::try_parse_ascii(unsafe { CStr::from_ptr(source) }.to_bytes()) else {
        return TimelineAudioSidechainReading::default();
    };
    unsafe { &*audio }
        .shared
        .sidechains
        .0
        .lock()
        .unwrap()
        .get(&(route, source))
        .map(|monitor| monitor.reading)
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_sidechain_curve(
    lower: f32,
    upper: f32,
    amplitude: bool,
    invert: bool,
    samples: *mut f32,
    count: usize,
) -> bool {
    if !lower.is_finite()
        || !upper.is_finite()
        || lower >= upper
        || samples.is_null()
        || count != 161
    {
        return false;
    }
    let settings = AudioSidechain {
        lower_db: lower,
        upper_db: upper,
        curve: if amplitude {
            SidechainCurve::Amplitude
        } else {
            SidechainCurve::Decibels
        },
        invert,
        ..AudioSidechain::new(Id::nil())
    };
    let samples = unsafe { std::slice::from_raw_parts_mut(samples, count) };
    for (index, value) in samples.iter_mut().enumerate() {
        let db = lower + index as f32 / 160.0 * (upper - lower);
        *value = settings.map(10.0_f32.powf(db / 20.0));
    }
    true
}
