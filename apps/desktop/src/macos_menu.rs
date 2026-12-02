use daw_ui::{
    ClipMenuAction, ClipboardAction, DawUi, FileAction, HistoryAction, TrackAction,
    TransportAction, ViewMode, ViewPanel, take_select_all_shortcut,
};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::AnyObject, sel,
};
use objc2_app_kit::{
    NSAboutPanelOptionApplicationIcon, NSAboutPanelOptionApplicationName,
    NSAboutPanelOptionApplicationVersion, NSAboutPanelOptionCredits, NSApplication,
    NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSEventType, NSImage,
    NSMenu, NSMenuItem,
};
use objc2_foundation::{
    MainThreadMarker, NSAttributedString, NSData, NSDictionary, NSObject, NSObjectProtocol,
    NSString, ns_string,
};
use std::sync::mpsc;

struct MenuTargetIvars {
    sender: mpsc::Sender<MenuAction>,
    context: egui::Context,
}

#[derive(Clone, Copy)]
enum MenuAction {
    About,
    Settings,
    Quit,
    Transport(TransportAction, bool),
    ProjectSettings,
    File(FileAction),
    Clipboard(ClipboardAction),
    SelectAll,
    ClipMenu(ClipMenuAction),
    History(HistoryAction),
    Track(TrackAction),
    View(ViewMode),
    Panel(ViewPanel),
}

