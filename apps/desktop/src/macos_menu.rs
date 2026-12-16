use daw_ui::settings::{RECENT_PROJECT_LIMIT, RecentProject};
use daw_ui::{
    ClipMenuAction, ClipboardAction, DawUi, EffectsMenuAction, EffectsMenuAvailability, FileAction,
    HistoryAction, TrackAction, TransportAction, ViewMode, ViewPanel, take_select_all_shortcut,
};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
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
use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::mpsc;

struct MenuTargetIvars {
    sender: mpsc::Sender<MenuAction>,
    context: egui::Context,
    effects_actions: RefCell<Vec<EffectsMenuAction>>,
    recent_projects: RefCell<Vec<RecentProject>>,
    recent_enabled: Cell<bool>,
}

thread_local! {
    static DOCK_TARGET: RefCell<Option<Retained<DawMenuTarget>>> = const { RefCell::new(None) };
}

enum MenuAction {
    About,
    Settings,
    Quit,
    Transport(TransportAction, bool),
    ProjectSettings,
    File(FileAction),
    OpenRecent(OsString),
    Clipboard(ClipboardAction),
    SelectAll,
    ClipMenu(ClipMenuAction),
    Effects(EffectsMenuAction),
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
        #[unsafe(method(performOpenRecent:))]
        fn perform_open_recent(&self, item: &NSMenuItem) {
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(project) = self.ivars().recent_projects.borrow().get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::OpenRecent(project.folder.clone()));
                self.ivars().context.request_repaint();
            }
        }

        // SAFETY: The selector takes an NSMenuItem sender and returns void.
        #[unsafe(method(performDockOpenRecent:))]
        fn perform_dock_open_recent(&self, item: &NSMenuItem) {
            if let Some(folder) = item.representedObject().and_then(|value| value.downcast::<NSData>().ok()) {
                self.ivars().context.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
                let _ = self.ivars().sender.send(MenuAction::OpenRecent(OsString::from_vec(folder.to_vec())));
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
        #[unsafe(method(performEffectsMenuAction:))]
        fn perform_effects_menu_action(&self, item: &NSMenuItem) {
            if let Ok(index) = usize::try_from(item.tag())
                && let Some(action) = self.ivars().effects_actions.borrow().get(index)
            {
                let _ = self.ivars().sender.send(MenuAction::Effects(action.clone()));
                self.ivars().context.request_repaint();
            }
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

struct NativeEffectsMenu {
    menu: Retained<NSMenu>,
    revision: Cell<Option<u64>>,
    availability: Cell<Option<EffectsMenuAvailability>>,
    items: RefCell<Vec<Retained<NSMenuItem>>>,
}

impl NativeEffectsMenu {
    fn append_command(
        menu: &NSMenu,
        target: &DawMenuTarget,
        label: &str,
        action: EffectsMenuAction,
        actions: &mut Vec<EffectsMenuAction>,
        items: &mut Vec<Retained<NSMenuItem>>,
    ) {
        // SAFETY: DawMenuTarget defines the selector with an NSMenuItem argument.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(target.mtm()),
                &NSString::from_str(label),
                Some(sel!(performEffectsMenuAction:)),
                ns_string!(""),
            )
        };
        item.setTag(actions.len() as isize);
        // SAFETY: NativeMenu retains the target until all items detach.
        unsafe { item.setTarget(Some(target)) };
        menu.addItem(&item);
        actions.push(action);
        items.push(item);
    }

    fn detach_items(&self) {
        for item in self.items.borrow_mut().drain(..) {
            // SAFETY: The menu still retains the item and NativeMenu retains its target.
            unsafe { item.setTarget(None) };
        }
    }

    fn update(&self, target: &DawMenuTarget, ui: &DawUi, ctx: &egui::Context) {
        let availability = ui.effects_menu_availability(ctx);
        let revision = ui.effects_menu_revision();
        if self.revision.get() != Some(revision) {
            self.revision.set(Some(revision));
            self.availability.set(None);
            self.detach_items();
            self.menu.removeAllItems();
            let mtm = target.mtm();
            let mut actions = target.ivars().effects_actions.borrow_mut();
            actions.clear();
            let mut items = self.items.borrow_mut();
            let add = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Add"));
            add.setAutoenablesItems(false);
            let mut external = false;
            for folder in ui.effects_menu_folders() {
                if folder.external && !external {
                    add.addItem(&NSMenuItem::separatorItem(mtm));
                    external = true;
                }
                let name = NSString::from_str(folder.name);
                let submenu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &name);
                submenu.setAutoenablesItems(false);
                let folder_item = NSMenuItem::new(mtm);
                folder_item.setTitle(&name);
                folder_item.setEnabled(!folder.items.is_empty());
                for (label, action) in folder.items {
                    Self::append_command(
                        &submenu,
                        target,
                        &label,
                        action,
                        &mut actions,
                        &mut items,
                    );
                }
                folder_item.setSubmenu(Some(&submenu));
                add.addItem(&folder_item);
            }
            let add_item = NSMenuItem::new(mtm);
            add_item.setTitle(ns_string!("Add"));
            add_item.setSubmenu(Some(&add));
            self.menu.addItem(&add_item);
            self.menu.addItem(&NSMenuItem::separatorItem(mtm));
            for action in EffectsMenuAction::COMMANDS {
                if action == EffectsMenuAction::ToggleLane {
                    self.menu.addItem(&NSMenuItem::separatorItem(mtm));
                }
                Self::append_command(
                    &self.menu,
                    target,
                    action.label(availability.lane_visible),
                    action,
                    &mut actions,
                    &mut items,
                );
            }
        }
        let previous = self.availability.replace(Some(availability));
        if previous == Some(availability) {
            return;
        }
        if let Some(add) = self.menu.itemAtIndex(0) {
            add.setEnabled(availability.add);
        }
        let actions = target.ivars().effects_actions.borrow();
        for (action, item) in actions.iter().zip(self.items.borrow().iter()) {
            item.setEnabled(availability.enables(action));
            if *action == EffectsMenuAction::ToggleLane
                && previous.is_some_and(|state| state.lane_visible != availability.lane_visible)
            {
                item.setTitle(&NSString::from_str(action.label(availability.lane_visible)));
            }
        }
    }
}

