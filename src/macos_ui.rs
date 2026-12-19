//! macOS front end UI: a menu-bar item and a settings window with the same
//! rows as the Windows window (keyboard/mouse pack, volume, mute, start
//! with macOS, automatic update checks), drawn with native AppKit controls.
//! Like STIKI it is an LSUIElement app: no Dock icon, but the menu-bar item
//! is always there, and "Quit" there (or closing the window's app) leaves
//! the chosen sound packs remembered for the next launch.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc::Sender, Mutex, OnceLock};

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType,
    NSButton, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSFont, NSImage, NSMenu,
    NSMenuDelegate, NSMenuItem, NSOpenPanel, NSStatusBar, NSSlider, NSTextAlignment, NSTextField,
    NSVariableStatusItemLength, NSView, NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};

use crate::audio::{Msg, VOLUME};
use crate::{pack, persist};

pub static MUTED: AtomicBool = AtomicBool::new(false);

/// Set while the event tap cannot be created, cleared as soon as one key
/// event arrives. Lets the window tell "allowed but still silent" apart
/// from "not allowed yet".
pub static TAP_FAILED: AtomicBool = AtomicBool::new(false);

const STIKI: &str = "https://stiki.dakshsharma.tech";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES_API: &str = "https://api.github.com/repos/frypan05/clickity/releases/latest";
const LAUNCH_AGENT: &str = "tech.clickity.keyboard-sounds.plist";
const VOLUMES: [u32; 9] = [10, 25, 40, 55, 70, 85, 100, 150, 200];

// Update-check states, as in the Windows window.
const UPD_IDLE: u8 = 0;
const UPD_CHECKING: u8 = 1;
const UPD_AVAILABLE: u8 = 3;
const UPD_FAILED: u8 = 4;

struct UpdateState {
    state: u8,
    version: String,
    url: String,
    last_check: u64,
    auto: bool,
    checking: bool,
}

static UPDATE: OnceLock<Mutex<UpdateState>> = OnceLock::new();

fn update_state() -> &'static Mutex<UpdateState> {
    UPDATE.get_or_init(|| {
        Mutex::new(UpdateState { state: UPD_IDLE, version: String::new(), url: String::new(), last_check: 0, auto: true, checking: false })
    })
}

fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// "just now", "5 minutes ago", "7 hours ago", "3 days ago" (as on Windows).
fn checked_ago(last: u64, now: u64) -> String {
    let ago = now.saturating_sub(last);
    if ago < 60 {
        "just now".into()
    } else if ago < 3600 {
        let m = ago / 60;
        if m == 1 { "1 minute ago".into() } else { format!("{m} minutes ago") }
    } else if ago < 86_400 {
        let h = ago / 3600;
        if h == 1 { "1 hour ago".into() } else { format!("{h} hours ago") }
    } else {
        let d = ago / 86_400;
        if d == 1 { "1 day ago".into() } else { format!("{d} days ago") }
    }
}

fn update_hint() -> String {
    let s = update_state().lock().unwrap();
    match s.state {
        UPD_CHECKING => "Checking GitHub releases…".into(),
        UPD_AVAILABLE => format!("Clickity {} is available.", s.version),
        UPD_FAILED => "Couldn't check for updates.".into(),
        _ if s.last_check == 0 => "Not checked yet.".into(),
        _ => format!("Up to date. Checked {}.", checked_ago(s.last_check, now_unix())),
    }
}

fn is_newer(remote: &str, local: &str) -> bool {
    let num = |s: &str| s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<u64>().unwrap_or(0);
    let mut remote = remote.split('.').map(num);
    let mut local = local.split('.').map(num);
    loop {
        match (remote.next(), local.next()) {
            (Some(r), Some(l)) if r != l => return r > l,
            (Some(_), Some(_)) => {}
            (Some(r), None) => return r > 0,
            _ => return false,
        }
    }
}

/// One GET of the latest-release JSON, via the curl every Mac ships.
fn fetch_latest() -> Option<(String, String)> {
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "10", "-H", "Accept: application/vnd.github+json", RELEASES_API])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let tag = value.get("tag_name")?.as_str()?;
    // Prefer the direct .dmg asset so "Download" grabs the installer itself.
    let asset = value.get("assets").and_then(|a| a.as_array()).and_then(|assets| {
        assets.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some("Clickity-macos-universal.dmg"))
    });
    let url = asset
        .and_then(|a| a.get("browser_download_url"))
        .and_then(|u| u.as_str())
        .or_else(|| value.get("html_url")?.as_str())?;
    Some((tag.strip_prefix('v').unwrap_or(tag).to_string(), url.to_string()))
}

