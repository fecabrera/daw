//! Shared worker transaction for clip transforms and instrument sample preparation.
use super::*;
impl DawUi {
    pub(super) fn timeline_clip_project(&self) -> &daw_core::Project {
        self.placement_preview
            .as_ref()
            .unwrap_or(&self.session.project)
    }

    pub(super) fn reject_pending_audio_transform(&mut self) -> bool {
        if self.media_ready() {
            return false;
        }
        let message = "Wait for project audio before changing audio transforms or sources.";
        if !self.notices.iter().any(|notice| notice == message) {
            self.notices.push(message.into());
        }
        true
    }
    /// MIDI edits enter logical history immediately; source/transform transactions
    /// retain complete-session publication and wait for pending audio first.
    pub(super) fn prepare_audio_edit(
        &mut self,
        project: &daw_core::Project,
        placement: Option<(Id, Vec<Id>)>,
    ) -> bool {
        if !self.session.audio_preparation_needed(project) {
            return false;
        }
        if self.session.background_preparation_compatible(project) {
            self.session.project = project.clone();
            if let Some((track, clips)) = placement {
                self.select_track(track, false);
                self.selected_clip = clips.first().copied();
                self.selected_clips = clips.into_iter().collect();
            }
            self.prune_project_selection();
            self.changed();
            self.queue_background_media();
            return true;
        }
        if self.reject_pending_audio_transform() {
            return true;
        }
        if let Some(output) = &self.output {
            output.status.performance.media_preparation_requested();
        }
        let mut session = self.session.clone();
        session.project = project.clone();
        let layer_selection = self
            .instrument_ui
            .track
            .zip(self.instrument_ui.selected_layer)
            .filter(|(track, layer)| {
                project
                    .instrument_settings(*track)
                    .is_some_and(|i| i.main.id == *layer || i.layers.iter().any(|l| l.id == *layer))
            })
            .map(|(track, layer)| (track, layer, self.instrument_ui.selected_layers.clone()));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = cancel.clone();
        let preview = placement.as_ref().map(|_| project.clone());
        let pending_tempo_points = (project.tempo_bpm != self.session.project.tempo_bpm
            || project.timing.tempos != self.session.project.timing.tempos)
            .then(|| project.tempo_events());
        self.run_job("Preparing audio", move || {
            session
                .prepare_stretches_cancellable(&|| flag.load(std::sync::atomic::Ordering::Relaxed))
                .map_err(|e| e.to_string())?;
            Ok(Job::PreparedEdit {
                session,
                placement,
                layer_selection,
            })
        });
        self.placement_preview = preview;
        self.arrangement.pending_tempo_points = pending_tempo_points;
        self.settings_cancel = Some(cancel);
        true
    }
}
