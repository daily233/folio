//! Keep IME-owned keys out of GPUI actions, including before the first preedit.
use super::*;
use gpui_component::{WindowExt, input};

pub fn marked(w: &mut Window, cx: &mut App) -> bool {
    w.focused_input(cx)
        .is_some_and(|f| f.update(cx, |i, cx| i.marked_text_range(w, cx).is_some()))
}
pub fn owns(key: &str, composing: bool) -> bool {
    composing
        && matches!(
            key,
            "backspace" | "delete" | "enter" | "escape" | "up" | "down" | "tab" | "left" | "right"
        )
}
pub fn guard(mut root: Div, cx: &Context<Studio>) -> Div {
    macro_rules! protect {
        ($($action:ident),*) => {
            $(
                root = root.capture_action(cx.listener(|_, _: &input::$action, w, cx| {
                    if marked(w, cx) {
                        cx.stop_propagation();
                    }
                }));
            )*
        };
    }
    protect!(
        Backspace,
        Delete,
        DeleteToPreviousWordStart,
        DeleteToBeginningOfLine,
        Enter,
        Escape,
        MoveUp,
        MoveDown,
        MoveLeft,
        MoveRight,
        IndentInline,
        OutdentInline
    );
    root
}
#[cfg(any(windows, test))]
fn native_key(vk: usize, composing: bool) -> bool {
    // VK_PROCESSKEY belongs to the IME even before GCS_COMPSTR arrives.
    vk == 0xe5 || composing && matches!(vk, 8 | 9 | 13 | 27 | 0x25..=0x28 | 0x2e)
}
#[cfg(windows)]
pub fn install(w: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::WindowsAndMessaging::*,
    };
    type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;
    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(hwnd: HWND, proc: Proc, id: usize, data: usize) -> i32;
        fn RemoveWindowSubclass(hwnd: HWND, proc: Proc, id: usize) -> i32;
        fn DefSubclassProc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    }
    unsafe extern "system" fn filter(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        data: usize,
    ) -> LRESULT {
        // The subclass stores only a per-HWND flag, never a Rust pointer. Forward all
        // composition messages to GPUI for preedit, selection and commit processing.
        unsafe {
            match msg {
                WM_IME_STARTCOMPOSITION => {
                    SetWindowSubclass(hwnd, filter, id, 1);
                }
                WM_IME_ENDCOMPOSITION | WM_KILLFOCUS => {
                    SetWindowSubclass(hwnd, filter, id, 0);
                }
                WM_NCDESTROY => {
                    RemoveWindowSubclass(hwnd, filter, id);
                }
                WM_KEYDOWN if native_key(wp.0, data != 0) => {
                    // GPUI translates WM_KEYDOWN itself. Do that exactly once with the original VK.
                    let _ = TranslateMessage(&MSG {
                        hwnd,
                        message: msg,
                        wParam: wp,
                        lParam: lp,
                        ..Default::default()
                    });
                    return LRESULT(0);
                }
                _ => {}
            }
            DefSubclassProc(hwnd, msg, wp, lp)
        }
    }
    if let Ok(h) = HasWindowHandle::window_handle(w)
        && let RawWindowHandle::Win32(raw) = h.as_raw()
    {
        // Installed on the owning UI thread, removed on WM_NCDESTROY.
        if unsafe { SetWindowSubclass(HWND(raw.hwnd.get() as *mut _), filter, 1, 0) } == 0 {
            eprintln!("未能安装 Windows 输入法按键保护")
        }
    }
}
#[core::prelude::v1::test]
fn process_key_before_first_mark() {
    assert!(native_key(0xe5, false));
    for k in [8, 9, 13, 27, 0x26, 0x28] {
        assert!(native_key(k, true));
        assert!(!native_key(k, false))
    }
}
