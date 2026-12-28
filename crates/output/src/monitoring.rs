//! Bounded device-input bridge. Live samples never enter the recording journal.
use crate::{DeviceId, recording::InputChannels};
use daw_core::Id;
use daw_engine::live_audio::{INPUT_CHANNELS, InputFrame, LiveAudioInput, LiveAudioRoute};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};

const CAPACITY: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Request {
    pub device: Option<DeviceId>,
    pub routes: Vec<(Id, InputChannels)>,
}

type Routes = Box<[LiveAudioRoute]>;

pub(super) struct Port {
    producer: Mutex<Option<Producer<InputFrame>>>,
    control: Mutex<(Producer<Routes>, Consumer<Routes>)>,
    reader: Mutex<Option<Reader>>,
    input_rate: Arc<AtomicU32>,
    enabled: Arc<AtomicBool>,
    stream_epoch: Arc<AtomicU64>,
}

impl Default for Port {
    fn default() -> Self {
        let (producer, frames) = RingBuffer::new(CAPACITY);
        let (control, updates) = RingBuffer::new(1);
        let (retire, retired) = RingBuffer::new(1);
        let input_rate = Arc::new(AtomicU32::new(0));
        let enabled = Arc::new(AtomicBool::new(false));
        let stream_epoch = Arc::new(AtomicU64::new(0));
        Self {
            producer: Mutex::new(Some(producer)),
            control: Mutex::new((control, retired)),
            reader: Mutex::new(Some(Reader {
                frames,
                updates,
                retire,
                routes: Box::new([]),
                input_rate: input_rate.clone(),
                enabled: enabled.clone(),
                stream_epoch: stream_epoch.clone(),
                epoch: 0,
                rate: 0,
                project_rate: 0,
                project_block: 0,
                phase: 0.0,
                pair: None,
            })),
            input_rate,
            enabled,
            stream_epoch,
        }
    }
}

impl Port {
    pub fn reader(&self, rate: u32, block: usize) -> Reader {
        let mut reader = self.reader.lock().unwrap().take().unwrap();
        reader.project_rate = rate;
        reader.project_block = block;
        reader
    }

    pub fn clear(&self) {
        self.enabled.store(false, Ordering::Release);
    }

    // Ownership of the control queue stays on the worker. The callback
    // returns previous route lists so it never frees them.
    pub fn publish(&self, request: Option<&Request>) -> bool {
        let mut control = self.control.lock().unwrap();
        while control.1.pop().is_ok() {}
        if control.0.slots() == 0 {
            return false;
        }
        let routes: Routes = request
            .into_iter()
            .flat_map(|request| &request.routes)
            .filter_map(|&(track, route)| {
                let left = usize::from(route.first);
                let right = left + usize::from(route.stereo);
                (right < INPUT_CHANNELS).then_some(LiveAudioRoute {
                    track,
                    left,
                    right,
                    mono: !route.stereo,
                })
            })
            .collect();
        let enabled = !routes.is_empty();
        let sent = control.0.push(routes).is_ok();
        if sent {
            self.enabled.store(enabled, Ordering::Release);
        }
        sent
    }
}

pub(super) struct Writer {
    port: Arc<Port>,
    frames: Option<Producer<InputFrame>>,
}

impl Writer {
    pub fn new(port: Arc<Port>, rate: u32) -> Option<Self> {
        let frames = port.producer.lock().unwrap().take()?;
        port.input_rate.store(rate, Ordering::Relaxed);
        port.stream_epoch.fetch_add(1, Ordering::Release);
        Some(Self {
            port,
            frames: Some(frames),
        })
    }

    pub fn write<T>(&mut self, raw: &[T])
    where
        T: cpal::SizedSample,
        f32: cpal::FromSample<T>,
    {
        let frames = self.frames.as_mut().unwrap();
        if !self.port.enabled.load(Ordering::Relaxed) || frames.slots() == 0 {
            return;
        }
        let mut frame = [0.0; INPUT_CHANNELS];
        for (sample, &raw) in frame.iter_mut().zip(raw) {
            let value = <f32 as cpal::Sample>::from_sample(raw);
            if value.is_finite() {
                *sample = value;
            }
        }
        let _ = frames.push(frame);
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.port.input_rate.store(0, Ordering::Relaxed);
        self.port.stream_epoch.fetch_add(1, Ordering::Release);
        *self.port.producer.lock().unwrap() = self.frames.take();
    }
}

