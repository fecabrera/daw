//! Shared theme files, palettes, and catalog validation for desktop applications.
mod document;
pub mod palette;

use document::{Document, validate_contrast};
use palette::Palette;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub const DEFAULT_PAGE_FRAME_ENABLED: bool = true;
pub const DEFAULT_PAGE_FRAME_WIDTH: u8 = 8;
pub const DEFAULT_PAGE_FRAME_CORNERS: u8 = 10;
pub const PAGE_FRAME_WIDTH_RANGE: std::ops::RangeInclusive<u8> = 2..=20;
pub const PAGE_FRAME_CORNERS_RANGE: std::ops::RangeInclusive<u8> = 0..=20;
pub const DEFAULT_MIXER_FADER_HEIGHT: u16 = 150;

/// SoundDesk's accent and the saved Material Design color families.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentColor {
    #[default]
    SoundDeskLime,
    Red,
    Pink,
    Purple,
    DeepPurple,
    Indigo,
    Blue,
    LightBlue,
    Cyan,
    Teal,
    Green,
    LightGreen,
    Lime,
    Yellow,
    Amber,
    Orange,
    DeepOrange,
    Brown,
    Grey,
    BlueGrey,
}

impl AccentColor {
    pub const ALL: [Self; 20] = [
        Self::SoundDeskLime,
        Self::Red,
        Self::Pink,
        Self::Purple,
        Self::DeepPurple,
        Self::Indigo,
        Self::Blue,
        Self::LightBlue,
        Self::Cyan,
        Self::Teal,
        Self::Green,
        Self::LightGreen,
        Self::Lime,
        Self::Yellow,
        Self::Amber,
        Self::Orange,
        Self::DeepOrange,
        Self::Brown,
        Self::Grey,
        Self::BlueGrey,
    ];

    pub const CHOICES: [Self; 9] = [
        Self::SoundDeskLime,
        Self::Red,
        Self::DeepOrange,
        Self::Amber,
        Self::Green,
        Self::Indigo,
        Self::DeepPurple,
        Self::Pink,
        Self::BlueGrey,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::SoundDeskLime => "Lime",
            Self::Red => "Red",
            Self::Pink => "Pink",
            Self::Purple => "Purple",
            Self::DeepPurple => "Deep Purple",
            Self::Indigo => "Indigo",
            Self::Blue => "Blue",
            Self::LightBlue => "Light Blue",
            Self::Cyan => "Cyan",
            Self::Teal => "Teal",
            Self::Green => "Green",
            Self::LightGreen => "Light Green",
            Self::Lime => "Material Lime",
            Self::Yellow => "Yellow",
            Self::Amber => "Amber",
            Self::Orange => "Orange",
            Self::DeepOrange => "Deep Orange",
            Self::Brown => "Brown",
            Self::Grey => "Grey",
            Self::BlueGrey => "Blue Grey",
        }
    }

    /// Use the same color for the application accent and its Settings swatch.
    pub const fn rgb(self) -> u32 {
        match self {
            Self::SoundDeskLime => 0xc3e157,
            Self::Red => 0xef5350,
            Self::Pink => 0xec407a,
            Self::Purple => 0xab47bc,
            Self::DeepPurple => 0x7e57c2,
            Self::Indigo => 0x5c6bc0,
            Self::Blue => 0x42a5f5,
            Self::LightBlue => 0x29b6f6,
            Self::Cyan => 0x26c6da,
            Self::Teal => 0x26a69a,
            Self::Green => 0x66bb6a,
            Self::LightGreen => 0x9ccc65,
            Self::Lime => 0xd4e157,
            Self::Yellow => 0xffee58,
            Self::Amber => 0xffca28,
            Self::Orange => 0xffa726,
            Self::DeepOrange => 0xff7043,
            Self::Brown => 0x8d6e63,
            Self::Grey => 0xbdbdbd,
            Self::BlueGrey => 0x78909c,
        }
    }

    pub const fn color(self) -> ecolor::Color32 {
        let hex = self.rgb();
        ecolor::Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorTheme {
    #[default]
    Dark,
    Light,
    Silver,
    Midnight,
    Graphite,
}

impl ColorTheme {
    pub const ALL: [Self; 5] = [
        Self::Dark,
        Self::Light,
        Self::Silver,
        Self::Midnight,
        Self::Graphite,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::Silver => palette::SILVER_THEME_NAME,
            Self::Midnight => "Midnight",
            Self::Graphite => "Graphite",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Dark => 0,
            Self::Light => 1,
            Self::Silver => 2,
            Self::Midnight => 3,
            Self::Graphite => 4,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Silver => "silver",
            Self::Midnight => "midnight",
            Self::Graphite => "graphite",
        }
    }

    pub const fn parent(self) -> Self {
        match self {
            Self::Silver => Self::Light,
            Self::Midnight | Self::Graphite => Self::Dark,
            _ => self,
        }
    }
}

