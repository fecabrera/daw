//! egui theme discovery and publication.
use crate::{settings::AppSettings, theme};
use daw_theme::{Catalog, Entry};
pub(super) use daw_theme::{LEGACY_MIDNIGHT_ID, deserialize_custom_id, stock_palette};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
};

#[derive(Clone, Copy)]
pub(super) enum Action {
    Reload,
    OpenFolder,
}

type FolderOpener = fn(&Path) -> Result<(), String>;

#[derive(Default)]
pub(super) struct Runtime {
    pub directory: Option<PathBuf>,
    catalog: Catalog,
    pending: Option<mpsc::Receiver<Result<Option<Catalog>, String>>>,
    open_folder: Option<FolderOpener>,
    error: Option<String>,
}

impl Runtime {
    pub fn set_directory(
        &mut self,
        ctx: &egui::Context,
        directory: Option<PathBuf>,
        open_folder: FolderOpener,
    ) {
        self.pending = None;
        self.directory = directory.filter(|path| path.is_absolute());
        self.open_folder = Some(open_folder);
        self.start(ctx, Action::Reload);
    }

    pub fn entries(&self) -> &[Entry] {
        &self.catalog.entries
    }

    pub fn active(&self, settings: &AppSettings) -> &Entry {
        settings
            .custom_theme_id
            .as_deref()
            .and_then(|id| self.entries().iter().find(|entry| entry.id == id))
            .unwrap_or(&self.entries()[settings.theme.index()])
    }

    pub fn apply(&self, ctx: &egui::Context, settings: &AppSettings) {
        let entry = self.active(settings);
        theme::apply_resolved(ctx, entry.base, entry.colors, settings.accent);
        ctx.request_repaint();
    }

    pub fn sync_settings_surface(&self, ctx: &egui::Context, settings: &AppSettings) {
        let entry = self.active(settings);
        let palette = (entry.base, entry.colors, settings.accent);
        let id = egui::Id::new(("settings-surface-palette", ctx.viewport_id()));
        if ctx.data(|data| data.get_temp(id)) != Some(palette) {
            ctx.data_mut(|data| data.insert_temp(id, palette));
            self.apply(ctx, settings);
        }
    }

    pub fn status(&self) -> impl Iterator<Item = &str> {
        self.error
            .iter()
            .chain(&self.catalog.issues)
            .map(String::as_str)
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn start(&mut self, ctx: &egui::Context, action: Action) {
        let Some(directory) = self.directory.clone().filter(|_| self.pending.is_none()) else {
            return;
        };
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let open_folder = self.open_folder;
        match std::thread::Builder::new()
            .name("theme-discovery".into())
            .spawn(move || {
                let result = match action {
                    Action::Reload => Catalog::scan(&directory).map(Some),
                    Action::OpenFolder => {
                        let open = || {
                            let open_folder = open_folder.ok_or("Folder opener unavailable")?;
                            fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
                            open_folder(&directory)
                        };
                        open()
                            .map(|()| None)
                            .map_err(|error| format!("{}: {error}", directory.display()))
                    }
                };
                let _ = sender.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some(receiver),
            Err(error) => self.error = Some(format!("Cannot start theme discovery: {error}")),
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context, settings: &AppSettings) {
        let Some(result) = self.pending.as_ref().and_then(|receiver| {
            crate::worker_result::poll(receiver, || "Theme discovery stopped".into())
        }) else {
            return;
        };
        self.pending = None;
        match result {
            Ok(Some(catalog)) => {
                self.catalog = catalog;
                self.error = None;
                self.apply(ctx, settings);
            }
            Ok(None) => self.error = None,
            Err(error) => self.error = Some(error),
        }
    }
}

#[cfg(test)]
mod tests;