fn about_options() -> Retained<NSDictionary<NSString, AnyObject>> {
    let copyright = include_str!("../../../NOTICE")
        .lines()
        .find(|line| line.starts_with("Copyright "))
        .expect("the project notice includes a copyright line");
    let credits = NSString::from_str(&format!(
        "{copyright}\n\nSoundDesk’s application code is licensed under the GNU General Public License, version 3 or later ({}).\n\nSee the bundled license and third-party notices for details.",
        env!("CARGO_PKG_LICENSE")
    ));
    let credits = NSAttributedString::initWithString(NSAttributedString::alloc(), &credits);
    let name = NSString::from_str(daw_ui::APP_NAME);
    let version = NSString::from_str(env!("CARGO_PKG_VERSION"));
    let icon = NSImage::initWithData(
        NSImage::alloc(),
        &NSData::with_bytes(crate::app_icon::MACOS_PNG),
    )
    .expect("valid embedded application icon");
    // SAFETY: AppKit declares these keys for NSString, NSImage and
    // NSAttributedString values respectively.
    unsafe {
        NSDictionary::from_slices(
            &[
                NSAboutPanelOptionApplicationName,
                NSAboutPanelOptionApplicationVersion,
                NSAboutPanelOptionApplicationIcon,
                NSAboutPanelOptionCredits,
            ],
            &[&name, &version, &icon, &credits],
        )
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements. This target stays on the
    // AppKit main thread and does not implement Drop.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = MenuTargetIvars]
    struct DawMenuTarget;

    // SAFETY: NSObjectProtocol has no additional requirements.
    unsafe impl NSObjectProtocol for DawMenuTarget {}

    impl DawMenuTarget {
        // SAFETY: AppKit passes the native About menu item to this selector.
        #[unsafe(method(performAboutAction:))]
        fn perform_about_action(&self, _item: &NSMenuItem) {
            let _ = self.ivars().sender.send(MenuAction::About);
            self.ivars().context.request_repaint();
        }

        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performTransportAction:))]
        fn perform_transport_action(&self, item: &NSMenuItem) {
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(action) = TransportAction::ALL.get(index) {
                let mtm = MainThreadMarker::from(self);
                let key_event = NSApplication::sharedApplication(mtm).currentEvent()
                    .filter(|event| action.shortcut().is_some() && event.r#type() == NSEventType::KeyDown);
                if key_event.as_ref().is_some_and(|event| event.isARepeat()) {
                    return;
                }
                let _ = self.ivars().sender.send(MenuAction::Transport(*action, key_event.is_some()));
                self.ivars().context.request_repaint();
            }
        }
        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performViewAction:))]
        fn perform_view_action(&self, item: &NSMenuItem) {
            let mtm = MainThreadMarker::from(self);
            if NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|event| {
                event.r#type() == NSEventType::KeyDown
                    && (event.isARepeat() || self.ivars().context.input(|input| !input.focused || input.pointer.any_down()))
            }) {
                return;
            }
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(mode) = ViewMode::ALL.get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::View(*mode));
                self.ivars().context.request_repaint();
            }
        }
        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performPanelAction:))]
        fn perform_panel_action(&self, item: &NSMenuItem) {
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(panel) = ViewPanel::ALL.get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::Panel(*panel));
                self.ivars().context.request_repaint();
            }
        }
        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performSettingsAction:))]
        fn perform_settings_action(&self, _item: &NSMenuItem) {
            let _ = self.ivars().sender.send(MenuAction::Settings);
            self.ivars().context.request_repaint();
        }
        // SAFETY: AppKit passes the native Quit menu item to this selector.
        #[unsafe(method(performQuitAction:))]
        fn perform_quit_action(&self, _item: &NSMenuItem) {
            let _ = self.ivars().sender.send(MenuAction::Quit);
            self.ivars().context.request_repaint_of(egui::ViewportId::ROOT);
        }
        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performProjectSettingsAction:))]
        fn perform_project_settings_action(&self, _item: &NSMenuItem) {
            let _ = self.ivars().sender.send(MenuAction::ProjectSettings);
            self.ivars().context.request_repaint();
        }
        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performFileAction:))]
        fn perform_file_action(&self, item: &NSMenuItem) {
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(action) = FileAction::ALL.get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::File(*action));
                self.ivars().context.request_repaint();
            }
        }

        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performClipboardAction:))]
        fn perform_clipboard_action(&self, item: &NSMenuItem) {
            let mtm = self.mtm();
            if NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|event| {
                event.r#type() == NSEventType::KeyDown && event.isARepeat()
            }) {
                return;
            }
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(action) = ClipboardAction::ALL.get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::Clipboard(*action));
                self.ivars().context.request_repaint();
            }
        }

        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performSelectAll:))]
        fn perform_select_all(&self, _item: &NSMenuItem) {
            if NSApplication::sharedApplication(self.mtm()).currentEvent().is_some_and(|event| {
                event.r#type() == NSEventType::KeyDown && event.isARepeat()
            }) {
                return;
            }
            let _ = self.ivars().sender.send(MenuAction::SelectAll);
            self.ivars().context.request_repaint();
        }

        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performClipMenuAction:))]
        fn perform_clip_menu_action(&self, item: &NSMenuItem) {
            let mtm = MainThreadMarker::from(self);
            if NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|event| {
                event.r#type() == NSEventType::KeyDown
                    && (event.isARepeat() || self.ivars().context.input(|input| !input.focused || input.pointer.any_down()))
            }) {
                return;
            }
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(action) = ClipMenuAction::ALL.get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::ClipMenu(*action));
                self.ivars().context.request_repaint();
            }
        }

        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performHistoryAction:))]
        fn perform_history_action(&self, item: &NSMenuItem) {
            let mtm = MainThreadMarker::from(self);
            if NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|event| {
                event.r#type() == NSEventType::KeyDown
                    && (event.isARepeat() || self.ivars().context.input(|input| !input.focused || input.pointer.any_down()))
            }) {
                return;
            }
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(action) = HistoryAction::ALL.get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::History(*action));
                self.ivars().context.request_repaint();
            }
        }

        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performTrackAction:))]
        fn perform_track_action(&self, item: &NSMenuItem) {
            let mtm = MainThreadMarker::from(self);
            if NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|event| {
                event.r#type() == NSEventType::KeyDown && event.isARepeat()
            }) {
                return;
            }
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(action) = TrackAction::ALL.get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::Track(*action));
                self.ivars().context.request_repaint();
            }
        }
    }
);

