//! Immediate, cancellable maintenance of the live source inventory.
use super::*;
use std::sync::{Arc, atomic::AtomicBool};

pub(super) struct Pending {
    ticket: Id,
    project: Id,
    folder: Option<PathBuf>,
    view: ViewMode,
    revision: u64,
    navigation_revision: u64,
    clipboard: Option<String>,
    focus: Option<egui::Id>,
    pub(super) cancel: Arc<AtomicBool>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl DawUi {
    pub(super) fn source_operation_preserves_selection(&self) -> bool {
        self.collection_preserves_selection()
            || self.source_cleanup.as_ref().is_some_and(|state| {
                state.project == self.session.project.project_id && state.view == self.view_mode
            })
            || self.cleanup_restore_focus.is_some()
    }

    fn cleanup_clipboard(&self) -> Option<&ClipClipboard> {
        self.clip_clipboard
            .as_ref()
            .filter(|clipboard| clipboard.project == self.session.project.project_id)
    }

    pub(super) fn clean_up_sources(&mut self) {
        self.ensure_history();
        let Some(history) = self.history.as_mut() else {
            return;
        };
        // The menu release settles the previous gesture before capture.
        history.finish_group();
        let history = history.clone();
        let clipboard = self.cleanup_clipboard();
        let roots = clipboard
            .into_iter()
            .flat_map(|state| state.clips.iter().map(|entry| entry.clip.asset_id))
            .collect();
        let ticket = Id::new_v4();
        let cancel = Arc::new(AtomicBool::new(false));
        let session = self.session.clone();
        self.source_cleanup = Some(Pending {
            ticket,
            project: session.project.project_id,
            folder: session.folder.clone(),
            view: self.view_mode,
            revision: self.change_revision,
            navigation_revision: self.navigation_revision,
            clipboard: clipboard.map(|state| state.token.clone()),
            focus: self.collection_focus,
            cancel: cancel.clone(),
        });
        self.settings_cancel = Some(cancel.clone());
        self.run_captured_job("Checking for unused project sources…", move || {
            let result = daw_project::SourceCleanup::prepare(session, history, roots, || {
                cancel.load(Ordering::Relaxed)
            });
            Ok(Job::SourcesCleaned(ticket, Box::new(result)))
        });
    }

    pub(super) fn finish_source_cleanup(
        &mut self,
        ticket: Id,
        result: daw_project::Result<Option<daw_project::SourceCleanup>>,
    ) {
        let Some(state) = self.source_cleanup.take_if(|state| state.ticket == ticket) else {
            return;
        };
        if self.session.project.project_id != state.project || self.view_mode != state.view {
            return;
        }
        self.cleanup_restore_focus = Some(state.focus);
        if state.cancel.load(Ordering::Relaxed)
            || self.error.is_some()
            || self.session.folder != state.folder
            || self.change_revision != state.revision
            || self.navigation_revision != state.navigation_revision
            || self.cleanup_clipboard().map(|state| state.token.as_str())
                != state.clipboard.as_deref()
        {
            self.source_operation_message = Some("Source cleanup cancelled".into());
            return;
        }
        match result {
            Ok(Some(candidate)) => {
                let Some(history) = self
                    .history
                    .as_mut()
                    .filter(|history| history.project_id() == state.project)
                else {
                    self.fail("Source cleanup failed. Project history is unavailable.");
                    return;
                };
                let count = candidate.removed();
                let retired = candidate.publish(&mut self.session, history);
                std::thread::spawn(move || drop(retired));
                self.dirty = !history.is_saved()
                    || self.navigation_revision != self.saved_navigation_revision;
                self.advance_change_revision();
                let sources = if count == 1 { "source" } else { "sources" };
                let save = if self.dirty {
                    " Save to keep the changes."
                } else {
                    ""
                };
                self.source_operation_message =
                    Some(format!("Removed {count} unused {sources}.{save}"));
            }
            Ok(None) => self.source_operation_message = Some("No unused project sources".into()),
            Err(error) => self.fail(format!("Source cleanup failed. {error}")),
        }
    }

    pub(super) fn fail_source_cleanup(&mut self, error: String) {
        if let Some(state) = &self.source_cleanup {
            self.finish_source_cleanup(state.ticket, Err(daw_project::Error(error)));
        }
    }

    pub(super) fn restore_cleanup_focus(&mut self, ctx: &egui::Context) {
        if self.project_prompt_kind().is_none()
            && let Some(Some(focus)) = self.cleanup_restore_focus.take()
        {
            crate::unit_power::schedule_focus_id(ctx, focus);
        }
    }
}