fn run_one_check() {
    {
        let mut s = update_state().lock().unwrap();
        if s.checking {
            return;
        }
        s.checking = true;
        s.state = UPD_CHECKING;
    }
    let result = fetch_latest();
    let mut s = update_state().lock().unwrap();
    s.checking = false;
    s.last_check = now_unix();
    match result {
        Some((version, url)) if is_newer(&version, VERSION) => {
            s.state = UPD_AVAILABLE;
            s.version = version;
            s.url = url;
        }
        Some(_) => {
            s.state = UPD_IDLE;
            s.version.clear();
            s.url.clear();
        }
        None => {
            if s.state != UPD_AVAILABLE {
                s.state = UPD_FAILED;
            }
        }
    }
}

fn spawn_update_check() {
    std::thread::spawn(run_one_check);
}

// ---- Start with macOS (a per-user LaunchAgent, the macOS Run-key) ----

fn launch_agent_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library").join("LaunchAgents").join(LAUNCH_AGENT))
}

fn launch_agent_on() -> bool {
    launch_agent_path().is_some_and(|p| p.is_file())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// What launchd should run: the .app through `open` when inside one
/// (Clickity.app/Contents/MacOS/clickity-bin), else the binary itself with
/// the remembered pack.
fn launch_agent_args(keyboard_pack: Option<&Path>) -> Vec<String> {
    let exe = std::env::current_exe().unwrap_or_default();
    let mut bundle: Option<PathBuf> = None;
    let mut cur: Option<&Path> = Some(&exe);
    while let Some(p) = cur {
        if p.extension().is_some_and(|e| e == "app") {
            bundle = Some(p.to_path_buf());
            break;
        }
        cur = p.parent();
    }
    if let Some(app) = bundle {
        return vec!["/usr/bin/open".into(), "-a".into(), app.display().to_string()];
    }
    let mut args = vec![exe.display().to_string()];
    if let Some(p) = keyboard_pack {
        args.push(p.display().to_string());
    }
    args
}

fn set_launch_agent(on: bool, keyboard_pack: Option<&Path>) {
    let Some(plist) = launch_agent_path() else { return };
    if on {
        let args: String = launch_agent_args(keyboard_pack).iter().map(|a| format!("\t\t<string>{}</string>", xml_escape(a))).collect::<Vec<_>>().join("\n");
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\t<key>Label</key><string>tech.clickity.keyboard-sounds</string>\n\t<key>ProgramArguments</key>\n\t<array>\n{args}\n\t</array>\n\t<key>RunAtLoad</key><true/>\n</dict>\n</plist>\n"
        );
        if let Some(dir) = plist.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::write(&plist, body).is_err() {
            return;
        }
        let _ = std::process::Command::new("/bin/launchctl").arg("load").arg("-w").arg(&plist).status();
    } else {
        let _ = std::process::Command::new("/bin/launchctl").arg("unload").arg("-w").arg(&plist).status();
        let _ = std::fs::remove_file(&plist);
    }
}

// ---- The AppKit target: menu actions, window controls, shared state ----

struct Ivars {
    tx: Sender<Msg>,
    keyboard: RefCell<Option<(PathBuf, String)>>,
    keyboard_error: RefCell<Option<String>>,
    mouse: RefCell<Option<(PathBuf, String)>>,
    window: RefCell<Option<Retained<NSWindow>>>,
    keyboard_name: RefCell<Option<Retained<NSTextField>>>,
    keyboard_path: RefCell<Option<Retained<NSTextField>>>,
    mouse_name: RefCell<Option<Retained<NSTextField>>>,
    mouse_path: RefCell<Option<Retained<NSTextField>>>,
    update_text: RefCell<Option<Retained<NSTextField>>>,
    update_button: RefCell<Option<Retained<NSButton>>>,
    volume_value: RefCell<Option<Retained<NSTextField>>>,
    slider: RefCell<Option<Retained<NSSlider>>>,
    mute_box: RefCell<Option<Retained<NSButton>>>,
    startup_box: RefCell<Option<Retained<NSButton>>>,
    auto_box: RefCell<Option<Retained<NSButton>>>,
    permission_text: RefCell<Option<Retained<NSTextField>>>,
}

type PackSlot = Option<(PathBuf, String)>;

fn pack_hint(slot: &PackSlot, error: &Option<String>, none: &str) -> String {
    if let Some(e) = error {
        return e.clone();
    }
    match slot {
        Some((_, name)) => name.clone(),
        None => none.into(),
    }
}