pub struct NativeMenu {
    // NSMenuItem does not retain its target. Keep it alive until targets are detached.
    _target: Retained<DawMenuTarget>,
    items: Vec<(MenuAction, Retained<NSMenuItem>)>,
    receiver: mpsc::Receiver<MenuAction>,
}

impl NativeMenu {
    pub fn new(context: egui::Context) -> Self {
        let mtm = MainThreadMarker::new().expect("AppKit menus require the main thread");
        let (sender, receiver) = mpsc::channel();
        let allocated = DawMenuTarget::alloc(mtm).set_ivars(MenuTargetIvars { sender, context });
        // SAFETY: NSObject's init has this signature and initializes the allocated target.
        let target: Retained<DawMenuTarget> = unsafe { msg_send![super(allocated), init] };

        let app = NSApplication::sharedApplication(mtm);
        // Preserve winit's application menu, including Services and Hide commands.
        let menubar = app
            .mainMenu()
            .expect("winit must initialize the application menu");
        let file_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("File"));
        file_menu.setAutoenablesItems(false);
        let mut items = Vec::new();
        // Retain the existing About/Services/Hide/Quit application menu items.
        if let Some(app_menu) = menubar.itemAtIndex(0).and_then(|item| item.submenu()) {
            // SAFETY: The selector is defined above with an NSMenuItem argument.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    ns_string!("Settings…"),
                    Some(sel!(performSettingsAction:)),
                    ns_string!(","),
                )
            };
            item.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
            // SAFETY: NativeMenu retains the target and detaches it before dropping.
            unsafe { item.setTarget(Some(&target)) };
            app_menu.insertItem_atIndex(&item, 2);
            app_menu.insertItem_atIndex(&NSMenuItem::separatorItem(mtm), 3);
            for item in app_menu.itemArray().iter() {
                let (action, selector) = match item.action() {
                    Some(selector) if selector == sel!(orderFrontStandardAboutPanel:) => {
                        (MenuAction::About, sel!(performAboutAction:))
                    }
                    Some(selector) if selector == sel!(terminate:) => {
                        (MenuAction::Quit, sel!(performQuitAction:))
                    }
                    _ => continue,
                };
                // SAFETY: The retained target defines both actions with the native sender ABI.
                unsafe {
                    item.setAction(Some(selector));
                    item.setTarget(Some(&target));
                }
                items.push((action, item));
            }
            items.push((MenuAction::Settings, item));
        }
        for (index, action) in FileAction::ALL
            .into_iter()
            .enumerate()
            .filter(|(_, action)| *action != FileAction::Import)
        {
            if action == FileAction::CollectSources {
                file_menu.addItem(&NSMenuItem::separatorItem(mtm));
                // SAFETY: The selector is defined above, with an NSMenuItem argument.
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        ns_string!("Project Settings…"),
                        Some(sel!(performProjectSettingsAction:)),
                        ns_string!(""),
                    )
                };
                // SAFETY: NativeMenu retains the target and detaches it before dropping.
                unsafe { item.setTarget(Some(&target)) };
                file_menu.addItem(&item);
                items.push((MenuAction::ProjectSettings, item));
            }
            if matches!(
                action,
                FileAction::Save | FileAction::Export | FileAction::CloseProject
            ) {
                file_menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            let shortcut = action.shortcut();
            let key = shortcut
                .map(|s| s.logical_key.name().to_lowercase())
                .unwrap_or_default();
            // SAFETY: The selector is defined above, with an NSMenuItem argument.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(action.label()),
                    Some(sel!(performFileAction:)),
                    &NSString::from_str(&key),
                )
            };
            let mut modifiers = NSEventModifierFlags::Command;
            if shortcut.is_some_and(|s| s.modifiers.shift) {
                modifiers |= NSEventModifierFlags::Shift;
            }
            item.setKeyEquivalentModifierMask(modifiers);
            item.setTag(index as isize);
            // SAFETY: NativeMenu retains the target, and detaches it before dropping.
            unsafe { item.setTarget(Some(&target)) };
            file_menu.addItem(&item);
            items.push((MenuAction::File(action), item));
        }
        let file_item = NSMenuItem::new(mtm);
        file_item.setTitle(ns_string!("File"));
        file_item.setSubmenu(Some(&file_menu));
        menubar.addItem(&file_item);
        let edit_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Edit"));
        edit_menu.setAutoenablesItems(false);
        for (index, action) in HistoryAction::ALL.into_iter().enumerate() {
            // SAFETY: The selector is defined above with an NSMenuItem argument.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(action.label()),
                    Some(sel!(performHistoryAction:)),
                    ns_string!("z"),
                )
            };
            let mut modifiers = NSEventModifierFlags::Command;
            if action.shortcut().modifiers.shift {
                modifiers |= NSEventModifierFlags::Shift;
            }
            item.setKeyEquivalentModifierMask(modifiers);
            item.setTag(index as isize);
            // SAFETY: NativeMenu retains the target and detaches it before dropping.
            unsafe { item.setTarget(Some(&target)) };
            edit_menu.addItem(&item);
            items.push((MenuAction::History(action), item));
        }
        edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
        for (index, action) in ClipboardAction::ALL.into_iter().enumerate() {
            let key = action.shortcut().logical_key.name().to_lowercase();
            // SAFETY: The selector is defined above, with an NSMenuItem argument.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(action.label()),
                    Some(sel!(performClipboardAction:)),
                    &NSString::from_str(&key),
                )
            };
            let mut modifiers = NSEventModifierFlags::Command;
            if action.shortcut().modifiers.shift {
                modifiers |= NSEventModifierFlags::Shift;
            }
            item.setKeyEquivalentModifierMask(modifiers);
            item.setTag(index as isize);
            // SAFETY: NativeMenu retains the target, and detaches it before dropping.
            unsafe { item.setTarget(Some(&target)) };
            edit_menu.addItem(&item);
            items.push((MenuAction::Clipboard(action), item));
        }
        edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
        // SAFETY: The selector above accepts an NSMenuItem sender.
        let select_all = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                ns_string!("Select All"),
                Some(sel!(performSelectAll:)),
                ns_string!("a"),
            )
        };
        select_all.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
        // SAFETY: NativeMenu retains the target and detaches it before dropping.
        unsafe { select_all.setTarget(Some(&target)) };
        edit_menu.addItem(&select_all);
        items.push((MenuAction::SelectAll, select_all));
        let edit_item = NSMenuItem::new(mtm);
        edit_item.setTitle(ns_string!("Edit"));
        edit_item.setSubmenu(Some(&edit_menu));
        menubar.addItem(&edit_item);
        let clip_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Clip"));
        clip_menu.setAutoenablesItems(false);
        for (group_index, group) in ClipMenuAction::GROUPS.iter().enumerate() {
            if group_index > 0 {
                clip_menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            for &action in *group {
                let index = ClipMenuAction::ALL
                    .iter()
                    .position(|candidate| *candidate == action)
                    .expect("registered clip action");
                let shortcut = action.shortcut();
                let key = shortcut
                    .map(|s| s.logical_key.name().to_lowercase())
                    .unwrap_or_default();
                // SAFETY: The selector is defined above with an NSMenuItem argument.
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &NSString::from_str(action.label()),
                        Some(sel!(performClipMenuAction:)),
                        &NSString::from_str(&key),
                    )
                };
                let mut mask = NSEventModifierFlags::empty();
                if let Some(shortcut) = shortcut {
                    mask |= NSEventModifierFlags::Command;
                    if shortcut.modifiers.shift {
                        mask |= NSEventModifierFlags::Shift;
                    }
                }
                item.setKeyEquivalentModifierMask(mask);
                item.setTag(index as isize);
                // SAFETY: NativeMenu retains the target and detaches it before dropping.
                unsafe { item.setTarget(Some(&target)) };
                clip_menu.addItem(&item);
                items.push((MenuAction::ClipMenu(action), item));
            }
        }
        let clip_item = NSMenuItem::new(mtm);
        clip_item.setTitle(ns_string!("Clip"));
        clip_item.setSubmenu(Some(&clip_menu));
        menubar.addItem(&clip_item);
        let track_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Track"));
        track_menu.setAutoenablesItems(false);
        for (index, action) in TrackAction::ALL.into_iter().enumerate() {
            if action.starts_menu_group() {
                track_menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            let key = action
                .shortcut()
                .map(|shortcut| match shortcut.logical_key {
                    // AppKit uses NSBackspaceCharacter for the Mac key labeled Delete.
                    egui::Key::Delete => "\u{8}".to_owned(),
                    key => key.name().to_lowercase(),
                })
                .unwrap_or_default();
            // SAFETY: The selector is defined above with an NSMenuItem argument.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(action.label()),
                    Some(sel!(performTrackAction:)),
                    &NSString::from_str(&key),
                )
            };
            let modifiers = action.shortcut().map(|s| s.modifiers).unwrap_or_default();
            let mut mask = NSEventModifierFlags::empty();
            if modifiers.command {
                mask |= NSEventModifierFlags::Command;
            }
            if modifiers.shift {
                mask |= NSEventModifierFlags::Shift;
            }
            item.setKeyEquivalentModifierMask(mask);
            item.setTag(index as isize);
            // SAFETY: NativeMenu retains the target and detaches it before dropping.
            unsafe { item.setTarget(Some(&target)) };
            track_menu.addItem(&item);
            items.push((MenuAction::Track(action), item));
        }
        let track_item = NSMenuItem::new(mtm);
        track_item.setTitle(ns_string!("Track"));
        track_item.setSubmenu(Some(&track_menu));
        menubar.addItem(&track_item);
        let transport_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Transport"));
        transport_menu.setAutoenablesItems(false);
        for (index, action) in TransportAction::ALL.into_iter().enumerate() {
            if action.starts_section() {
                transport_menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            let key = action
                .shortcut()
                .map(|shortcut| shortcut.logical_key.name().to_lowercase())
                .unwrap_or_default();
            // SAFETY: The selector is defined above with an NSMenuItem argument.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(action.label()),
                    Some(sel!(performTransportAction:)),
                    &NSString::from_str(&key),
                )
            };
            if action.shortcut().is_some() {
                item.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
            }
            item.setTag(index as isize);
            // SAFETY: NativeMenu retains the target and detaches it before dropping.
            unsafe { item.setTarget(Some(&target)) };
            transport_menu.addItem(&item);
            items.push((MenuAction::Transport(action, false), item));
        }
        let transport_item = NSMenuItem::new(mtm);
        transport_item.setTitle(ns_string!("Transport"));
        transport_item.setSubmenu(Some(&transport_menu));
        menubar.addItem(&transport_item);
        let view_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("View"));
        view_menu.setAutoenablesItems(false);
        for (index, mode) in ViewMode::ALL.into_iter().enumerate() {
            let key = mode.shortcut().logical_key.name().to_lowercase();
            // SAFETY: The selector is defined above with an NSMenuItem argument.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(mode.label()),
                    Some(sel!(performViewAction:)),
                    &NSString::from_str(&key),
                )
            };
            item.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
            item.setTag(index as isize);
            item.setState(if mode == ViewMode::default() {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            // SAFETY: NativeMenu retains the target and detaches it before dropping.
            unsafe { item.setTarget(Some(&target)) };
            view_menu.addItem(&item);
            items.push((MenuAction::View(mode), item));
        }
        view_menu.addItem(&NSMenuItem::separatorItem(mtm));
        for (index, panel) in ViewPanel::ALL.into_iter().enumerate() {
            // SAFETY: The selector is defined above with an NSMenuItem argument.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(panel.label()),
                    Some(sel!(performPanelAction:)),
                    ns_string!(""),
                )
            };
            item.setTag(index as isize);
            // SAFETY: NativeMenu retains the target until items are detached.
            unsafe { item.setTarget(Some(&target)) };
            view_menu.addItem(&item);
            items.push((MenuAction::Panel(panel), item));
        }
        // AppKit appends its full-screen command after this panel section.
        view_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let view_item = NSMenuItem::new(mtm);
        view_item.setTitle(ns_string!("View"));
        view_item.setSubmenu(Some(&view_menu));
        menubar.addItem(&view_item);
        app.setMainMenu(Some(&menubar));

        Self {
            _target: target,
            items,
            receiver,
        }
    }

    pub fn dispatch(&self, ui: &mut DawUi, ctx: &egui::Context) {
        for action in self.receiver.try_iter() {
            match action {
                MenuAction::About => {
                    let mtm = MainThreadMarker::new().expect("About requires the main thread");
                    let app = NSApplication::sharedApplication(mtm);
                    // SAFETY: about_options supplies the types required by the AppKit keys.
                    unsafe { app.orderFrontStandardAboutPanelWithOptions(&about_options()) };
                }
                MenuAction::Settings => ui.open_settings(),
                MenuAction::Quit => ui.request_desktop_close(),
                MenuAction::Transport(action, from_shortcut) => {
                    if from_shortcut {
                        // AppKit owns this press even if winit also forwards it.
                        action.take_shortcut(ctx);
                    }
                    if !from_shortcut || ui.loop_shortcut_available(ctx) {
                        ui.perform_transport_action(action);
                    }
                }
                MenuAction::ProjectSettings => ui.open_project_settings(),
                MenuAction::File(action) => ui.perform_file_action(action),
                MenuAction::Clipboard(action) => {
                    action.take_forwarded_shortcut(ctx);
                    ui.perform_clipboard_action(action, ctx);
                }
                MenuAction::SelectAll => {
                    take_select_all_shortcut(ctx);
                    ui.perform_select_all(ctx);
                }
                MenuAction::ClipMenu(action) => {
                    ui.perform_clip_menu_action(action, ctx);
                    if let Some(shortcut) = action.shortcut() {
                        ctx.input_mut(|input| input.events.retain(|event| {
                            !matches!(event, egui::Event::Key { key, pressed: true, modifiers, .. }
                                if *key == shortcut.logical_key && modifiers.matches_exact(shortcut.modifiers))
                        }));
                    }
                }
                MenuAction::History(action) => {
                    ui.perform_history_action(action, ctx);
                    let shortcut = action.shortcut();
                    // AppKit owns this press; winit can also forward it to egui.
                    ctx.input_mut(|input| input.events.retain(|event| {
                        !matches!(event, egui::Event::Key { key, pressed: true, modifiers, .. }
                            if *key == shortcut.logical_key && modifiers.matches_exact(shortcut.modifiers))
                    }));
                }
                MenuAction::Panel(panel) => ui.toggle_view_panel(panel, ctx),
                MenuAction::View(mode) => {
                    ui.set_view_mode(mode, ctx);
                    let shortcut = mode.shortcut();
                    // The native key equivalent owns a press also forwarded by winit.
                    ctx.input_mut(|input| input.events.retain(|event| {
                        !matches!(event, egui::Event::Key { key, pressed: true, modifiers, .. }
                            if *key == shortcut.logical_key && modifiers.matches_exact(shortcut.modifiers))
                    }));
                }
                MenuAction::Track(action) => {
                    ui.perform_track_action(action, ctx);
                    // The native key equivalent owns this press if winit also forwards it.
                    if action.shortcut().is_some() {
                        ctx.input_mut(|input| {
                            input.events.retain(|event| {
                                !matches!(event,
                                    egui::Event::Key { key, pressed: true, modifiers, .. }
                                    if action.matches_shortcut(*key,*modifiers)
                                )
                            })
                        });
                    }
                }
            }
        }
    }

    pub fn update_enabled(&self, ui: &DawUi, ctx: &egui::Context) {
        for (action, item) in &self.items {
            if let MenuAction::File(action) = action {
                item.setToolTip(Some(&NSString::from_str(
                    &ui.file_action_tooltip(*action, ctx),
                )));
            }
            if let MenuAction::ClipMenu(action) = action {
                item.setTitle(&NSString::from_str(ui.clip_menu_action_label(*action)));
                item.setToolTip(Some(&NSString::from_str(
                    &ui.clip_menu_action_tooltip(*action, ctx),
                )));
            }
            if let MenuAction::Track(action) = action {
                item.setTitle(&NSString::from_str(ui.track_action_label(*action)));
            }
            if let MenuAction::Transport(action, _) = action {
                item.setTitle(&NSString::from_str(ui.transport_action_label(*action)));
                item.setState(if ui.transport_action_selected(*action) {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
            }
            if let MenuAction::View(mode) = action {
                item.setState(if ui.view_mode() == *mode {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
            }
            if let MenuAction::Panel(panel) = action {
                item.setState(if ui.view_panel_selected(*panel) {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
            }
            item.setEnabled(match action {
                MenuAction::Settings => ui.settings_enabled() || ui.native_settings_visible(),
                MenuAction::About | MenuAction::Quit => true,
                MenuAction::Transport(action, _) => ui.transport_action_enabled(*action),
                MenuAction::ProjectSettings => ui.project_settings_enabled(),
                MenuAction::File(action) => ui.file_action_enabled(*action),
                MenuAction::Clipboard(action) => ui.clipboard_action_enabled(*action, ctx),
                MenuAction::SelectAll => ui.select_all_enabled(ctx),
                MenuAction::ClipMenu(action) => ui.clip_menu_action_enabled(*action, ctx),
                MenuAction::History(action) => ui.history_action_enabled(*action, ctx),
                MenuAction::Track(action) => ui.track_action_enabled(*action, ctx),
                MenuAction::View(_) => ui.view_switch_enabled(),
                MenuAction::Panel(panel) => ui.view_panel_enabled(*panel, ctx),
            });
        }
    }
}

impl Drop for NativeMenu {
    fn drop(&mut self) {
        for (_, item) in &self.items {
            // SAFETY: Removing the target prevents callbacks after it is released.
            unsafe { item.setTarget(None) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_options_include_sounddesk_license_version_and_icon() {
        let options = about_options();
        // SAFETY: AppKit exports these fixed keys for the lifetime of the process.
        let (credits, name, version, icon) = unsafe {
            (
                options.objectForKey(NSAboutPanelOptionCredits),
                options.objectForKey(NSAboutPanelOptionApplicationName),
                options.objectForKey(NSAboutPanelOptionApplicationVersion),
                options.objectForKey(NSAboutPanelOptionApplicationIcon),
            )
        };
        let credits = credits.unwrap().downcast::<NSAttributedString>().unwrap();
        let credits = credits.string().to_string();
        assert!(credits.contains("Copyright (c) 2026, Sie"));
        assert!(credits.contains("GNU General Public License, version 3 or later"));
        assert!(credits.contains(env!("CARGO_PKG_LICENSE")));
        assert!(credits.contains("third-party notices"));
        assert_eq!(
            name.unwrap().downcast::<NSString>().unwrap().to_string(),
            "SoundDesk"
        );
        assert_eq!(
            version.unwrap().downcast::<NSString>().unwrap().to_string(),
            env!("CARGO_PKG_VERSION")
        );
        assert!(icon.unwrap().downcast::<NSImage>().unwrap().isValid());
    }
}
