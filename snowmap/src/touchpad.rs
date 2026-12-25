//! Tells a pinch on a Windows touchpad from a two-finger scroll.
//!
//! Windows reports a pinch as a mouse wheel message marked as if Ctrl were held, although no key
//! is. The window library drops that mark, so this looks at the messages as they arrive.
use std::sync::atomic::{AtomicU64, Ordering};
use std::{sync::LazyLock, time::Instant};

static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);
static LAST_PINCH: AtomicU64 = AtomicU64::new(0); // milliseconds since BEGAN, 0 for never

pub fn pinching() -> bool {
    let last = LAST_PINCH.load(Ordering::Relaxed);
    last > 0 && BEGAN.elapsed().as_millis() as u64 - last < 150
}

/// Must run on the thread that owns the window.
#[cfg(windows)]
pub fn watch() {
    use windows_sys::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{CallNextHookEx, MSG, SetWindowsHookExW, WH_GETMESSAGE, WM_MOUSEWHEEL},
    };
    const CTRL_MARK: usize = 0x0008;

    unsafe extern "system" fn look(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            // SAFETY: for this kind of hook, Windows passes a valid MSG here.
            let message = unsafe { &*(lparam as *const MSG) };
            if message.message == WM_MOUSEWHEEL && message.wParam & CTRL_MARK != 0 {
                LAST_PINCH.store((BEGAN.elapsed().as_millis() as u64).max(1), Ordering::Relaxed);
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }
    LazyLock::force(&BEGAN);
    // SAFETY: the hook only watches this thread, and its function lives as long as the app.
    unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(look), std::ptr::null_mut(), GetCurrentThreadId()) };
}

#[cfg(not(windows))]
pub fn watch() {}