pub struct NativeMenu {
    // NSMenuItem does not retain its target. Keep it alive until targets are detached.
    target: Retained<DawMenuTarget>,
    items: Vec<(MenuAction, Retained<NSMenuItem>)>,
    open_recent: Retained<NSMenuItem>,
    recent_items: Vec<Retained<NSMenuItem>>,
    effects: NativeEffectsMenu,
    receiver: mpsc::Receiver<MenuAction>,
}

impl NativeMenu {
    pub fn new(context: egui::Context) -> Self {
        let mtm = MainThreadMarker::new().expect("AppKit menus require the main thread");
        let (sender, receiver) = mpsc::channel();
        let allocated = DawMenuTarget::alloc(mtm).set_ivars(MenuTargetIvars {
            sender,
            context,
            effects_actions: RefCell::default(),
            recent_projects: RefCell::default(),
            recent_enabled: Cell::default(),
        });
        // SAFETY: NSObject's init has this signature and initializes the allocated target.
        let target: Retained<DawMenuTarget> = unsafe { msg_send![super(allocated), init] };

        let app = NSApplication::sharedApplication(mtm);
        install_dock_menu(&app, &target);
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
        let project_title = NSString::from_str(FileAction::PROJECT_MENU);
        let project_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &project_title);
        project_menu.setAutoenablesItems(false);
        let recent_title = NSString::from_str(FileAction::OPEN_RECENT_MENU);
        let recent_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &recent_title);
        recent_menu.setAutoenablesItems(false);
        let open_recent = NSMenuItem::new(mtm);
        open_recent.setTitle(&recent_title);
        open_recent.setSubmenu(Some(&recent_menu));
        open_recent.setEnabled(false);
        let recent_items = (0..RECENT_PROJECT_LIMIT)
            .map(|index| {
                // SAFETY: The selector is defined above, with an NSMenuItem argument.
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        ns_string!(""),
                        Some(sel!(performOpenRecent:)),
                        ns_string!(""),
                    )
                };
                item.setTag(index as isize);
                item.setHidden(true);
                // SAFETY: NativeMenu retains the target until items are detached.
                unsafe { item.setTarget(Some(&target)) };
                recent_menu.addItem(&item);
                item
            })
            .collect();
        for (index, action) in FileAction::ALL
            .into_iter()
            .enumerate()
            .filter(|(_, action)| *action != FileAction::Import)
        {
            if action == FileAction::CollectSources {
                file_menu.addItem(&NSMenuItem::separatorItem(mtm));
                let parent = NSMenuItem::new(mtm);
                parent.setTitle(&project_title);
                parent.setSubmenu(Some(&project_menu));
                parent.setEnabled(true);
                file_menu.addItem(&parent);
                // SAFETY: The selector is defined above, with an NSMenuItem argument.
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &NSString::from_str(FileAction::PROJECT_SETTINGS),
                        Some(sel!(performProjectSettingsAction:)),
                        ns_string!(""),
                    )
                };
                // SAFETY: NativeMenu retains the target and detaches it before dropping.
                unsafe { item.setTarget(Some(&target)) };
                project_menu.addItem(&item);
                project_menu.addItem(&NSMenuItem::separatorItem(mtm));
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
            if FileAction::PROJECT_SOURCE_ACTIONS.contains(&action) {
                project_menu.addItem(&item);
            } else {
                file_menu.addItem(&item);
            }
            items.push((MenuAction::File(action), item));
            if action == FileAction::Open {
                file_menu.addItem(&open_recent);
            }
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
        let effects = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Effects"));
        effects.setAutoenablesItems(false);
        let effects_item = NSMenuItem::new(mtm);
        effects_item.setTitle(ns_string!("Effects"));
        effects_item.setSubmenu(Some(&effects));
        menubar.addItem(&effects_item);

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
            target,
            items,
            open_recent,
            recent_items,
            effects: NativeEffectsMenu {
                menu: effects,
                revision: Cell::default(),
                availability: Cell::default(),
                items: RefCell::default(),
            },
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
                MenuAction::OpenRecent(folder) => ui.open_recent_project(folder),
                MenuAction::Clipboard(action) => {
                    action.take_forwarded_shortcut(ctx);
                    ui.perform_clipboard_action(action, ctx);
                }
                MenuAction::Effects(action) => ui.perform_effects_menu_action(action, ctx),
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
        self.effects.update(&self.target, ui, ctx);
        self.update_open_recent(ui);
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
                MenuAction::OpenRecent(_) => ui.file_action_enabled(FileAction::Open),
                MenuAction::Clipboard(action) => ui.clipboard_action_enabled(*action, ctx),
                MenuAction::SelectAll => ui.select_all_enabled(ctx),
                MenuAction::ClipMenu(action) => ui.clip_menu_action_enabled(*action, ctx),
                MenuAction::Effects(action) => ui.effects_menu_availability(ctx).enables(action),
                MenuAction::History(action) => ui.history_action_enabled(*action, ctx),
                MenuAction::Track(action) => ui.track_action_enabled(*action, ctx),
                MenuAction::View(_) => ui.view_switch_enabled(),
                MenuAction::Panel(panel) => ui.view_panel_enabled(*panel, ctx),
            });
        }
    }

    fn update_open_recent(&self, ui: &DawUi) {
        let projects = ui.recent_projects();
        let enabled = !projects.is_empty() && ui.file_action_enabled(FileAction::Open);
        self.open_recent.setEnabled(enabled);
        self.target.ivars().recent_enabled.set(enabled);
        let mut shown = self.target.ivars().recent_projects.borrow_mut();
        if shown.as_slice() == projects {
            return;
        }
        shown.clear();
        shown.extend_from_slice(projects);
        for (index, item) in self.recent_items.iter().enumerate() {
            let project = shown.get(index);
            if let Some(project) = project {
                item.setTitle(&NSString::from_str(&project.name));
                item.setToolTip(Some(&NSString::from_str(&project.folder.to_string_lossy())));
                item.setEnabled(true);
            }
            item.setHidden(project.is_none());
        }
    }
}