const MAX_ENTRIES: usize = 512;
pub const MAX_BYTES: usize = 32 * 1024;
pub const LEGACY_MIDNIGHT_ID: &str = "user.midnight";

pub fn deserialize_custom_id<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value
        .as_str()
        .filter(|id| document::valid_custom_id(id))
        .map(str::to_owned))
}

fn template(theme: ColorTheme) -> &'static str {
    match theme {
        ColorTheme::Dark => include_str!("../assets/dark.json"),
        ColorTheme::Light => include_str!("../assets/light.json"),
        ColorTheme::Silver => include_str!("../assets/silver.json"),
        ColorTheme::Midnight => include_str!("../assets/midnight.json"),
        ColorTheme::Graphite => include_str!("../assets/graphite.json"),
    }
}

fn silver_from_light(light: Palette) -> Palette {
    Palette {
        missing: palette::SILVER.missing,
        warning: palette::SILVER.warning,
        error: palette::SILVER.error,
        meter: palette::SILVER.meter,
        ..light
    }
}

struct Stock {
    colors: [Palette; ColorTheme::ALL.len()],
    silver: Option<Document>,
    issues: Vec<String>,
}

impl Stock {
    fn get() -> &'static Self {
        static STOCK: OnceLock<Stock> = OnceLock::new();
        STOCK.get_or_init(|| {
            let mut issues = Vec::new();
            let mut colors = ColorTheme::ALL.map(|base| match base {
                ColorTheme::Dark | ColorTheme::Midnight | ColorTheme::Graphite => palette::DARK,
                ColorTheme::Light => palette::LIGHT,
                ColorTheme::Silver => palette::SILVER,
            });
            let mut silver = None;
            for base in ColorTheme::ALL {
                let index = base.index();
                let input = match base {
                    ColorTheme::Silver => silver_from_light(colors[ColorTheme::Light.index()]),
                    _ => colors[index],
                };
                let result = Document::parse(template(base).as_bytes()).and_then(|document| {
                    if document.id != base.id() {
                        return Err(format!("Expected theme ID {}", base.id()));
                    }
                    validate_contrast(document.overlay(input)).map(|colors| (document, colors))
                });
                match result {
                    Ok((document, resolved)) => {
                        colors[index] = resolved;
                        if base == ColorTheme::Silver {
                            silver = Some(document);
                        }
                    }
                    Err(error) => {
                        issues.push(format!("Embedded {}: {error}", base.name()));
                    }
                }
            }
            Self {
                colors,
                silver,
                issues,
            }
        })
    }
}

pub fn stock_palette(base: ColorTheme) -> Palette {
    Stock::get().colors[base.index()]
}

pub struct Entry {
    pub id: String,
    pub name: String,
    pub base: ColorTheme,
    pub colors: Palette,
    pub path: Option<PathBuf>,
}

type UserThemes = BTreeMap<String, Vec<(PathBuf, Document)>>;

pub struct Catalog {
    pub entries: Vec<Entry>,
    pub issues: Vec<String>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self::resolve(UserThemes::new(), Vec::new())
    }
}

