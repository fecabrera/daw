//! Prepare source cleanup without changing files, playback or past history.
use crate::{Result, Session, SessionHistory, error, history::PreparedHistoryCurrent};
use daw_core::Id;

pub struct SourceCleanup {
    session: Session,
    current: PreparedHistoryCurrent,
    removed: usize,
}

impl SourceCleanup {
    /// Prepare on a worker. Cancellation and an empty inventory both yield no candidate.
    pub fn prepare(
        mut session: Session,
        history: SessionHistory,
        clipboard: Vec<Id>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<Self>> {
        if cancelled() {
            return Ok(None);
        }
        if session.project.project_id != history.project_id() {
            return Err(error(
                "Source cleanup history belongs to a different project",
            ));
        }
        let staged = session
            .project
            .assets
            .iter()
            .filter(|asset| {
                session.recorded_sources.contains_key(&asset.id) || session.is_temporary_stem(asset)
            })
            .map(|asset| asset.id);
        let unused = session
            .project
            .unused_source_ids(clipboard.into_iter().chain(staged));
        if unused.is_empty() || cancelled() {
            return Ok(None);
        }

        session
            .project
            .assets
            .retain(|asset| !unused.contains(&asset.id));
        session.audio.retain(|id, _| !unused.contains(id));
        session.missing_audio.retain(|id| !unused.contains(id));
        session
            .stretched_audio
            .retain(|key, _| !unused.contains(&key.asset_id));
        session.compound_views.retain(|id, _| !unused.contains(id));
        session.project.validate().map_err(error)?;
        let current = history.prepare_current(&session)?;
        Ok((!cancelled()).then_some(Self {
            session,
            current,
            removed: unused.len(),
        }))
    }

    pub fn removed(&self) -> usize {
        self.removed
    }

    /// Publish only the inventory and its prepared entries. The caller checks
    /// the captured project and history before polling a result into live state.
    /// Drop the returned, retired owners off the audio callback.
    pub fn publish(mut self, live: &mut Session, history: &mut SessionHistory) -> Self {
        std::mem::swap(&mut live.project.assets, &mut self.session.project.assets);
        std::mem::swap(&mut live.audio, &mut self.session.audio);
        std::mem::swap(&mut live.missing_audio, &mut self.session.missing_audio);
        std::mem::swap(&mut live.stretched_audio, &mut self.session.stretched_audio);
        std::mem::swap(&mut live.compound_views, &mut self.session.compound_views);
        history.swap_current(&mut self.current);
        self
    }
}
