//! AppKit window and a session event tap that rewrites Enter's modifier flags.
//! Everything runs on the main run loop; no text or input-field inspection.
#![allow(unsafe_op_in_unsafe_fn)]
use enter_guard::*;
use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
    ptr::null_mut,
};

type Id = *mut c_void;
type Sel = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(
        class: Id,
        selector: Sel,
        imp: unsafe extern "C" fn(Id, Sel, Id),
        types: *const c_char,
    ) -> i8;
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: Id;
    fn AXIsProcessTrustedWithOptions(options: Id) -> bool;
    fn CGEventTapCreate(
        location: u32,
        place: u32,
        options: u32,
        mask: u64,
        callback: unsafe extern "C" fn(Id, u32, Id, Id) -> Id,
        info: Id,
    ) -> Id;
    fn CGEventTapEnable(tap: Id, enabled: bool);
    fn CGEventGetFlags(event: Id) -> u64;
    fn CGEventSetFlags(event: Id, flags: u64);
    fn CGEventGetIntegerValueField(event: Id, field: u32) -> i64;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: Id;
    fn CFRunLoopGetMain() -> Id;
    fn CFMachPortCreateRunLoopSource(allocator: Id, port: Id, order: isize) -> Id;
    fn CFRunLoopAddSource(run_loop: Id, source: Id, mode: Id);
}

// Each call states the real Objective-C method signature.
macro_rules! msg {
    ($obj:expr, $sel:expr, $ret:ty $(; $arg:expr => $ty:ty)*) => {{
        let f: unsafe extern "C" fn(Id, Sel $(, $ty)*) -> $ret =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f($obj, sel_registerName($sel.as_ptr()) $(, $arg)*)
    }};
}

unsafe fn class(name: &CStr) -> Id {
    objc_getClass(name.as_ptr())
}

unsafe fn string(text: &str) -> Id {
    msg!(class(c"NSString"), c"stringWithBytes:length:encoding:", Id;
        text.as_ptr() => *const u8; text.len() => usize; 4usize => usize)
}

const KEY_RETURN: u16 = 36;
const KEY_KEYPAD_ENTER: u16 = 76;
const KEY_F10: u16 = 109;
const KEY_DOWN: u32 = 10;
const KEY_UP: u32 = 11;
const TAP_DISABLED_BY_TIMEOUT: u32 = 0xffff_fffe;

struct State {
    enabled: bool,
    policy: Policy,
    tap: Id,
    window: Id,
    status: Id,
    app: Id,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        enabled: false,
        policy: Policy::default(),
        tap: null_mut(),
        window: null_mut(),
        status: null_mut(),
        app: null_mut(),
    });
}

unsafe fn status(text: &str) {
    let field = STATE.with(|s| s.borrow().status);
    msg!(field, c"setStringValue:", (); string(text) => Id);
}

unsafe fn pause() {
    STATE.with(|s| s.borrow_mut().enabled = false);
    status("停止中：Enterの動作を変更していません");
}

unsafe fn frontmost_is_discord() -> bool {
    let pool = msg!(class(c"NSAutoreleasePool"), c"new", Id);
    let workspace = msg!(class(c"NSWorkspace"), c"sharedWorkspace", Id);
    let app = msg!(workspace, c"frontmostApplication", Id);
    let url = if app.is_null() {
        null_mut()
    } else {
        msg!(app, c"executableURL", Id)
    };
    let path = if url.is_null() {
        null_mut()
    } else {
        msg!(url, c"path", Id)
    };
    let utf8 = if path.is_null() {
        std::ptr::null()
    } else {
        msg!(path, c"UTF8String", *const c_char)
    };
    let result = !utf8.is_null() && is_discord(&CStr::from_ptr(utf8).to_string_lossy());
    msg!(pool, c"drain", ());
    result
}

