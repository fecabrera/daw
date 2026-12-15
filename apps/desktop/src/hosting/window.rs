//! Host-owned editor parents. Destroy the plugin editor before its parent.
#[cfg(target_os = "macos")]
mod platform {
    pub use daw_plugin_host::CocoaEditorWindow as Window;
}
#[cfg(target_os = "windows")]
mod platform {
    use windows_sys::Win32::{
        Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
    };
    const CLASS: [u16; 16] = [
        68, 65, 87, 80, 108, 117, 103, 105, 110, 69, 100, 105, 116, 111, 114, 0,
    ];
    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        w: WPARAM,
        l: LPARAM,
    ) -> LRESULT {
        if message == WM_CLOSE {
            unsafe { ShowWindow(window, SW_HIDE) };
            0
        } else {
            unsafe { DefWindowProcW(window, message, w, l) }
        }
    }
    pub struct Window {
        handle: HWND,
    }
    impl Window {
        pub fn new(title: &str) -> Result<Self, String> {
            let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                lpszClassName: CLASS.as_ptr(),
                ..unsafe { std::mem::zeroed() }
            };
            unsafe {
                RegisterClassW(&class);
            }
            let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            let handle = unsafe {
                CreateWindowExW(
                    0,
                    CLASS.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPEDWINDOW & !WS_THICKFRAME & !WS_MAXIMIZEBOX,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    640,
                    480,
                    0,
                    0,
                    instance,
                    std::ptr::null(),
                )
            };
            if handle == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(Self { handle })
        }
        pub fn parent(&self) -> daw_plugin_host::NativeParent {
            daw_plugin_host::NativeParent::Win32(self.handle as *mut std::ffi::c_void)
        }
        pub fn resize(&self, width: u32, height: u32) {
            unsafe {
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: width as i32,
                    bottom: height as i32,
                };
                AdjustWindowRectEx(
                    &mut rect,
                    (GetWindowLongW(self.handle, GWL_STYLE)) as u32,
                    0,
                    0,
                );
                SetWindowPos(
                    self.handle,
                    0,
                    0,
                    0,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        pub fn resizable(&self, allowed: bool) {
            unsafe {
                let style = GetWindowLongW(self.handle, GWL_STYLE) as u32;
                SetWindowLongW(
                    self.handle,
                    GWL_STYLE,
                    if allowed {
                        style | WS_THICKFRAME | WS_MAXIMIZEBOX
                    } else {
                        style & !WS_THICKFRAME & !WS_MAXIMIZEBOX
                    } as i32,
                );
            }
        }
        pub fn size(&self) -> (u32, u32) {
            unsafe {
                let mut rect: RECT = std::mem::zeroed();
                GetClientRect(self.handle, &mut rect);
                (
                    (rect.right - rect.left).max(1) as u32,
                    (rect.bottom - rect.top).max(1) as u32,
                )
            }
        }
        pub fn scale(&self, _fallback: f64) -> f64 {
            f64::from(unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.handle) }) / 96.0
        }
        pub fn focused(&self) -> bool {
            unsafe { GetForegroundWindow() == self.handle }
        }
        pub fn show(&self) {
            unsafe {
                ShowWindow(self.handle, SW_SHOW);
                SetForegroundWindow(self.handle);
            }
        }
        pub fn visible(&mut self) -> bool {
            unsafe { IsWindow(self.handle) != 0 && IsWindowVisible(self.handle) != 0 }
        }
    }
    impl Drop for Window {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.handle);
            }
        }
    }
}
#[cfg(target_os = "linux")]
#[path = "window_x11.rs"]
mod platform;
pub use platform::Window;
