use enter_guard::*;
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::*, SystemServices::SS_LEFT, Threading::*},
    UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const TRAY: u32 = WM_APP + 1;
const FAILURE: u32 = WM_APP + 2;
const TOGGLE: usize = 101;
const HIDE: usize = 102;
const EXIT: usize = 103;
const OPEN: usize = 104;
const HELP: &str = "Discord（通常版・PTB・Canary）が最前面のときだけ、\r\nEnter → 改行（Shift+Enter）、Ctrl+Enter → 送信（Enter）に置き換えます。\r\nShift・Alt・Windowsキー付きのEnterは変えません。\r\n\r\n入力欄の種類や日本語の変換中かどうかは判定しません。変換確定・検索・ログインなどで困るときは一時停止してください。\r\n\r\nCtrl+Alt+F10ですぐ一時停止できます（再開は画面か通知領域から）。最初は自分だけのチャンネルで試してください。";

struct State {
    hwnd: HWND,
    status: HWND,
    buttons: [HWND; 3],
    help: HWND,
    icon: HICON,
    font: HFONT,
    hook: HHOOK,
    policy: Policy,
    taskbar_created: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        hwnd: null_mut(),
        status: null_mut(),
        buttons: [null_mut(); 3],
        help: null_mut(),
        icon: null_mut(),
        font: null_mut(),
        hook: null_mut(),
        policy: Policy::default(),
        taskbar_created: 0,
    });
}

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn tray(hwnd: HWND, icon: HICON, enabled: bool, action: NOTIFY_ICON_MESSAGE) -> bool {
    let mut n: NOTIFYICONDATAW = unsafe { zeroed() };
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = TRAY;
    n.hIcon = icon;
    let tip = wide(if enabled {
        "EnterGuard：有効"
    } else {
        "EnterGuard：停止中"
    });
    n.szTip[..tip.len()].copy_from_slice(&tip);
    unsafe { Shell_NotifyIconW(action, &n) != 0 }
}

fn refresh() {
    let (hwnd, status, toggle, icon, enabled) =
        state(|s| (s.hwnd, s.status, s.buttons[0], s.icon, !s.hook.is_null()));
    let (label, button) = if enabled {
        ("有効：Enterで改行／Ctrl+Enterで送信", "一時停止する")
    } else {
        ("停止中：Enterの動作を変更していません", "有効にする")
    };
    unsafe {
        SetWindowTextW(status, wide(label).as_ptr());
        SetWindowTextW(toggle, wide(button).as_ptr());
    }
    tray(hwnd, icon, enabled, NIM_MODIFY);
}

fn stop() {
    let hook = state(|s| std::mem::replace(&mut s.hook, null_mut()));
    if !hook.is_null() {
        unsafe { UnhookWindowsHookEx(hook) };
    }
    refresh();
}

fn toggle() {
    if !state(|s| s.hook.is_null()) {
        stop();
        return;
    }
    // A press already in progress must not be converted halfway through.
    if pressed(VK_RETURN) {
        return;
    }
    // The hook exists only while enabled, so re-enabling also recovers from
    // Windows silently removing a slow hook.
    let hook =
        unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), GetModuleHandleW(null()), 0) };
    if hook.is_null() {
        notice("キーボードの監視を開始できませんでした。");
    }
    state(|s| {
        s.hook = hook;
        s.policy = Policy::default();
    });
    refresh();
}

