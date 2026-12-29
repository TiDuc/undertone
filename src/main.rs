#![windows_subsystem = "windows"]
//! Undertone: a colored strip that sits right behind a transparent taskbar and takes the color of
//! whatever app is above it. Nothing is injected into Explorer.

mod color;
mod scene;
mod theme;

use color::{distance, mix, wants_light, Rgb};
use scene::Scene;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

const WM_SYNC: u32 = WM_APP + 1;
const WM_TRAYICON: u32 = WM_APP + 2;
const FADE: Duration = Duration::from_millis(160);
const THEME_SETTLE: Duration = Duration::from_millis(350);

struct App {
    hwnd: HWND,
    tray: HWND,
    hook: HWINEVENTHOOK,
    paused: bool,
    log: bool,
    shown: bool,
    placed: (i32, i32, i32, i32),
    from: Rgb,
    now: Rgb,
    goal: Rgb,
    fade_start: Instant,
    /// A new color has to be seen twice before we follow it.
    candidate: Option<Rgb>,
    known: bool,
    last_sample: Instant,
    theme_since: Option<Instant>,
    period: u32,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        if let Ok(mut a) = a.try_borrow_mut() {
            if let Some(a) = a.as_mut() {
                f(a)
            }
        }
    });
}

impl App {
    fn find_tray(&mut self) {
        unsafe {
            if !self.tray.is_null() && IsWindow(self.tray) != 0 {
                return;
            }
            // First run, or Explorer restarted.
            self.tray = FindWindowW(w!("Shell_TrayWnd"), null());
            if !self.hook.is_null() {
                UnhookWinEvent(self.hook);
                self.hook = null_mut();
            }
            if !self.tray.is_null() {
                let mut pid = 0;
                let tid = GetWindowThreadProcessId(self.tray, &mut pid);
                self.hook = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE,
                    null_mut(), Some(on_event), pid, tid, WINEVENT_OUTOFCONTEXT);
            }
        }
    }

    fn sync(&mut self) {
        self.find_tray();
        let scene = if self.paused || self.tray.is_null() { None } else { Scene::read(self.tray) };
        let Some(scene) = scene else {
            self.hide();
            return self.set_period(500);
        };
        let active = scene.covered() && !scene.fullscreen;
        if active {
            // While auto-hidden, look only now and then so the color is right when it slides up.
            // A color seen once is confirmed quickly.
            let every = if !scene.raised { 900 } else if self.candidate.is_some() { 25 } else { 90 };
            if !self.known || self.last_sample.elapsed() >= Duration::from_millis(every) {
                self.last_sample = Instant::now();
                if let Some(c) = scene.sample() {
                    self.follow(c);
                }
            }
            self.settle_theme();
        } else {
            self.known = false;
            self.candidate = None;
            // Give the user's theme back on the desktop, but not in the gap between two windows.
            if scene.fullscreen || !theme::is_borrowed() {
                self.theme_since = None;
            } else if self.theme_since.get_or_insert_with(Instant::now).elapsed() >= THEME_SETTLE {
                self.theme_since = None;
                self.log("theme restored");
                theme::restore_in_background();
            }
        }

        if active && self.known && scene.raised {
            self.fade();
            self.place(&scene.tray);
        } else {
            self.now = self.goal;
            self.from = self.goal;
            self.hide();
        }
        let fading = self.shown && self.now != self.goal;
        let confirming = scene.raised && self.candidate.is_some();
        self.set_period(if fading { 15 } else if confirming { 30 } else if scene.raised { 100 } else { 300 });
    }

    fn follow(&mut self, c: Rgb) {
        if !self.known {
            self.known = true;
            (self.from, self.now, self.goal) = (c, c, c);
            self.log(&format!("start {c:?}"));
            return;
        }
        if distance(c, self.goal) <= 1 {
            self.candidate = None;
            return;
        }
        if self.candidate.is_some_and(|k| distance(k, c) <= 12) {
            self.candidate = None;
            self.from = self.now;
            self.goal = c;
            self.fade_start = Instant::now();
            self.log(&format!("follow {c:?}"));
        } else {
            self.candidate = Some(c);
        }
    }

    fn settle_theme(&mut self) {
        if !self.known {
            return;
        }
        let current = theme::is_light();
        let want = wants_light(self.goal, current);
        if want == current {
            self.theme_since = None;
        } else if self.theme_since.get_or_insert_with(Instant::now).elapsed() >= THEME_SETTLE {
            self.theme_since = None;
            self.log(&format!("theme light={want}"));
            theme::set(want);
        }
    }

    fn fade(&mut self) {
        let t = self.fade_start.elapsed().as_secs_f32() / FADE.as_secs_f32();
        let c = if t >= 1.0 { self.goal } else { mix(self.from, self.goal, t) };
        if c != self.now || !self.shown {
            self.now = c;
            self.paint();
        }
    }

    fn paint(&self) {
        unsafe {
            let dc = GetDC(self.hwnd);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(self.hwnd, &mut r);
            let [red, g, b] = self.now.map(|v| v as u32);
            let brush = CreateSolidBrush(red | g << 8 | b << 16);
            FillRect(dc, &r, brush);
            DeleteObject(brush as _);
            ReleaseDC(self.hwnd, dc);
        }
    }

    fn place(&mut self, r: &RECT) {
        unsafe {
            let at = (r.left, r.top, r.right - r.left, r.bottom - r.top);
            let below_tray = GetWindow(self.tray, GW_HWNDNEXT) == self.hwnd;
            if self.shown && self.placed == at && below_tray {
                return;
            }
            SetWindowPos(self.hwnd, self.tray, at.0, at.1, at.2, at.3, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if !self.shown || self.placed != at {
                self.paint();
            }
            self.placed = at;
            self.shown = true;
        }
    }

    fn hide(&mut self) {
        if self.shown {
            self.shown = false;
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    fn set_period(&mut self, ms: u32) {
        if self.period != ms {
            self.period = ms;
            unsafe { SetTimer(self.hwnd, 1, ms, None) };
        }
    }

    fn log(&self, s: &str) {
        if self.log {
            eprintln!("{s}");
        }
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    with_app(|a| {
        if event == EVENT_SYSTEM_FOREGROUND || hwnd == a.tray {
            PostMessageW(a.hwnd, WM_SYNC, 0, 0);
        }
    });
}

unsafe fn menu(hwnd: HWND) {
    let mut paused = false;
    with_app(|a| paused = a.paused);
    let check = |on: bool| if on { MF_CHECKED } else { 0 };
    let m = CreatePopupMenu();
    AppendMenuW(m, check(paused), 1, w!("Pause"));
    AppendMenuW(m, check(theme::autostart()), 2, w!("Start with Windows"));
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, 0, 3, w!("Quit"));
    let mut p: POINT = std::mem::zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let pick = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
    DestroyMenu(m);
    match pick {
        1 => {
            with_app(|a| {
                a.paused = !a.paused;
                a.known = false;
            });
            if !paused {
                theme::restore();
            }
            PostMessageW(hwnd, WM_SYNC, 0, 0);
        }
        2 => theme::set_autostart(!theme::autostart()),
        3 => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

/// Our icon at the exact size the tray uses, so Windows does not have to scale it.
unsafe fn icon() -> HICON {
    let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
    LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) as _
}

unsafe fn notify_icon(hwnd: HWND, op: u32) {
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAYICON;
    if op == NIM_ADD {
        d.hIcon = icon();
    }
    for (i, c) in "Undertone".encode_utf16().enumerate() {
        d.szTip[i] = c;
    }
    Shell_NotifyIconW(op, &d);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER | WM_SYNC => with_app(|a| a.sync()),
        WM_TRAYICON if matches!(lp as u32, WM_RBUTTONUP | WM_LBUTTONUP) => menu(hwnd),
        WM_ENDSESSION if wp != 0 => theme::restore(),
        WM_DESTROY => {
            notify_icon(hwnd, NIM_DELETE);
            theme::restore();
            PostQuitMessage(0);
        }
        _ if msg != 0 && msg == RegisterWindowMessageW(w!("TaskbarCreated")) => notify_icon(hwnd, NIM_ADD),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if has("--quit") {
            let h = FindWindowW(w!("UndertoneBackdrop"), null());
            if !h.is_null() {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            return;
        }
        if has("--autostart") {
            theme::set_autostart(true);
        }
        CreateMutexW(null(), 1, w!("Local\\Undertone"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        theme::restore(); // left over from a crash

        let inst = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = inst;
        wc.lpszClassName = w!("UndertoneBackdrop");
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            wc.lpszClassName, w!("Undertone"), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), inst, null());
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        notify_icon(hwnd, NIM_ADD);

        let t = Instant::now();
        let app = App {
            hwnd, tray: null_mut(), hook: null_mut(), paused: false, log: has("--log"), shown: false,
            placed: (0, 0, 0, 0), from: [0; 3], now: [0; 3], goal: [0; 3], fade_start: t, candidate: None,
            known: false, last_sample: t, theme_since: None, period: 0,
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(on_event), 0, 0,
            WINEVENT_OUTOFCONTEXT);
        with_app(|a| a.sync());

        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    }
}
