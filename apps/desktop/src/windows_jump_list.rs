use std::os::windows::ffi::OsStrExt;
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, StructuredStorage::PROPVARIANT,
        },
        UI::Shell::{
            Common::{IObjectArray, IObjectCollection},
            DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW,
            PropertiesSystem::{
                IPropertyStore, PSCoerceToCanonicalValue, PSGetPropertyKeyFromName,
            },
            ShellLink,
        },
    },
    core::{Interface, PCWSTR, w},
};

pub(super) fn install() {
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let path: Vec<u16> = executable.as_os_str().encode_wide().chain([0]).collect();
    let argument: Vec<u16> = crate::ui_startup::OPEN_RECENT_ARGUMENT
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: This runs before the window loop on the app's main thread. All
    // interfaces are released before the matching CoUninitialize.
    let result = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .and_then(|()| {
                let result = publish(PCWSTR(path.as_ptr()), PCWSTR(argument.as_ptr()));
                CoUninitialize();
                result
            })
    };
    if let Err(error) = result {
        tracing::warn!(%error, "Could not publish the Open recent Jump List task");
    }
}

// SAFETY: The calling thread must be initialized for COM, and both strings must
// remain readable and null-terminated for the duration of the call.
unsafe fn publish(executable: PCWSTR, argument: PCWSTR) -> windows::core::Result<()> {
    // SAFETY: These local Shell COM objects are used only on their creating
    // thread. The property and list outputs are valid writable locals.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(executable)?;
        link.SetArguments(argument)?;
        let store: IPropertyStore = link.cast()?;
        let mut title = PROPERTYKEY::default();
        PSGetPropertyKeyFromName(w!("System.Title"), &mut title)?;
        let mut title_value = PROPVARIANT::from(daw_ui::FileAction::OPEN_RECENT_MENU);
        PSCoerceToCanonicalValue(&title, &mut title_value)?;
        store.SetValue(&title, &title_value)?;
        store.Commit()?;

        let tasks: IObjectCollection =
            CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        tasks.AddObject(&link)?;
        let task_list: IObjectArray = tasks.cast()?;
        let list: ICustomDestinationList =
            CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        let mut slots = 0;
        let _removed: IObjectArray = list.BeginList(&mut slots)?;
        let result = list
            .AddUserTasks(&task_list)
            .and_then(|()| list.CommitList());
        if result.is_err() {
            let _ = list.AbortList();
        }
        result
    }
}