fn set_text(field: &RefCell<Option<Retained<NSTextField>>>, text: &str) {
    if let Some(f) = field.borrow().as_ref() {
        f.setStringValue(&NSString::from_str(text));
    }
}

fn set_checked(field: &RefCell<Option<Retained<NSButton>>>, on: bool) {
    if let Some(b) = field.borrow().as_ref() {
        b.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
    }
}

fn checked(field: &RefCell<Option<Retained<NSButton>>>) -> bool {
    field.borrow().as_ref().is_some_and(|b| b.state() == NSControlStateValueOn)
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = objc2::MainThreadOnly]
    #[ivars = Ivars]
    struct Target;

    impl Target {
        #[unsafe(method(openClickity:))]
        fn open_clickity(&self, _sender: Option<&AnyObject>) {
            self.show_window();
        }

        #[unsafe(method(chooseKeyboard:))]
        fn choose_keyboard(&self, _sender: Option<&AnyObject>) {
            self.choose(false);
        }

        #[unsafe(method(chooseMouse:))]
        fn choose_mouse(&self, _sender: Option<&AnyObject>) {
            self.choose(true);
        }

        #[unsafe(method(toggleMute:))]
        fn toggle_mute(&self, _sender: Option<&AnyObject>) {
            MUTED.fetch_xor(true, Ordering::Relaxed);
            set_checked(&self.ivars().mute_box, MUTED.load(Ordering::Relaxed));
        }

        #[unsafe(method(toggleStartup:))]
        fn toggle_startup(&self, _sender: Option<&AnyObject>) {
            let on = checked(&self.ivars().startup_box);
            let kb = self.ivars().keyboard.borrow().as_ref().map(|(p, _)| p.clone());
            set_launch_agent(on, kb.as_deref());
        }

        #[unsafe(method(toggleAutoUpdate:))]
        fn toggle_auto_update(&self, _sender: Option<&AnyObject>) {
            let on = checked(&self.ivars().auto_box);
            update_state().lock().unwrap().auto = on;
            if on {
                spawn_update_check();
            }
        }

        #[unsafe(method(volumeChanged:))]
        fn volume_changed(&self, _sender: Option<&AnyObject>) {
            let v = self.ivars().slider.borrow().as_ref().map(|s| s.doubleValue()).unwrap_or(70.0);
            let v = v.round().clamp(0.0, 200.0) as u32;
            VOLUME.store(v, Ordering::Relaxed);
            set_text(&self.ivars().volume_value, &v.to_string());
        }

        #[unsafe(method(setVolume:))]
        fn set_volume(&self, sender: Option<&AnyObject>) {
            if let Some(sender) = sender {
                let item = unsafe { &*(sender as *const AnyObject as *const NSMenuItem) };
                let v = item.tag().clamp(0, 200) as u32;
                VOLUME.store(v, Ordering::Relaxed);
                if let Some(s) = self.ivars().slider.borrow().as_ref() {
                    s.setDoubleValue(v as f64);
                }
                set_text(&self.ivars().volume_value, &v.to_string());
            }
        }

        #[unsafe(method(checkUpdate:))]
        fn check_update(&self, _sender: Option<&AnyObject>) {
            let (state, url) = {
                let s = update_state().lock().unwrap();
                (s.state, s.url.clone())
            };
            if state == UPD_AVAILABLE {
                if let Some(u) = NSURL::URLWithString(&NSString::from_str(&url)) {
                    let _ = NSWorkspace::sharedWorkspace().openURL(&u);
                }
                return;
            }
            run_one_check();
            self.refresh_labels();
        }

        #[unsafe(method(openStiki:))]
        fn open_stiki(&self, _sender: Option<&AnyObject>) {
            if let Some(u) = NSURL::URLWithString(&NSString::from_str(STIKI)) {
                let _ = NSWorkspace::sharedWorkspace().openURL(&u);
            }
        }

        #[unsafe(method(quitApp:))]
        fn quit_app(&self, _sender: Option<&AnyObject>) {
            // The chosen packs are already on disk; quitting loses nothing.
            std::process::exit(0);
        }

        #[unsafe(method(fixPermission:))]
        fn fix_permission(&self, _sender: Option<&AnyObject>) {
            show_accessibility_alert(self.mtm());
        }
    }

    unsafe impl NSObjectProtocol for Target {}

    unsafe impl NSMenuDelegate for Target {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.refresh_labels();
            fill_menu(self, menu);
        }
    }

    unsafe impl NSApplicationDelegate for Target {
        // Clicking the app icon while we are already running (window closed
        // to the menu bar) sends a reopen event, not a new launch. Without
        // this the window could never come back.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        #[allow(non_snake_case)]
        fn applicationShouldHandleReopen_hasVisibleWindows(
            &self,
            _sender: &NSApplication,
            _has_visible_windows: bool,
        ) -> bool {
            self.show_window();
            true
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker, ivars: Ivars) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(ivars);
        unsafe { msg_send![super(this), init] }
    }

    fn choose(&self, mouse: bool) {
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseDirectories(false);
        panel.setCanChooseFiles(true);
        panel.setMessage(Some(&NSString::from_str("Choose a Mechvibes sound pack (.zip). Do not unzip it.")));
        if panel.runModal() != 1 {
            return;
        }
        let Some(url) = panel.URLs().firstObject() else { return };
        let Some(path_str) = url.path() else { return };
        let path = autoreleasepool(|pool| PathBuf::from(unsafe { path_str.to_str(pool) }.to_string()));
        match pack::load(&path) {
            Ok(p) => {
                let name = p.name.clone();
                let is_mouse = mouse || (p.defines_mouse() && !p.defines_keyboard());
                if is_mouse {
                    let _ = self.ivars().tx.send(Msg::LoadMouse(std::sync::Arc::new(p)));
                    *self.ivars().mouse.borrow_mut() = Some((path.clone(), name));
                    persist::remember_mouse(&path);
                } else {
                    let _ = self.ivars().tx.send(Msg::LoadKb(std::sync::Arc::new(p)));
                    *self.ivars().keyboard.borrow_mut() = Some((path.clone(), name));
                    *self.ivars().keyboard_error.borrow_mut() = None;
                    persist::remember_keyboard(&path);
                }
                self.refresh_labels();
            }
            Err(e) => {
                let alert = NSAlert::new(self.mtm());
                alert.setMessageText(&NSString::from_str("Clickity could not load that sound pack"));
                alert.setInformativeText(&NSString::from_str(&format!("Could not load {}\n\n{e}", path.display())));
                let _ = alert.runModal();
            }
        }
    }

    fn refresh_labels(&self) {
        let iv = self.ivars();
        let kb_hint = pack_hint(&iv.keyboard.borrow(), &iv.keyboard_error.borrow(), "No keyboard pack loaded.");
        set_text(&iv.keyboard_name, &kb_hint);
        set_text(&iv.keyboard_path, &iv.keyboard.borrow().as_ref().map(|(p, _)| p.display().to_string()).unwrap_or_default());
        let none = "No mouse pack loaded.".to_string();
        set_text(&iv.mouse_name, &iv.mouse.borrow().as_ref().map(|(_, n)| n.clone()).unwrap_or(none));
        set_text(&iv.mouse_path, &iv.mouse.borrow().as_ref().map(|(p, _)| p.display().to_string()).unwrap_or_default());
        set_text(&iv.update_text, &update_hint());
        {
            let s = update_state().lock().unwrap();
            let title = match s.state {
                UPD_AVAILABLE => "Download",
                UPD_CHECKING => "Checking…",
                _ => "Check again",
            };
            if let Some(b) = iv.update_button.borrow().as_ref() {
                b.setTitle(&NSString::from_str(title));
            }
        }
        set_checked(&iv.mute_box, MUTED.load(Ordering::Relaxed));
        set_checked(&iv.startup_box, launch_agent_on());
        set_checked(&iv.auto_box, update_state().lock().unwrap().auto);
        let v = VOLUME.load(Ordering::Relaxed);
        if let Some(s) = iv.slider.borrow().as_ref() {
            s.setDoubleValue(v as f64);
        }
        set_text(&iv.volume_value, &v.to_string());
        let trusted = accessibility_trusted();
        let hint = if trusted && TAP_FAILED.load(Ordering::Relaxed) {
            "Allowed, but macOS isn't delivering key events. Quit and reopen Clickity."
        } else if trusted {
            "Accessibility permission: granted."
        } else if is_translocated() {
            "Move Clickity to Applications - a temporary folder can't keep a permission."
        } else {
            "Accessibility permission needed for key sounds - see the menu bar."
        };
        set_text(&iv.permission_text, hint);
        if let Some(f) = iv.permission_text.borrow().as_ref() {
            let color = if trusted { NSColor::secondaryLabelColor() } else { NSColor::systemRedColor() };
            f.setTextColor(Some(&color));
        }
    }

    fn show_window(&self) {
        let mtm = self.mtm();
        if let Some(w) = self.ivars().window.borrow().as_ref() {
            w.makeKeyAndOrderFront(None);
            NSApplication::sharedApplication(mtm).activate();
            return;
        }
        let window = build_window(self, mtm);
        *self.ivars().window.borrow_mut() = Some(window.clone());
        self.refresh_labels();
        window.center();
        window.makeKeyAndOrderFront(None);
        NSApplication::sharedApplication(mtm).activate();
    }
}