impl Drop for NativeMenu {
    fn drop(&mut self) {
        DOCK_TARGET.with(|target| target.borrow_mut().take());
        self.effects.detach_items();
        for item in self
            .items
            .iter()
            .map(|(_, item)| item)
            .chain(&self.recent_items)
        {
            // SAFETY: Removing the target prevents callbacks after it is released.
            unsafe { item.setTarget(None) };
        }
    }
}

fn install_dock_menu(app: &NSApplication, target: &Retained<DawMenuTarget>) {
    let Some(application_delegate) = app.delegate() else {
        return;
    };
    let delegate = &*application_delegate;
    let delegate: &AnyObject = delegate.as_ref();
    let class = delegate.class();
    if AnyClass::get(c"WinitApplicationDelegate") != Some(class) {
        return;
    }
    let selector = sel!(applicationDockMenu:);
    if class.instance_method(selector).is_none() {
        // SAFETY: AppKit calls this optional delegate method on the main thread.
        // The method returns an autoreleased object and takes one object argument.
        let added = unsafe {
            let implementation = std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, &NSApplication) -> *mut NSMenu,
                Imp,
            >(application_dock_menu);
            objc2::ffi::class_addMethod(
                std::ptr::from_ref(class).cast_mut(),
                selector,
                implementation,
                c"@@:@".as_ptr(),
            )
            .as_bool()
        };
        if !added {
            return;
        }
        // Refresh AppKit's optional delegate method checks with the same delegate.
        app.setDelegate(None);
        app.setDelegate(Some(&application_delegate));
    }
    DOCK_TARGET.with(|slot| *slot.borrow_mut() = Some(target.clone()));
}

