//! Shared MIDI broker and recording storage for desktop editors.
mod preview;
mod service;
mod writer;

#[cfg(feature = "native-midi")]
mod native_midi;

#[cfg(feature = "native-midi")]
pub use native_midi::NativeMidi;
pub use preview::{AudioPreview, AudioPreviewBuilder, TakePreview};
pub use service::{
    AudioTake, Command, Message, MidiBackend, MidiConnectError, MidiDevice, MidiIngress, SendError,
    Service,
};

/// Freeze the count-in duration at the selected transport position.
pub fn count_in_frames(project: &daw_core::Project, frame: u64, bars: u8) -> daw_core::Result<u64> {
    let clock = project.musical_clock()?;
    let signature = clock.signature_at(frame);
    Ok((60.0 / f64::from(clock.tempo_at(frame))
        * f64::from(project.sample_rate_hz)
        * f64::from(signature.numerator)
        * 4.0
        / f64::from(signature.denominator)
        * f64::from(bars))
    .round() as u64)
}