fn menu_item(mtm: MainThreadMarker, target: &Target, title: &str, action: Sel) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &NSString::from_str(title), Some(action), &NSString::from_str(""))
    };
    unsafe { item.setTarget(Some(target)) };
    item
}

fn set_item_checked(item: &NSMenuItem, on: bool) {
    item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
}

/// Rebuilt every time the menu-bar menu opens, so it shows current state —
/// the same items as the Windows tray menu.
fn fill_menu(target: &Target, menu: &NSMenu) {
    let mtm = target.mtm();
    menu.removeAllItems();
    menu.addItem(&menu_item(mtm, target, "Open Clickity", sel!(openClickity:)));
    menu.addItem(&menu_item(mtm, target, "Open keyboard pack (.zip)...", sel!(chooseKeyboard:)));
    menu.addItem(&menu_item(mtm, target, "Open mouse pack (.zip)...", sel!(chooseMouse:)));
    let mute = menu_item(mtm, target, "Mute", sel!(toggleMute:));
    set_item_checked(&mute, MUTED.load(Ordering::Relaxed));
    menu.addItem(&mute);

    let volumes = NSMenu::new(mtm);
    volumes.setAutoenablesItems(false);
    let current = VOLUME.load(Ordering::Relaxed);
    for v in VOLUMES {
        let item = menu_item(mtm, target, &format!("{v}%"), sel!(setVolume:));
        item.setTag(v as isize);
        set_item_checked(&item, current == v);
        volumes.addItem(&item);
    }
    let volume_item = NSMenuItem::new(mtm);
    volume_item.setTitle(&NSString::from_str("Volume"));
    volume_item.setSubmenu(Some(&volumes));
    menu.addItem(&volume_item);

    let startup = menu_item(mtm, target, "Start with macOS", sel!(toggleStartup:));
    set_item_checked(&startup, launch_agent_on());
    menu.addItem(&startup);
    let access_title = if accessibility_trusted() { "Accessibility: allowed" } else { "Allow Accessibility…" };
    menu.addItem(&menu_item(mtm, target, access_title, sel!(fixPermission:)));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&menu_item(mtm, target, "Quit Clickity", sel!(quitApp:)));
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn add_label(parent: &NSView, text: &str, frame: NSRect, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFrame(frame);
    parent.addSubview(&label);
    label
}