extern "C-unwind" fn application_dock_menu(
    _delegate: &AnyObject,
    _selector: Sel,
    app: &NSApplication,
) -> *mut NSMenu {
    DOCK_TARGET.with(|target| {
        let target = target.borrow();
        let Some(target) = target.as_ref() else {
            return std::ptr::null_mut();
        };
        let projects = target.ivars().recent_projects.borrow();
        let mtm = app.mtm();
        let label = NSString::from_str(FileAction::OPEN_RECENT_MENU);
        let menu = NSMenu::new(mtm);
        let submenu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &label);
        menu.setAutoenablesItems(false);
        submenu.setAutoenablesItems(false);
        for project in projects.iter() {
            // SAFETY: DawMenuTarget declares the action and remains alive while the app owns its menus.
            let item = unsafe {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&project.name),
                    Some(sel!(performDockOpenRecent:)),
                    ns_string!(""),
                );
                item.setTarget(Some(target));
                item.setRepresentedObject(Some(&NSData::with_bytes(project.folder.as_bytes())));
                item
            };
            item.setToolTip(Some(&NSString::from_str(&project.folder.to_string_lossy())));
            submenu.addItem(&item);
        }
        let recent = NSMenuItem::new(mtm);
        recent.setTitle(&label);
        if !projects.is_empty() {
            recent.setSubmenu(Some(&submenu));
        }
        recent.setEnabled(target.ivars().recent_enabled.get());
        menu.addItem(&recent);
        Retained::autorelease_return(menu)
    })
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
