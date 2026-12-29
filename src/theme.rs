//! The Windows "system" theme (taskbar text and icons), switched while a dark or light app is on
//! show and always put back. The user's own choice is parked in HKCU\Software\Undertone so that a
//! crash cannot lose it.

use crate::wide;
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const OURS: &str = r"Software\Undertone";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn read(key: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD,
            null_mut(), &mut v as *mut _ as _, &mut n)
    };
    (r == 0).then_some(v)
}

fn write(key: &str, name: &str, v: u32) {
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), REG_DWORD,
            &v as *const _ as _, 4);
    }
}

fn delete(key: &str, name: &str) {
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr()) };
}

pub fn is_light() -> bool {
    read(PERSONALIZE, "SystemUsesLightTheme").unwrap_or(1) != 0
}

/// Switch the taskbar theme, remembering what the user had.
pub fn set(light: bool) {
    if is_light() == light {
        return;
    }
    if read(OURS, "OriginalTheme").is_none() {
        write(OURS, "OriginalTheme", is_light() as u32);
    }
    apply(light);
    std::thread::spawn(notify);
}

pub fn is_borrowed() -> bool {
    read(OURS, "OriginalTheme").is_some()
}

/// Same as `restore`, without making the caller wait for every window to hear about it.
pub fn restore_in_background() {
    std::thread::spawn(restore);
}

/// Put the user's own theme back.
pub fn restore() {
    if let Some(v) = read(OURS, "OriginalTheme") {
        if is_light() != (v != 0) {
            apply(v != 0);
            notify();
        }
        delete(OURS, "OriginalTheme");
    }
}

fn apply(light: bool) {
    write(PERSONALIZE, "SystemUsesLightTheme", light as u32);
}

fn notify() {
    let what = wide("ImmersiveColorSet");
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, what.as_ptr() as isize,
            SMTO_ABORTIFHUNG, 200, null_mut());
    }
}

pub fn autostart() -> bool {
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("Undertone").as_ptr(),
            RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0
    }
}

pub fn set_autostart(on: bool) {
    if !on {
        return delete(RUN, "Undertone");
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let v = wide(&format!("\"{}\"", exe.display()));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("Undertone").as_ptr(), REG_SZ,
            v.as_ptr() as _, (v.len() * 2) as u32);
    }
}
