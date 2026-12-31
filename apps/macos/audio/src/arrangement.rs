use daw_core::{
    ArrangementMarker, ClipEdge, Edit, Id, Project, SignatureEvent, TempoEvent, TimeSignature,
};
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Lane {
    Marker,
    Tempo,
    Signature,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Edge {
    Left,
    Right,
}

impl From<Edge> for ClipEdge {
    fn from(edge: Edge) -> Self {
        match edge {
            Edge::Left => Self::Left,
            Edge::Right => Self::Right,
        }
    }
}

#[derive(Deserialize)]
struct Item {
    lane: Lane,
    id: Option<Id>,
}

impl Item {
    fn identifies(&self, id: Id, frame: u64) -> bool {
        self.id.map_or(frame == 0, |selected| selected == id)
    }
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
enum Operation {
    Add {
        lane: Lane,
        id: Id,
        frame: u64,
        signature: Option<TimeSignature>,
    },
    Edit {
        item: Item,
        name: Option<String>,
        bpm: Option<f32>,
        signature: Option<TimeSignature>,
    },
    Move {
        item: Item,
        selected: Vec<Id>,
        delta: i64,
        bpm: Option<f32>,
        edge: Option<Edge>,
        linked: bool,
        copy_id: Option<Id>,
    },
    Delete {
        items: Vec<Item>,
    },
}

#[derive(Deserialize)]
#[serde(transparent)]
pub(super) struct Request(Operation);

impl Request {
    pub(super) fn command(self, project: &Project) -> Result<Edit, String> {
        match self.0 {
            Operation::Add {
                lane,
                id,
                frame,
                signature,
            } => add(project, lane, id, frame, signature),
            Operation::Edit {
                item,
                name,
                bpm,
                signature,
            } => match item.lane {
                Lane::Marker => {
                    let mut markers = project.markers.clone();
                    let marker = markers
                        .iter_mut()
                        .find(|event| item.id == Some(event.id))
                        .ok_or_else(missing)?;
                    marker.name = name.ok_or_else(missing)?.trim().into();
                    Ok(Edit::SetMarkers { markers })
                }
                Lane::Tempo => {
                    let mut events = project.tempo_events();
                    let event = events
                        .iter_mut()
                        .find(|event| item.identifies(event.id, event.start_frame))
                        .ok_or_else(missing)?;
                    let bpm = bpm.ok_or_else(missing)?;
                    if event.bpm == bpm {
                        return Ok(Edit::Batch(Vec::new()));
                    }
                    event.bpm = bpm;
                    Ok(Edit::SetTempoEvents { events })
                }
                Lane::Signature => {
                    let mut events = project.signature_events();
                    let event = events
                        .iter_mut()
                        .find(|event| item.identifies(event.id, event.start_frame))
                        .ok_or_else(missing)?;
                    let signature = signature.ok_or_else(missing)?;
                    if event.signature == signature {
                        return Ok(Edit::Batch(Vec::new()));
                    }
                    event.signature = signature;
                    Ok(Edit::SetSignatureEvents { events })
                }
            },
            Operation::Move {
                item,
                selected,
                delta,
                bpm,
                edge,
                linked,
                copy_id,
            } => {
                let edge = edge.map(ClipEdge::from);
                match item.lane {
                    Lane::Marker => {
                        let markers = project
                            .edited_sections(
                                item.id.ok_or_else(missing)?,
                                &selected,
                                edge,
                                i128::from(delta),
                                linked,
                            )
                            .map_err(|error| error.to_string())?;
                        Ok(Edit::SetMarkers { markers })
                    }
                    Lane::Signature => {
                        let id = item.id.unwrap_or_else(|| project.signature_events()[0].id);
                        let events = project
                            .edited_signature_blocks(id, &selected, edge, i128::from(delta), linked)
                            .map_err(|error| error.to_string())?;
                        Ok(Edit::SetSignatureEvents { events })
                    }
                    Lane::Tempo => {
                        let original = project.tempo_events();
                        let event = original
                            .iter()
                            .find(|event| item.identifies(event.id, event.start_frame))
                            .ok_or_else(missing)?;
                        let (events, _) = project
                            .placed_tempo_point(
                                event.id,
                                event.start_frame.saturating_add_signed(delta),
                                bpm,
                                copy_id,
                            )
                            .map_err(|error| error.to_string())?;
                        if events == original {
                            return Ok(Edit::Batch(Vec::new()));
                        }
                        Ok(Edit::SetTempoEvents { events })
                    }
                }
            }
            Operation::Delete { items } => Ok(delete(project, &items)),
        }
    }
}

fn missing() -> String {
    "The arrangement event or its edited value is missing.".into()
}

fn add(
    project: &Project,
    lane: Lane,
    id: Id,
    frame: u64,
    signature: Option<TimeSignature>,
) -> Result<Edit, String> {
    let clock = project.musical_clock().map_err(|error| error.to_string())?;
    Ok(match lane {
        Lane::Marker => {
            let mut markers = project.markers.clone();
            let mut marker = ArrangementMarker {
                id,
                start_frame: frame,
                name: "New section".into(),
                length_frames: None,
            };
            let end = clock
                .section_end_frame(&marker)
                .map_err(|error| error.to_string())?;
            marker.length_frames = Some(end - frame);
            markers.push(marker);
            Edit::SetMarkers { markers }
        }
        Lane::Tempo => {
            let mut events = project.tempo_events();
            if events.iter().any(|event| event.start_frame == frame) {
                return Ok(Edit::Batch(Vec::new()));
            }
            events.push(TempoEvent {
                id,
                start_frame: frame,
                bpm: clock.tempo_at(frame),
            });
            Edit::SetTempoEvents { events }
        }
        Lane::Signature => {
            let mut events = project.signature_events();
            if events.iter().any(|event| event.start_frame == frame) {
                return Ok(Edit::Batch(Vec::new()));
            }
            events.push(SignatureEvent {
                id,
                start_frame: frame,
                signature: signature.unwrap_or_else(|| clock.signature_at(frame)),
            });
            Edit::SetSignatureEvents { events }
        }
    })
}

fn delete(project: &Project, items: &[Item]) -> Edit {
    let selected = |lane, id| {
        items
            .iter()
            .any(|item| item.lane == lane && item.id == Some(id))
    };
    let mut edits = Vec::new();
    let mut markers = project.markers.clone();
    markers.retain(|event| !selected(Lane::Marker, event.id));
    if markers.len() != project.markers.len() {
        edits.push(Edit::SetMarkers { markers });
    }

    let mut events = project.signature_events();
    let count = events.len();
    events.retain(|event| event.start_frame == 0 || !selected(Lane::Signature, event.id));
    if events.len() != count {
        edits.push(Edit::SetSignatureEvents { events });
    }

    let mut events = project.tempo_events();
    let count = events.len();
    let origin = events[0].id;
    events.retain(|event| event.id == origin || !selected(Lane::Tempo, event.id));
    if events.len() != count {
        edits.push(Edit::SetTempoEvents { events });
    }
    Edit::Batch(edits)
}