fn add_button(parent: &NSView, target: &Target, title: &str, action: Sel, frame: NSRect, mtm: MainThreadMarker) -> Retained<NSButton> {
    let button = unsafe { NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(target), Some(action), mtm) };
    button.setFrame(frame);
    parent.addSubview(&button);
    button
}

fn add_checkbox(parent: &NSView, target: &Target, title: &str, action: Sel, frame: NSRect, mtm: MainThreadMarker) -> Retained<NSButton> {
    let chk = unsafe { NSButton::checkboxWithTitle_target_action(&NSString::from_str(title), Some(target), Some(action), mtm) };
    chk.setFrame(frame);
    parent.addSubview(&chk);
    chk
}

/// Small bold section label ("sound", "playback", …).
fn add_heading(parent: &NSView, text: &str, frame: NSRect, mtm: MainThreadMarker) {
    let label = add_label(parent, text, frame, mtm);
    label.setFont(Some(&NSFont::boldSystemFontOfSize(12.0)));
}

/// A fixed-size native window with the Windows window's rows: sound packs,
/// volume, playback, startup, updates, then the about rows. AppKit's
/// origin is bottom-left, so `y` is a cursor walking down from the top.
fn build_window(target: &Target, mtm: MainThreadMarker) -> Retained<NSWindow> {
    let iv = target.ivars();
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            rect(0.0, 0.0, 640.0, 760.0),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    window.setTitle(&NSString::from_str("Clickity"));
    let content = window.contentView().expect("window has a content view");
    let view: &NSView = &content;
    let mut y = 732.0f64;
    let mut row = |h: f64| {
        y -= h;
        y
    };

    let wordmark = add_label(view, "clickity.", rect(24.0, row(30.0), 300.0, 30.0), mtm);
    wordmark.setFont(Some(&NSFont::boldSystemFontOfSize(22.0)));
    let _ = row(12.0);
    let heading = add_label(view, "general.", rect(24.0, row(38.0), 300.0, 38.0), mtm);
    heading.setFont(Some(&NSFont::boldSystemFontOfSize(30.0)));

    // sound
    let _ = row(16.0);
    add_heading(view, "sound", rect(24.0, row(18.0), 200.0, 18.0), mtm);
    let top = row(20.0);
    add_label(view, "Keyboard pack", rect(24.0, top, 240.0, 20.0), mtm);
    add_button(view, target, "Choose ZIP", sel!(chooseKeyboard:), rect(504.0, top - 4.0, 112.0, 28.0), mtm);
    *iv.keyboard_name.borrow_mut() = Some(add_label(view, "", rect(24.0, row(18.0), 440.0, 18.0), mtm));
    *iv.keyboard_path.borrow_mut() = Some(add_label(view, "", rect(24.0, row(18.0), 560.0, 18.0), mtm));

    let _ = row(10.0);
    let top = row(20.0);
    add_label(view, "Mouse pack", rect(24.0, top, 240.0, 20.0), mtm);
    add_button(view, target, "Choose ZIP", sel!(chooseMouse:), rect(504.0, top - 4.0, 112.0, 28.0), mtm);
    *iv.mouse_name.borrow_mut() = Some(add_label(view, "", rect(24.0, row(18.0), 440.0, 18.0), mtm));
    *iv.mouse_path.borrow_mut() = Some(add_label(view, "", rect(24.0, row(18.0), 560.0, 18.0), mtm));

    let _ = row(10.0);
    let top = row(20.0);
    add_label(view, "Volume", rect(24.0, top, 240.0, 20.0), mtm);
    add_label(view, "How loud key presses play.", rect(24.0, row(18.0), 300.0, 18.0), mtm);
    let slider = NSSlider::initWithFrame(mtm.alloc(), rect(340.0, top - 2.0, 200.0, 24.0));
    slider.setMinValue(0.0);
    slider.setMaxValue(200.0);
    slider.setContinuous(true);
    unsafe { slider.setTarget(Some(target)) };
    unsafe { slider.setAction(Some(sel!(volumeChanged:))) };
    view.addSubview(&slider);
    *iv.slider.borrow_mut() = Some(slider);
    *iv.volume_value.borrow_mut() = Some(add_label(view, "70", rect(548.0, top - 1.0, 60.0, 18.0), mtm));

    // playback
    let _ = row(16.0);
    add_heading(view, "playback", rect(24.0, row(18.0), 200.0, 18.0), mtm);
    let top = row(20.0);
    *iv.mute_box.borrow_mut() = Some(add_checkbox(view, target, "Mute", sel!(toggleMute:), rect(24.0, top, 300.0, 20.0), mtm));
    add_label(view, "Silence key sounds without unloading the pack.", rect(24.0, row(18.0), 440.0, 18.0), mtm);

    // startup
    let _ = row(16.0);
    add_heading(view, "startup", rect(24.0, row(18.0), 200.0, 18.0), mtm);
    let top = row(20.0);
    *iv.startup_box.borrow_mut() = Some(add_checkbox(view, target, "Start with macOS", sel!(toggleStartup:), rect(24.0, top, 300.0, 20.0), mtm));
    add_label(view, "Open Clickity when you sign in.", rect(24.0, row(18.0), 440.0, 18.0), mtm);

    // updates
    let _ = row(16.0);
    add_heading(view, "updates", rect(24.0, row(18.0), 200.0, 18.0), mtm);
    let top = row(20.0);
    *iv.auto_box.borrow_mut() = Some(add_checkbox(view, target, "Check automatically", sel!(toggleAutoUpdate:), rect(24.0, top, 300.0, 20.0), mtm));
    add_label(view, "Daily, except on metered connections.", rect(24.0, row(18.0), 440.0, 18.0), mtm);
    let top = row(20.0);
    add_label(view, "Update status", rect(24.0, top, 240.0, 20.0), mtm);
    *iv.update_button.borrow_mut() = Some(add_button(view, target, "Check again", sel!(checkUpdate:), rect(504.0, top - 4.0, 112.0, 28.0), mtm));
    *iv.update_text.borrow_mut() = Some(add_label(view, "", rect(24.0, row(18.0), 440.0, 18.0), mtm));

    // about
    let _ = row(16.0);
    add_heading(view, "about", rect(24.0, row(18.0), 200.0, 18.0), mtm);
    let top = row(20.0);
    add_label(view, "Clickity", rect(24.0, top, 240.0, 20.0), mtm);
    let version_label = add_label(view, VERSION, rect(500.0, top, 116.0, 20.0), mtm);
    version_label.setAlignment(NSTextAlignment::Right);
    add_label(view, "Mechanical Keyboard sounds from any sound packs.", rect(24.0, row(18.0), 440.0, 18.0), mtm);
    let top = row(20.0);
    add_label(view, "STIKI", rect(24.0, top, 240.0, 20.0), mtm);
    add_button(view, target, "Open", sel!(openStiki:), rect(504.0, top - 4.0, 112.0, 28.0), mtm);
    add_label(view, "Sticky notes that stay at the edge of your screen.", rect(24.0, row(18.0), 440.0, 18.0), mtm);

    let _ = row(10.0);
    *iv.permission_text.borrow_mut() = Some(add_label(view, "", rect(24.0, row(18.0), 592.0, 18.0), mtm));

    debug_assert!(y >= 0.0, "window content overflowed");
    window
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> bool;
}