impl Catalog {
    fn resolve(mut user: UserThemes, mut issues: Vec<String>) -> Self {
        let stock = Stock::get();
        issues.extend(stock.issues.iter().cloned());
        let mut entries: Vec<Entry> = Vec::new();
        for base in ColorTheme::ALL {
            let fallback = stock.colors[base.index()];
            // Silver overrides the effective Light palette. Its inherited roles
            // follow Light edits, including when a user also has a Silver file.
            let inherited = match (base, &stock.silver) {
                (ColorTheme::Silver, Some(silver)) => {
                    silver.overlay(silver_from_light(entries[ColorTheme::Light.index()].colors))
                }
                _ => fallback,
            };
            let resolved = user
                .remove(base.id())
                .and_then(|files| resolve_files(files, |_| inherited, &mut issues));
            let (path, colors) = if let Some((path, _, colors)) = resolved {
                (Some(path), colors)
            } else {
                (
                    None,
                    validate_contrast(inherited).unwrap_or_else(|error| {
                        issues.push(format!(
                            "Silver cannot inherit Light: {error} Using stock Silver."
                        ));
                        fallback
                    }),
                )
            };
            entries.push(Entry {
                id: base.id().into(),
                name: base.name().into(),
                base,
                colors,
                path,
            });
        }
        let mut custom = user
            .into_values()
            .filter_map(|files| {
                let (path, document, colors) =
                    resolve_files(files, |base| stock.colors[base.index()], &mut issues)?;
                Some(Entry {
                    id: document.id,
                    name: document.name,
                    base: document.base,
                    colors,
                    path: Some(path),
                })
            })
            .collect::<Vec<_>>();
        custom.sort_by_cached_key(|entry| (entry.name.to_lowercase(), entry.id.clone()));
        entries.extend(custom);
        issues.sort();
        Self { entries, issues }
    }

    pub fn scan(path: &Path) -> Result<Self, String> {
        Self::scan_with_import(path, None)
    }

    fn scan_with_import(path: &Path, import: Option<(PathBuf, Document)>) -> Result<Self, String> {
        let mut themes = UserThemes::new();
        let mut issues = Vec::new();
        let directory = match fs::read_dir(path) {
            Ok(directory) => directory,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::resolve(themes, issues));
            }
            Err(error) => return Err(path_error(path, error)),
        };
        for (index, entry) in directory.enumerate() {
            if index + usize::from(import.is_some()) == MAX_ENTRIES {
                return Err(path_error(
                    path,
                    format!("Use at most {MAX_ENTRIES} folder entries"),
                ));
            }
            let entry = entry.map_err(|error| path_error(path, error))?;
            let file = entry.path();
            if !file
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            {
                continue;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_file() => {}
                Ok(_) => continue,
                Err(error) => {
                    issues.push(path_error(&file, error));
                    continue;
                }
            }
            match read_theme(&file) {
                Ok(document) => themes
                    .entry(document.id.clone())
                    .or_default()
                    .push((file, document)),
                Err(error) => issues.push(path_error(&file, error)),
            }
        }
        if let Some((file, document)) = import {
            if themes.contains_key(&document.id) {
                return Err(format!(
                    "Theme ID {} is already in the Themes folder",
                    document.id
                ));
            }
            themes.insert(document.id.clone(), vec![(file, document)]);
        }
        Ok(Self::resolve(themes, issues))
    }

    /// Check the shared format and resolved palette before installing a copy.
    pub fn import(path: &Path, source: &Path) -> Result<(Self, String), String> {
        if !source
            .metadata()
            .map_err(|error| path_error(source, error))?
            .is_file()
        {
            return Err(path_error(source, "Choose a regular JSON theme file"));
        }
        let bytes = read_bytes(source).map_err(|error| path_error(source, error))?;
        Self::install(path, &bytes)
    }

    /// Open an existing theme or create the stock override from its template.
    pub fn edit_file(path: &Path, id: &str) -> Result<(Self, PathBuf), String> {
        let catalog = Self::scan(path)?;
        let entry = catalog
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .ok_or("The theme is unavailable. Refresh the catalog and try again.")?;
        if let Some(file) = entry.path.clone() {
            return Ok((catalog, file));
        }
        let file = path.join(format!("{id}.json"));
        let (catalog, _) = Self::install(path, template(entry.base).as_bytes())?;
        Ok((catalog, file))
    }

    fn install(path: &Path, bytes: &[u8]) -> Result<(Self, String), String> {
        use std::io::Write;

        let document = Document::parse(bytes)?;
        let id = document.id.clone();
        let file = path.join(format!("{id}.json"));
        fs::create_dir_all(path).map_err(|error| path_error(path, error))?;
        let catalog = Self::scan_with_import(path, Some((file.clone(), document)))?;
        if !catalog
            .entries
            .iter()
            .any(|entry| entry.path.as_ref() == Some(&file))
        {
            let prefix = format!("{}: ", file.display());
            let error = catalog
                .issues
                .iter()
                .find(|issue| issue.starts_with(&prefix))
                .map_or("The theme is invalid.", String::as_str);
            return Err(error.into());
        }
        let mut temp = tempfile::Builder::new()
            .prefix(".theme-")
            .tempfile_in(path)
            .map_err(|error| path_error(path, error))?;
        temp.write_all(bytes)
            .and_then(|()| temp.as_file().sync_all())
            .map_err(|error| path_error(&file, error))?;
        temp.persist_noclobber(&file)
            .map_err(|error| path_error(&file, error.error))?;
        Ok((catalog, id))
    }
}

