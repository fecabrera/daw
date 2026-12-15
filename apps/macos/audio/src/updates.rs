use daw_desktop_update::{DownloadMode, Edition, Updater};
use std::{
    ffi::{CString, c_char},
    ptr,
};

#[unsafe(no_mangle)]
extern "C" fn timeline_updates_new() -> *mut Updater {
    Box::into_raw(Box::new(Updater::new(
        Edition::Native,
        include_str!("../../../../APP_VERSION").trim(),
    )))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_updates_free(updater: *mut Updater) {
    // SAFETY: Swift owns this handle and releases it once when its owner is dropped.
    if !updater.is_null() {
        drop(unsafe { Box::from_raw(updater) });
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_updates_command(
    updater: *mut Updater,
    command: u32,
    automatic: bool,
) -> *mut c_char {
    // SAFETY: Swift uses the live handle on the main actor for every command.
    let Some(updater) = (unsafe { updater.as_mut() }) else {
        return ptr::null_mut();
    };
    match command {
        0 => updater.poll(automatic),
        1 => updater.check(),
        2 => updater.download(DownloadMode::Only),
        3 => updater.open_package(),
        4 => updater.download(DownloadMode::Install),
        5 => {
            updater.take_restart_request();
        }
        _ => return ptr::null_mut(),
    }
    serde_json::to_vec(updater.status())
        .ok()
        .and_then(|json| CString::new(json).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_updates_install(updater: *mut Updater, restart: bool) -> *mut c_char {
    // SAFETY: Swift uses the live handle on the main actor for every command.
    let Some(updater) = (unsafe { updater.as_mut() }) else {
        return ptr::null_mut();
    };
    updater
        .install_after_exit(restart)
        .err()
        .and_then(|message| CString::new(message).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}