/// Without Accessibility trust the event tap gets nothing and every pack
/// stays silent — in a bundled app that failure is invisible, so say so.
fn accessibility_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// The system prompt path: shows the standard "Clickity would like to
/// control this computer" dialog and (re)registers this binary's identity
/// in the Accessibility list. Toggling an existing entry in System
/// Settings does not re-stamp an ad-hoc-signed binary after an update, so
/// a grant can look enabled while the trust check still fails; this is
/// the only API that refreshes it. True once the user allows.
fn accessibility_trusted_with_prompt() -> bool {
    let key = NSString::from_str("AXTrustedCheckOptionPrompt");
    let options = unsafe {
        NSDictionary::<NSString, NSNumber>::dictionaryWithObject_forKey(
            &NSNumber::new_bool(true),
            ProtocolObject::from_ref(&*key),
        )
    };
    unsafe { AXIsProcessTrustedWithOptions(options.as_ref() as *const NSDictionary<NSString, NSNumber> as *const std::ffi::c_void) }
}

const BUNDLE_ID: &str = "tech.clickity.keyboard-sounds";

/// macOS runs a quarantined app opened straight from the DMG or Downloads in
/// a random read-only "AppTranslocation" folder. Privacy grants are tied to
/// that path, so they never stick and the app asks again every launch.
fn is_translocated() -> bool {
    std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains("/AppTranslocation/"))
}