fn resolve_files(
    mut files: Vec<(PathBuf, Document)>,
    base_palette: impl Fn(ColorTheme) -> Palette,
    issues: &mut Vec<String>,
) -> Option<(PathBuf, Document, Palette)> {
    files.sort_by(|(left, _), (right, _)| left.cmp(right));
    let mut valid = Vec::new();
    for (path, document) in files {
        let colors = document.overlay(base_palette(document.base));
        match validate_contrast(colors) {
            Ok(colors) => valid.push((path, document, colors)),
            Err(error) => issues.push(path_error(&path, error)),
        }
    }
    if valid.len() > 1 {
        let paths = valid
            .iter()
            .map(|(path, _, _)| path.display().to_string())
            .collect::<Vec<_>>();
        issues.push(format!(
            "Duplicate theme ID {}: {}",
            valid[0].1.id,
            paths.join(", ")
        ));
        return None;
    }
    valid.pop()
}

fn path_error(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}

fn read_theme(path: &Path) -> Result<Document, String> {
    Document::parse(&read_bytes(path)?)
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("Theme exceeds {MAX_BYTES} bytes"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecolor::Color32;

    #[test]
    fn import_and_edit_preserve_the_shared_catalog_and_reject_overwrites() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("themes");
        let source = temp.path().join("external-theme.json");
        let valid = r##"{"version":1,"id":"user.studio","name":"Studio","base":"dark","colors":{"panel":"#101112"}}"##;
        fs::write(&source, valid).unwrap();
        let (catalog, id) = Catalog::import(&folder, &source).unwrap();
        assert_eq!(id, "user.studio");
        let entry = catalog.entries.last().unwrap();
        let file = folder.join("user.studio.json");
        assert_eq!(entry.path.as_ref(), Some(&file));
        assert_eq!(entry.colors.panel, Color32::from_rgb(16, 17, 18));
        assert!(Catalog::import(&folder, &source).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), valid);
        assert_eq!(Catalog::edit_file(&folder, &id).unwrap().1, file);

        let (_, stock_file) = Catalog::edit_file(&folder, "silver").unwrap();
        let edited = template(ColorTheme::Silver).replace("#ECECEC", "#EAEAEA");
        fs::write(&stock_file, &edited).unwrap();
        let (catalog, _) = Catalog::edit_file(&folder, "silver").unwrap();
        assert_eq!(
            catalog.entries[ColorTheme::Silver.index()].colors.panel,
            Color32::from_gray(234)
        );
        assert_eq!(fs::read_to_string(&stock_file).unwrap(), edited);

        let invalid = r##"{"version":1,"id":"user.bad","name":"Bad","base":"light","colors":{"text":"#FFFFFF"}}"##;
        fs::write(&source, invalid).unwrap();
        assert!(
            Catalog::import(&folder, &source)
                .err()
                .unwrap()
                .contains("contrast")
        );
        assert!(!folder.join("user.bad.json").exists());
    }
}
