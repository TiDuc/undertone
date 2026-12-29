//! What is on screen: where the taskbar is, which windows sit on it, and their color.

use crate::color::{dominant, Rgb};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ROWS: i32 = 8;

pub struct Scene {
    pub tray: RECT,
    /// Taskbar is on screen (an auto-hidden one leaves a 2px sliver behind).
    pub raised: bool,
    /// A full-screen app is covering the taskbar.
    pub fullscreen: bool,
    /// Per screen column: Some(true) app pixel, Some(false) app hidden under a popup, None desktop.
    columns: Vec<Option<bool>>,
    strip_top: i32,
}

struct Win {
    hwnd: HWND,
    rect: RECT,
    app: bool,
    desktop: bool,
    zoomed: bool,
}

unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
    let out = &mut *(out as *mut Vec<Win>);
    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as _, 4);
    if cloaked != 0 {
        return 1;
    }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TRANSPARENT != 0 {
        return 1; // click-through overlays, our own backdrop included
    }
    let mut rect: RECT = std::mem::zeroed();
    if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut rect as *mut _ as _, 16) != 0 {
        GetWindowRect(hwnd, &mut rect);
    }
    let mut class = [0u16; 32];
    let n = GetClassNameW(hwnd, class.as_mut_ptr(), 32) as usize;
    let class = String::from_utf16_lossy(&class[..n]);
    let desktop = class == "Progman" || class == "WorkerW";
    let app = ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) == 0 && !desktop;
    out.push(Win { hwnd, rect, app, desktop, zoomed: IsZoomed(hwnd) != 0 });
    1
}

impl Scene {
    pub fn read(tray_hwnd: HWND) -> Option<Scene> {
        unsafe {
            let mut tray: RECT = std::mem::zeroed();
            if GetWindowRect(tray_hwnd, &mut tray) == 0 {
                return None;
            }
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(tray_hwnd, MONITOR_DEFAULTTOPRIMARY), &mut mi);
            let screen = mi.rcMonitor;
            let height = tray.bottom - tray.top;
            let width = screen.right - screen.left;
            let shown_top = screen.bottom - height;

            let mut wins: Vec<Win> = Vec::with_capacity(32);
            EnumWindows(Some(collect), &mut wins as *mut _ as LPARAM); // front to back

            let covers = |w: &Win| {
                w.app && w.rect.left <= screen.left && w.rect.right >= screen.right
                    && w.rect.top <= screen.top && w.rect.bottom >= screen.bottom
            };
            let tray_z = wins.iter().position(|w| w.hwnd == tray_hwnd).unwrap_or(0);
            let front_app = wins.iter().find(|w| w.app && w.hwnd != tray_hwnd);
            let fullscreen = wins[..tray_z.min(wins.len())].iter().any(covers)
                || front_app.is_some_and(|w| covers(w) && !w.zoomed);

            // Who owns each column of the strip just above the taskbar?
            let y = shown_top - ROWS / 2;
            let mut columns = vec![None; width.max(0) as usize];
            for (i, col) in columns.iter_mut().enumerate() {
                let x = screen.left + i as i32;
                let mut under_popup = false;
                for w in &wins {
                    let r = &w.rect;
                    if w.hwnd == tray_hwnd || x < r.left || x >= r.right || y < r.top || y >= r.bottom {
                        continue;
                    }
                    if w.desktop {
                        break; // "Show desktop" lifts it above windows that are still open
                    }
                    if w.app && r.bottom >= shown_top - 1 {
                        *col = Some(!under_popup);
                        break;
                    }
                    // Popups hide the app; screen-wide helper overlays are see-through.
                    if (r.right - r.left) * 10 < width * 9 {
                        under_popup = true;
                    }
                }
            }
            Some(Scene {
                tray,
                raised: tray.top < screen.bottom - height / 8,
                fullscreen,
                columns,
                strip_top: shown_top - ROWS,
            })
        }
    }

    /// Do app windows fill the whole edge above the taskbar?
    pub fn covered(&self) -> bool {
        let bare = self.columns.iter().filter(|c| c.is_none()).count();
        !self.columns.is_empty() && bare * 50 <= self.columns.len()
    }

    /// The color of the apps along the taskbar's top edge.
    pub fn sample(&self) -> Option<Rgb> {
        let w = self.columns.len() as i32;
        let mut buf = vec![0u32; (w * ROWS) as usize];
        unsafe {
            let screen = GetDC(null_mut());
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w, ROWS);
            let old = SelectObject(mem, bmp as _);
            let ok = BitBlt(mem, 0, 0, w, ROWS, screen, self.tray.left, self.strip_top, SRCCOPY);
            SelectObject(mem, old);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -ROWS;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let lines = GetDIBits(mem, bmp, 0, ROWS as u32, buf.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
            DeleteObject(bmp as _);
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            if ok == 0 || lines == 0 {
                return None;
            }
        }
        let px: Vec<Rgb> = buf
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 2 == 0 && self.columns[i % w as usize] == Some(true))
            .map(|(_, p)| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect();
        // Mostly hidden behind a popup: better to keep the last color than to guess.
        if px.len() * 10 < buf.len() / 2 { None } else { dominant(&px) }
    }
}