/// The Accessibility entry is tied to the code signature. Ad-hoc signed
/// builds get a fresh signature on every release, so after an update the old
/// entry stays toggled on while the new build counts as untrusted. Removing
/// the stale entry lets the prompt below register this build cleanly.
fn reset_accessibility_entry() {
    let _ = std::process::Command::new("/usr/bin/tccutil")
        .args(["reset", "Accessibility", BUNDLE_ID])
        .status();
}

fn open_accessibility_settings() {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
    )) {
        let _ = NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

fn show_accessibility_alert(mtm: MainThreadMarker) {
    let alert = NSAlert::new(mtm);
    if accessibility_trusted() {
        alert.setMessageText(&NSString::from_str("Accessibility is already allowed"));
        alert.setInformativeText(&NSString::from_str(
            "Clickity can hear your keys. If key sounds still don't play, quit Clickity and open it again. If that doesn't help, Repair permission re-registers this build with macOS.",
        ));
        alert.addButtonWithTitle(&NSString::from_str("OK"));
        alert.addButtonWithTitle(&NSString::from_str("Repair permission"));
        // NSAlertSecondButtonReturn
        if alert.runModal() == 1001 {
            reset_accessibility_entry();
            let _ = accessibility_trusted_with_prompt();
        }
        return;
    }
    if is_translocated() {
        alert.setMessageText(&NSString::from_str("Move Clickity to Applications first"));
        alert.setInformativeText(&NSString::from_str(
            "macOS is running Clickity from a temporary read-only folder, so an Accessibility grant can never stick. Drag Clickity.app into Applications, open it from there, then allow it in System Settings > Privacy & Security > Accessibility.",
        ));
        alert.addButtonWithTitle(&NSString::from_str("OK"));
        let _ = alert.runModal();
        return;
    }
    alert.setMessageText(&NSString::from_str("Allow Clickity to hear your keys"));
    alert.setInformativeText(&NSString::from_str(
        "Keyboard sounds need Accessibility permission. If Clickity is already listed and switched on but the sounds stay silent, its entry is stale after an update: Repair permission removes it and registers this build again.",
    ));
    alert.addButtonWithTitle(&NSString::from_str("Open Accessibility Settings"));
    alert.addButtonWithTitle(&NSString::from_str("Repair permission"));
    alert.addButtonWithTitle(&NSString::from_str("Later"));
    match alert.runModal() {
        // NSAlertFirstButtonReturn, NSAlertSecondButtonReturn
        1000 => open_accessibility_settings(),
        1001 => {
            reset_accessibility_entry();
            let _ = accessibility_trusted_with_prompt();
        }
        _ => {}
    }
}

/// Sets up the menu-bar item and window, then runs the AppKit event loop.
/// Must be called on the main thread; never returns.
pub fn run_ui(tx: Sender<Msg>, keyboard: PackSlot, keyboard_error: Option<String>, mouse: PackSlot) -> ! {
    let mtm = MainThreadMarker::new().expect("the macOS UI must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let target = Target::new(
        mtm,
        Ivars {
            tx,
            keyboard: RefCell::new(keyboard),
            keyboard_error: RefCell::new(keyboard_error),
            mouse: RefCell::new(mouse),
            window: RefCell::new(None),
            keyboard_name: RefCell::new(None),
            keyboard_path: RefCell::new(None),
            mouse_name: RefCell::new(None),
            mouse_path: RefCell::new(None),
            update_text: RefCell::new(None),
            update_button: RefCell::new(None),
            volume_value: RefCell::new(None),
            slider: RefCell::new(None),
            mute_box: RefCell::new(None),
            startup_box: RefCell::new(None),
            auto_box: RefCell::new(None),
            permission_text: RefCell::new(None),
        },
    );

    app.setDelegate(Some(ProtocolObject::from_ref(&*target)));

    // Main menu: without it the key equivalents (Cmd+Q, Cmd+W) go nowhere.
    let main_menu = NSMenu::new(mtm);
    let app_menu_item = NSMenuItem::new(mtm);
    let app_menu = NSMenu::new(mtm);
    app_menu.setAutoenablesItems(false);
    let quit_item = menu_item(mtm, &target, "Quit Clickity", sel!(quitApp:));
    quit_item.setKeyEquivalent(&NSString::from_str("q"));
    app_menu.addItem(&quit_item);
    app_menu_item.setSubmenu(Some(&app_menu));
    main_menu.addItem(&app_menu_item);
    let window_menu_item = NSMenuItem::new(mtm);
    window_menu_item.setTitle(&NSString::from_str("Window"));
    let window_menu = NSMenu::new(mtm);
    window_menu.setAutoenablesItems(false);
    let close_item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc(),
            &NSString::from_str("Close Window"),
            Some(sel!(performClose:)),
            &NSString::from_str("w"),
        )
    };
    window_menu.addItem(&close_item);
    window_menu_item.setSubmenu(Some(&window_menu));
    main_menu.addItem(&window_menu_item);
    app.setMainMenu(Some(&main_menu));

    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    menu.setDelegate(Some(ProtocolObject::from_ref(&*target)));
    fill_menu(&target, &menu);

    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(mtm) {
        // A template symbol follows the menu bar's light/dark appearance.
        match NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str("keyboard"),
            Some(&NSString::from_str("Clickity")),
        ) {
            Some(icon) => {
                icon.setTemplate(true);
                button.setImage(Some(&icon));
            }
            None => button.setTitle(&NSString::from_str("Clickity")),
        }
        button.setToolTip(Some(&NSString::from_str("Clickity")));
    }
    item.setMenu(Some(&menu));

    target.show_window();
    if update_state().lock().unwrap().auto {
        spawn_update_check();
    }
    // A grant from an older build never matches this one: ad-hoc signatures
    // change with every release, so the Accessibility toggle can look on
    // while this process is untrusted. Clear the stale entry, then let
    // macOS's own prompt register this build. A translocated app can never
    // keep a grant, so explain that instead of prompting in a loop.
    if !accessibility_trusted() {
        if is_translocated() {
            show_accessibility_alert(mtm);
        } else {
            reset_accessibility_entry();
            let _ = accessibility_trusted_with_prompt();
        }
    }

    // Kept alive for as long as the app runs: dropping the status item or
    // its menu/target would take the menu-bar icon with it.
    let _keep = (&target, &menu, &item, &main_menu);
    app.run();
    std::process::exit(0)
}
