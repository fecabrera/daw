//! MIDI device ownership stays outside portable project/rendering crates.
use daw_ui::{MidiBackend, MidiConnectError, MidiDevice, MidiIngress};
use midir::{MidiInput, MidiInputConnection};
#[derive(Default)]
pub struct NativeMidi {
    connection: Option<MidiInputConnection<()>>,
}
impl MidiBackend for NativeMidi {
    fn devices(&mut self) -> Result<Vec<MidiDevice>, String> {
        let input = MidiInput::new("SoundDesk device list").map_err(|e| e.to_string())?;
        input
            .ports()
            .iter()
            .map(|p| {
                Ok(MidiDevice {
                    id: p.id(),
                    name: input.port_name(p).map_err(|e| e.to_string())?,
                })
            })
            .collect()
    }
    fn connect(&mut self, device: &str, mut ingress: MidiIngress) -> Result<(), MidiConnectError> {
        self.disconnect();
        let input = MidiInput::new("SoundDesk MIDI input")
            .map_err(|error| MidiConnectError::Other(error.to_string()))?;
        let matching: Vec<_> = input
            .ports()
            .into_iter()
            .filter(|port| port.id() == device)
            .collect();
        let unavailable =
            || "Selected MIDI input is unavailable or its identity is ambiguous".into();
        let port = match matching.as_slice() {
            [port] => port,
            [] => return Err(MidiConnectError::Missing(unavailable())),
            _ => return Err(MidiConnectError::Other(unavailable())),
        };
        self.connection = Some(
            input
                .connect(
                    port,
                    "SoundDesk live input",
                    move |_, bytes, _| ingress.receive(bytes),
                    (),
                )
                .map_err(|error| MidiConnectError::Other(error.to_string()))?,
        );
        Ok(())
    }
    fn disconnect(&mut self) {
        self.connection = None;
    }
}
pub use daw_ui::midi_recovery_root as recovery_root;
