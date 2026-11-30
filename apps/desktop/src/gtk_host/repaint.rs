//! Transfer repaint deadlines from worker threads to the GTK main context.
use super::*;
use std::{
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    sync::Mutex,
};

#[derive(Default)]
struct Deadline(Mutex<Option<Instant>>);

impl Deadline {
    fn request(&self, at: Instant) -> bool {
        let mut pending = self.0.lock().unwrap();
        if pending.is_some_and(|old| old <= at) {
            return false;
        }
        *pending = Some(at);
        true
    }

    fn time_left(&self, now: Instant) -> Option<Duration> {
        let mut pending = self.0.lock().unwrap();
        let left = pending.as_ref()?.saturating_duration_since(now);
        if left.is_zero() {
            pending.take();
        }
        Some(left)
    }
}

struct Schedule {
    pending: Arc<Deadline>,
    timer: Cell<Option<glib::SourceId>>,
    draw: Box<dyn Fn()>,
}

impl Schedule {
    fn update(self: &Rc<Self>) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        let Some(left) = self.pending.time_left(Instant::now()) else {
            return;
        };
        if left.is_zero() {
            (self.draw)();
        } else {
            // GLib accepts whole milliseconds. Round up so an early timer never
            // repeatedly re-arms at zero while the retained deadline is in the future.
            let millis = left
                .as_nanos()
                .div_ceil(1_000_000)
                .min(u128::from(u32::MAX));
            let weak = Rc::downgrade(self);
            self.timer.set(Some(glib::timeout_add_local_once(
                Duration::from_millis(millis as u64),
                move || {
                    if let Some(schedule) = weak.upgrade() {
                        schedule.timer.take();
                        schedule.update();
                    }
                },
            )));
        }
    }
}

pub(super) struct Repaint {
    wake: Option<glib::SourceId>,
    schedule: Rc<Schedule>,
    _signal: Option<Arc<UnixStream>>,
}

impl Repaint {
    pub(super) fn new(ctx: &egui::Context, area: &gtk4::GLArea) -> Self {
        let weak = area.downgrade();
        let repaint = Self::connect(ctx, move || {
            if let Some(area) = weak.upgrade() {
                area.queue_render();
            }
        });
        area.queue_render();
        repaint
    }

    fn connect(ctx: &egui::Context, draw: impl Fn() + 'static) -> Self {
        let pending = Arc::new(Deadline::default());
        let schedule = Rc::new(Schedule {
            pending: pending.clone(),
            timer: Cell::new(None),
            draw: Box::new(draw),
        });
        let receiver = Rc::downgrade(&schedule);
        let (wake, signal) = match signal_pair() {
            Ok((mut reader, writer)) => {
                let writer = Arc::new(writer);
                let signal = Arc::downgrade(&writer);
                ctx.set_request_repaint_callback(move |info| {
                    if let Some(writer) = signal.upgrade()
                        && let Some(at) = Instant::now().checked_add(info.delay)
                        && pending.request(at)
                    {
                        // A full nonblocking socket already has a wake queued.
                        while let Err(error) = (&*writer).write(&[0]) {
                            if error.kind() != io::ErrorKind::Interrupted {
                                break;
                            }
                        }
                    }
                });
                let source = glib::source::unix_fd_add_local(
                    reader.as_raw_fd(),
                    glib::IOCondition::IN,
                    move |_, _| {
                        let mut bytes = [0; 64];
                        let _ = reader.read(&mut bytes);
                        if let Some(schedule) = receiver.upgrade() {
                            schedule.update();
                        }
                        glib::ControlFlow::Continue
                    },
                );
                (source, Some(writer))
            }
            Err(error) => {
                tracing::warn!(%error, "Using timed GTK repaint fallback");
                ctx.set_request_repaint_callback(move |info| {
                    if let Some(at) = Instant::now().checked_add(info.delay) {
                        pending.request(at);
                    }
                });
                let source = glib::timeout_add_local(Duration::from_millis(16), move || {
                    if let Some(schedule) = receiver.upgrade()
                        && schedule.pending.time_left(Instant::now()) == Some(Duration::ZERO)
                    {
                        (schedule.draw)();
                    }
                    glib::ControlFlow::Continue
                });
                (source, None)
            }
        };
        Self {
            wake: Some(wake),
            schedule,
            _signal: signal,
        }
    }
}

impl Drop for Repaint {
    fn drop(&mut self) {
        if let Some(timer) = self.schedule.timer.take() {
            timer.remove();
        }
        if let Some(wake) = self.wake.take() {
            wake.remove();
        }
    }
}

fn signal_pair() -> io::Result<(UnixStream, UnixStream)> {
    let (reader, writer) = UnixStream::pair()?;
    reader.set_nonblocking(true)?;
    writer.set_nonblocking(true)?;
    Ok((reader, writer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_wake_rearms_an_earlier_deadline_on_the_main_context() {
        let context = egui::Context::default();
        for _ in 0..3 {
            context
                .run_ui(Default::default(), |_| {})
                .textures_delta
                .clear();
        }
        let draws = Rc::new(Cell::new(0));
        let main_loop = glib::MainLoop::new(None, false);
        let repaint = Repaint::connect(&context, {
            let draws = draws.clone();
            let main_loop = main_loop.clone();
            move || {
                draws.set(draws.get() + 1);
                main_loop.quit();
            }
        });
        context.request_repaint_after(Duration::from_secs(30));
        // Arm the original timer before the worker posts a shorter deadline.
        assert!(glib::MainContext::default().iteration(false));
        let timer = repaint.schedule.timer.take();
        assert!(timer.is_some());
        repaint.schedule.timer.set(timer);
        std::thread::spawn(move || context.request_repaint())
            .join()
            .unwrap();
        let watchdog = glib::timeout_add_local(Duration::from_secs(2), {
            let main_loop = main_loop.clone();
            move || {
                main_loop.quit();
                glib::ControlFlow::Continue
            }
        });
        main_loop.run();
        watchdog.remove();
        assert_eq!(draws.get(), 1);
    }

    #[test]
    fn earlier_deadline_supersedes_timer_and_new_work_survives_consumption() {
        let pending = Deadline::default();
        let now = Instant::now();
        let soon = Duration::from_millis(16);
        let later = Duration::from_millis(100);
        assert!(pending.request(now + later));
        assert_eq!(pending.time_left(now), Some(later));
        assert!(pending.request(now + soon));
        assert!(!pending.request(now + later));
        assert_eq!(pending.time_left(now), Some(soon));
        assert_eq!(pending.time_left(now + soon), Some(Duration::ZERO));
        assert!(pending.request(now + later));
        assert_eq!(pending.time_left(now + soon), Some(later - soon));
    }
}