pub(super) struct Reader {
    frames: Consumer<InputFrame>,
    updates: Consumer<Routes>,
    retire: Producer<Routes>,
    routes: Routes,
    input_rate: Arc<AtomicU32>,
    enabled: Arc<AtomicBool>,
    stream_epoch: Arc<AtomicU64>,
    epoch: u64,
    rate: u32,
    project_rate: u32,
    project_block: usize,
    phase: f64,
    pair: Option<[InputFrame; 2]>,
}

impl Reader {
    pub fn update(&mut self) {
        let epoch = self.stream_epoch.load(Ordering::Acquire);
        let mut clear = self.epoch != epoch;
        self.epoch = epoch;
        self.rate = self.input_rate.load(Ordering::Relaxed);
        if self.retire.slots() > 0
            && let Ok(routes) = self.updates.pop()
        {
            clear = true;
            let _ = self
                .retire
                .push(std::mem::replace(&mut self.routes, routes));
        }
        if clear || self.routes.is_empty() {
            self.discard(self.frames.slots());
            self.pair = None;
        } else {
            let target = self.target();
            let queued = self.frames.slots();
            if queued > (target * 4).min(CAPACITY * 3 / 4) {
                self.discard(queued - target);
                self.pair = None;
            }
        }
    }

    fn discard(&mut self, count: usize) {
        if let Ok(chunk) = self.frames.read_chunk(count) {
            chunk.commit_all();
        }
    }

    fn target(&self) -> usize {
        let input_block = self
            .project_block
            .saturating_mul(self.rate as usize)
            .div_ceil(self.project_rate as usize);
        (self.rate as usize / 80)
            .max(input_block + 2)
            .clamp(2, CAPACITY / 2)
    }

    fn interpolate(&mut self) -> Option<InputFrame> {
        let target = self.target();
        let queued = self.frames.slots();
        let [mut previous, mut next] = match self.pair {
            Some(pair) => pair,
            None if queued >= target => {
                self.phase = 0.0;
                [self.frames.pop().ok()?, self.frames.pop().ok()?]
            }
            None => return None,
        };
        while self.phase >= 1.0 {
            previous = next;
            next = self.frames.pop().ok()?;
            self.phase -= 1.0;
        }
        let phase = self.phase as f32;
        let frame = std::array::from_fn(|i| previous[i] + (next[i] - previous[i]) * phase);
        self.pair = Some([previous, next]);
        // Independent clocks drift. Adjust gradually around the target fill,
        // with a separate bounded catch-up for callback stalls.
        let correction = ((queued as f64 / target as f64 - 1.0) * 0.002).clamp(-0.005, 0.005);
        self.phase += f64::from(self.rate) / f64::from(self.project_rate) * (1.0 + correction);
        Some(frame)
    }
}

impl LiveAudioInput for Reader {
    fn next_frame(&mut self) -> InputFrame {
        let frame = self.interpolate();
        if frame.is_none() {
            self.pair = None;
        }
        frame.unwrap_or([0.0; INPUT_CHANNELS])
    }

    fn routes(&self) -> &[LiveAudioRoute] {
        if self.rate == 0 || !self.enabled.load(Ordering::Acquire) {
            &[]
        } else {
            &self.routes
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_independent_input_and_discards_queued_audio_on_detach() {
        let port = Arc::new(Port::default());
        let mut reader = port.reader(48_000, 512);
        let mut writer = Writer::new(port.clone(), 44_100).unwrap();
        let track = Id::new_v4();
        assert!(port.publish(Some(&Request {
            device: None,
            routes: vec![(
                track,
                InputChannels {
                    first: 1,
                    stereo: true
                }
            )],
        })));
        reader.update();
        for _ in 0..1024 {
            writer.write(&[0.9, 0.1, 0.2]);
        }
        assert_eq!(reader.routes()[0].track, track);
        for _ in 0..1000 {
            let frame = reader.next_frame();
            assert_eq!(frame[1..3], [0.1, 0.2]);
        }
        assert!(reader.next_frame()[1] > 0.0);
        port.clear();
        assert!(reader.routes().is_empty());
        drop(writer);
        let mut restarted = Writer::new(port.clone(), 44_100).unwrap();
        reader.update();
        assert_eq!(reader.frames.slots(), 0);
        restarted.write(&[0.0, 0.5, 0.5]);
        assert_eq!(reader.next_frame(), [0.0; INPUT_CHANNELS]);
    }
}