unsafe extern "C" fn event_callback(_: Id, kind: u32, event: Id, _: Id) -> Id {
    if kind == TAP_DISABLED_BY_TIMEOUT {
        CGEventTapEnable(STATE.with(|s| s.borrow().tap), true);
        return event;
    }
    if kind != KEY_DOWN && kind != KEY_UP {
        return event;
    }
    let key = CGEventGetIntegerValueField(event, 9) as u16;
    let flags = CGEventGetFlags(event);
    if kind == KEY_DOWN
        && key == KEY_F10
        && flags & (MAC_COMMAND | MAC_OPTION) == MAC_COMMAND | MAC_OPTION
    {
        pause();
        return event;
    }
    if key != KEY_RETURN && key != KEY_KEYPAD_ENTER {
        return event;
    }
    let keypad = key == KEY_KEYPAD_ENTER;
    let action = if kind == KEY_DOWN {
        let remap = (STATE.with(|s| s.borrow().enabled)
            && flags & (MAC_SHIFT | MAC_CONTROL | MAC_OPTION) == 0
            && frontmost_is_discord())
        .then_some(flags & MAC_COMMAND != 0);
        STATE.with(|s| s.borrow_mut().policy.down(keypad, remap))
    } else {
        STATE.with(|s| s.borrow_mut().policy.up(keypad))
    };
    match action {
        Action::Pass => event,
        Action::Suppress => null_mut(),
        Action::Newline | Action::Send => {
            CGEventSetFlags(event, mac_flags(flags, action == Action::Send));
            event
        }
    }
}

unsafe extern "C" fn enable(_: Id, _: Sel, _: Id) {
    // Shows macOS's own Accessibility prompt the first time.
    let options = msg!(class(c"NSDictionary"), c"dictionaryWithObject:forKey:", Id;
        msg!(class(c"NSNumber"), c"numberWithBool:", Id; 1i8 => i8) => Id;
        kAXTrustedCheckOptionPrompt => Id);
    if !AXIsProcessTrustedWithOptions(options) {
        status("「アクセシビリティ」でEnterGuardを許可してから、もう一度押してください");
        return;
    }
    let mut tap = STATE.with(|s| s.borrow().tap);
    if tap.is_null() {
        tap = CGEventTapCreate(
            1, // session
            0, // head insert
            0, // active filter
            (1 << KEY_DOWN) | (1 << KEY_UP),
            event_callback,
            null_mut(),
        );
        if tap.is_null() {
            status("キー監視を開始できません。EnterGuardを再起動してください");
            return;
        }
        let source = CFMachPortCreateRunLoopSource(null_mut(), tap, 0);
        CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
        STATE.with(|s| s.borrow_mut().tap = tap);
    }
    CGEventTapEnable(tap, true);
    STATE.with(|s| s.borrow_mut().enabled = true);
    status("有効：Enterで改行 ／ ⌘Enterで送信");
}

unsafe extern "C" fn stop(_: Id, _: Sel, _: Id) {
    pause();
}

unsafe extern "C" fn quit(_: Id, _: Sel, _: Id) {
    let app = STATE.with(|s| s.borrow().app);
    msg!(app, c"terminate:", (); null_mut() => Id);
}

unsafe extern "C" fn show(_: Id, _: Sel, _: Id) {
    let (window, app) = STATE.with(|s| {
        let s = s.borrow();
        (s.window, s.app)
    });
    msg!(window, c"makeKeyAndOrderFront:", (); null_mut() => Id);
    msg!(app, c"activateIgnoringOtherApps:", (); 1i8 => i8);
}

unsafe fn label(view: Id, text: &str, y: f64) -> Id {
    let field = msg!(class(c"NSTextField"), c"labelWithString:", Id; string(text) => Id);
    msg!(field, c"setFrame:", (); rect(24., y, 632., 26.) => Rect);
    msg!(view, c"addSubview:", (); field => Id);
    field
}