fn notice(message: &str) {
    unsafe {
        MessageBoxW(
            state(|s| s.hwnd),
            wide(message).as_ptr(),
            wide("EnterGuard").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}

fn pressed(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

fn foreground_is_discord() -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        if pid == 0 {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(process);
        ok != 0 && is_discord(&String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let key = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
    // Injected events, including our own replacements, pass through untouched.
    if code >= 0 && key.vkCode == VK_RETURN as u32 && key.flags & LLKHF_INJECTED == 0 {
        let keypad = key.flags & LLKHF_EXTENDED != 0;
        let action = match w as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let remap = (!pressed(VK_SHIFT)
                    && !pressed(VK_MENU)
                    && !pressed(VK_LWIN)
                    && !pressed(VK_RWIN)
                    && foreground_is_discord())
                .then(|| pressed(VK_CONTROL));
                state(|s| s.policy.down(keypad, remap))
            }
            _ => match state(|s| s.policy.up(keypad)) {
                Action::Pass => Action::Pass,
                _ => Action::Suppress,
            },
        };
        if matches!(action, Action::Newline | Action::Send) {
            inject(action == Action::Send, keypad);
        }
        if action != Action::Pass {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}

fn inject(send: bool, keypad: bool) {
    let inputs: Vec<INPUT> = sequence(send, pressed(VK_LCONTROL), pressed(VK_RCONTROL))
        .into_iter()
        .map(|(vk, up)| {
            let extended = vk == KEY_RCTRL || (vk == KEY_ENTER && keypad);
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }
                            | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 },
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        })
        .collect();
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent as usize != inputs.len() {
        // Never retry: part of the message may already have been sent.
        unsafe { PostMessageW(state(|s| s.hwnd), FAILURE, 0, 0) };
    }
}

fn show(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

fn tray_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        for (id, label) in [
            (OPEN, "画面を開く"),
            (TOGGLE, "有効／一時停止"),
            (EXIT, "終了"),
        ] {
            AppendMenuW(menu, MF_STRING, id, wide(label).as_ptr());
        }
        let mut p = zeroed();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(menu, TPM_RETURNCMD, p.x, p.y, 0, hwnd, null()) as usize;
        DestroyMenu(menu);
        on_command(hwnd, command);
    }
}

fn on_command(hwnd: HWND, id: usize) {
    unsafe {
        match id {
            OPEN => show(hwnd),
            TOGGLE => toggle(),
            HIDE => {
                ShowWindow(hwnd, SW_HIDE);
            }
            EXIT => {
                DestroyWindow(hwnd);
            }
            _ => (),
        }
    }
}

fn layout(hwnd: HWND) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let px = |n: i32| n * dpi / 96;
        let mut r = zeroed();
        GetClientRect(hwnd, &mut r);
        let width = r.right - px(40);
        let (status, help, buttons, old) = state(|s| (s.status, s.help, s.buttons, s.font));
        let font = CreateFontW(
            -px(16),
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            0,
            0,
            wide("Yu Gothic UI").as_ptr(),
        );
        state(|s| s.font = font);
        if !old.is_null() {
            DeleteObject(old);
        }
        let buttons_top = r.bottom - px(20 + 3 * 44);
        MoveWindow(status, px(20), px(16), width, px(30), 1);
        MoveWindow(help, px(20), px(56), width, buttons_top - px(72), 1);
        for (i, button) in buttons.iter().enumerate() {
            MoveWindow(
                *button,
                px(20),
                buttons_top + px(44 * i as i32),
                width,
                px(36),
                1,
            );
        }
        for control in [status, help].iter().chain(&buttons) {
            SendMessageW(*control, WM_SETFONT, font as usize, 1);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg != 0 && msg == state(|s| s.taskbar_created) {
        // Explorer restarted: put the tray icon back.
        let (icon, enabled) = state(|s| (s.icon, !s.hook.is_null()));
        tray(hwnd, icon, enabled, NIM_ADD);
        return 0;
    }
    match msg {
        WM_COMMAND => on_command(hwnd, w & 0xffff),
        WM_HOTKEY => stop(),
        TRAY => match l as u32 {
            WM_LBUTTONDBLCLK => show(hwnd),
            WM_RBUTTONUP | WM_CONTEXTMENU => tray_menu(hwnd),
            _ => (),
        },
        FAILURE => {
            stop();
            show(hwnd);
            notice(
                "キー入力の置き換えに失敗したため停止しました。\r\n送信されたかどうかをDiscordで確認してください。",
            );
        }
        WM_SIZE if !state(|s| s.status.is_null()) => layout(hwnd),
        WM_DPICHANGED => unsafe {
            let r = &*(l as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        },
        WM_DESTROY => {
            stop();
            let (icon, font) = state(|s| (s.icon, s.font));
            tray(hwnd, icon, false, NIM_DELETE);
            unsafe {
                DeleteObject(font);
                PostQuitMessage(0);
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    0
}

pub fn run() {
    unsafe {
        let _mutex = CreateMutexW(null(), 0, wide("Local\\EnterGuard").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            MessageBoxW(
                null_mut(),
                wide("すでに起動しています。通知領域を確認してください。").as_ptr(),
                wide("EnterGuard").as_ptr(),
                MB_OK,
            );
            return;
        }
        let instance = GetModuleHandleW(null());
        let icon = LoadIconW(instance, std::ptr::without_provenance(1));
        let class_name = wide("EnterGuard");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            lpszClassName: class_name.as_ptr(),
            ..zeroed()
        });
        let title = format!("EnterGuard {}", env!("CARGO_PKG_VERSION"));
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide(&title).as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            620,
            520,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        let create = |class: &str, label: &str, style: u32, id: usize| {
            CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                1,
                1,
                hwnd,
                id as HMENU,
                instance,
                null(),
            )
        };
        let button = |label: &str, id| create("BUTTON", label, WS_TABSTOP, id);
        let status = create("STATIC", "", SS_LEFT, 0);
        let help = create(
            "EDIT",
            HELP,
            (ES_MULTILINE | ES_READONLY) as u32 | WS_VSCROLL,
            0,
        );
        let buttons = [
            button("", TOGGLE),
            button("通知領域にしまう", HIDE),
            button("終了する", EXIT),
        ];
        state(|s| {
            s.hwnd = hwnd;
            s.status = status;
            s.help = help;
            s.buttons = buttons;
            s.icon = icon;
            s.taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        });
        tray(hwnd, icon, false, NIM_ADD);
        if RegisterHotKey(hwnd, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_F10 as u32) == 0 {
            notice("Ctrl+Alt+F10を登録できませんでした。停止は画面か通知領域から行ってください。");
        }
        layout(hwnd);
        refresh();
        ShowWindow(hwnd, SW_SHOW);
        let mut message = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}
