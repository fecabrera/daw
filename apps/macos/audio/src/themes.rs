use daw_theme::{Catalog, Entry};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    path::Path,
    ptr,
};

fn entry(entry: &Entry) -> Value {
    let colors = entry.colors;
    let rgb = |[r, g, b, _]: [u8; 4]| u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
    let mut roles = json!({
        "background": rgb(colors.background.to_array()),
        "panel": rgb(colors.panel.to_array()),
        "input": rgb(colors.input.to_array()),
        "border": rgb(colors.border.to_array()),
        "divider": rgb(colors.divider.to_array()),
        "text": rgb(colors.text.to_array()),
        "secondary": rgb(colors.secondary.to_array()),
        "time_unit": rgb(colors.time_unit.to_array()),
        "grid": rgb(colors.grid.to_array()),
        "grid_subdivision": rgb(colors.grid_subdivision.to_array()),
        "button_background": rgb(colors.button_background.to_array()),
        "piano_white_key": rgb(colors.piano_white_key.to_array()),
        "piano_white_key_pressed": rgb(colors.piano_white_key_pressed.to_array()),
        "piano_black_key": rgb(colors.piano_black_key.to_array()),
        "piano_black_key_pressed": rgb(colors.piano_black_key_pressed.to_array()),
        "piano_key_label": rgb(colors.piano_key_label.to_array()),
    });
    if let Some(hover) = colors.hover_text {
        roles["hover_text"] = json!(rgb(hover.to_array()));
    }
    json!({ "id": entry.id, "name": entry.name, "base": entry.base, "colors": roles })
}

#[derive(serde::Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
enum Request {
    Scan,
    Import { source: String },
    Edit { id: String },
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_themes(
    directory: *const c_char,
    request: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value, String> {
        let directory = unsafe { CStr::from_ptr(directory) }
            .to_str()
            .map_err(|e| e.to_string())?;
        let directory = Path::new(directory);
        if !directory.is_absolute() {
            return Err("The Themes folder must be an absolute path.".into());
        }
        let request = serde_json::from_slice(unsafe { CStr::from_ptr(request) }.to_bytes())
            .map_err(|e| e.to_string())?;
        let (catalog, imported, file) = match request {
            Request::Scan => (Catalog::scan(directory)?, None, None),
            Request::Import { source } => {
                let (catalog, id) = Catalog::import(directory, Path::new(&source))?;
                (catalog, Some(id), None)
            }
            Request::Edit { id } => {
                let (catalog, path) = Catalog::edit_file(directory, &id)?;
                (catalog, None, Some(path))
            }
        };
        Ok(json!({
            "entries": catalog.entries.iter().map(entry).collect::<Vec<_>>(),
            "issues": catalog.issues,
            "imported": imported,
            "file": file,
        }))
    })();
    let response = result.unwrap_or_else(|error| json!({ "error": error }));
    super::midi::encode(&response).map_or(ptr::null_mut(), CString::into_raw)
}