unsafe fn button(view: Id, target: Id, text: &str, action: &CStr, x: f64) {
    let button = msg!(class(c"NSButton"), c"buttonWithTitle:target:action:", Id;
        string(text) => Id; target => Id; sel_registerName(action.as_ptr()) => Sel);
    msg!(button, c"setFrame:", (); rect(x, 24., 200., 36.) => Rect);
    msg!(view, c"addSubview:", (); button => Id);
}

unsafe fn menu_item(menu: Id, target: Id, title: &str, action: &CStr, key: &str) {
    let item = msg!(class(c"NSMenuItem"), c"alloc", Id);
    let item = msg!(item, c"initWithTitle:action:keyEquivalent:", Id;
        string(title) => Id; sel_registerName(action.as_ptr()) => Sel; string(key) => Id);
    msg!(item, c"setTarget:", (); target => Id);
    msg!(menu, c"addItem:", (); item => Id);
}

pub fn run() {
    unsafe {
        let _pool = msg!(class(c"NSAutoreleasePool"), c"new", Id);
        let app = msg!(class(c"NSApplication"), c"sharedApplication", Id);
        let _ = msg!(app, c"setActivationPolicy:", i8; 0isize => isize);
        let cls = objc_allocateClassPair(class(c"NSObject"), c"EnterGuardActions".as_ptr(), 0);
        for (name, action) in [
            (c"enable:", enable as unsafe extern "C" fn(Id, Sel, Id)),
            (c"pause:", stop),
            (c"quit:", quit),
            (c"show:", show),
        ] {
            class_addMethod(
                cls,
                sel_registerName(name.as_ptr()),
                action,
                c"v@:@".as_ptr(),
            );
        }
        objc_registerClassPair(cls);
        let target = msg!(cls, c"new", Id);
        let window = msg!(class(c"NSWindow"), c"alloc", Id);
        // Titled, closable, miniaturizable; buffered backing.
        let window = msg!(window, c"initWithContentRect:styleMask:backing:defer:", Id;
            rect(0., 0., 680., 300.) => Rect; 1usize | 2 | 4 => usize; 2usize => usize; 0i8 => i8);
        let title = format!("EnterGuard {}", env!("CARGO_PKG_VERSION"));
        msg!(window, c"setTitle:", (); string(&title) => Id);
        // The close button only hides the window; reopen it from the menu.
        msg!(window, c"setReleasedWhenClosed:", (); 0i8 => i8);
        let view = msg!(window, c"contentView", Id);
        let status_label = label(view, "", 250.);
        for (text, y) in [
            ("Discord（通常版・PTB・Canary）が最前面のときだけ：", 210.),
            ("Enter → 改行（Shift+Enter）　⌘Enter → 送信（Enter）", 184.),
            ("入力欄の種類や日本語の変換中かどうかは判定しません。", 144.),
            (
                "変換確定・検索・ログインなどで困るときは一時停止してください。",
                118.,
            ),
            (
                "⌘⌥F10ですぐ一時停止（環境によってはfnも）。最初は自分だけのチャンネルで試してください。",
                78.,
            ),
        ] {
            label(view, text, y);
        }
        button(view, target, "有効にする", c"enable:", 24.);
        button(view, target, "一時停止する", c"pause:", 240.);
        button(view, target, "終了する", c"quit:", 456.);
        let bar = msg!(class(c"NSMenu"), c"new", Id);
        let root = msg!(class(c"NSMenuItem"), c"new", Id);
        let menu = msg!(class(c"NSMenu"), c"new", Id);
        menu_item(menu, target, "画面を開く", c"show:", "");
        menu_item(menu, target, "一時停止する", c"pause:", "");
        menu_item(menu, target, "EnterGuardを終了", c"quit:", "q");
        msg!(root, c"setSubmenu:", (); menu => Id);
        msg!(bar, c"addItem:", (); root => Id);
        msg!(app, c"setMainMenu:", (); bar => Id);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.app = app;
            s.window = window;
            s.status = status_label;
        });
        pause();
        msg!(window, c"center", ());
        show(null_mut(), null_mut(), null_mut());
        msg!(app, c"run", ());
    }
}
