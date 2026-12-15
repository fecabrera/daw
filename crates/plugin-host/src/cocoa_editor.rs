//! AppKit parent shared by the macOS hosts. Detach the editor before dropping it.
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSBackingStoreType, NSWindow, NSWindowStyleMask};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};
pub struct CocoaEditorWindow {
    window: Retained<NSWindow>,
}
impl CocoaEditorWindow {
    pub fn new(title: &str) -> Result<Self, String> {
        let main = MainThreadMarker::new().ok_or("Editor window requires the main thread")?;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(main),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(640.0, 480.0)),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Miniaturizable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            window.setReleasedWhenClosed(false);
        }
        window.setTitle(&NSString::from_str(title));
        window.center();
        Ok(Self { window })
    }
    pub fn parent(&self) -> crate::NativeParent {
        let view = self.window.contentView().expect("window content view");
        crate::NativeParent::Cocoa((&*view as *const objc2_app_kit::NSView).cast_mut().cast())
    }
    pub fn resize(&self, width: u32, height: u32) {
        self.window
            .setContentSize(NSSize::new(f64::from(width), f64::from(height)));
    }
    pub fn resizable(&self, allowed: bool) {
        let mut mask = self.window.styleMask();
        mask.set(NSWindowStyleMask::Resizable, allowed);
        self.window.setStyleMask(mask);
    }
    pub fn size(&self) -> (u32, u32) {
        let size = self
            .window
            .contentView()
            .expect("window content")
            .frame()
            .size;
        (size.width.max(1.0) as u32, size.height.max(1.0) as u32)
    }
    pub fn scale(&self, _fallback: f64) -> f64 {
        self.window.backingScaleFactor()
    }
    pub fn focused(&self) -> bool {
        self.window.isKeyWindow()
    }
    pub fn show(&self) {
        self.window.makeKeyAndOrderFront(None);
    }
    pub fn visible(&mut self) -> bool {
        self.window.isVisible()
    }
}
impl Drop for CocoaEditorWindow {
    fn drop(&mut self) {
        self.window.close();
    }
}
