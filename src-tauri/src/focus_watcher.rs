use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ForegroundTarget {
    Tarkov,
    SelfApp,
    Other,
}

#[cfg(target_os = "windows")]
mod win {
    use super::ForegroundTarget;
    use std::ffi::c_void;

    type Hwnd = *mut c_void;
    type Handle = *mut c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> Hwnd;
        fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
        fn GetWindowTextW(hwnd: Hwnd, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetClassNameW(hwnd: Hwnd, lp_class_name: *mut u16, n_max_count: i32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> Handle;
        fn QueryFullProcessImageNameW(
            h_process: Handle,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
        fn CloseHandle(h_object: Handle) -> i32;
    }

    fn process_is_tarkov(pid: u32) -> Option<bool> {
        if pid == 0 {
            return Some(false);
        }
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }

        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) };
        unsafe {
            CloseHandle(handle);
        }

        if ok == 0 || len == 0 {
            return None;
        }

        let path = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
        let exe_name = path.rsplit(['\\', '/']).next().unwrap_or("");
        Some(exe_name == "escapefromtarkov.exe")
    }

    fn hwnd_title_and_class(hwnd: Hwnd) -> (String, String) {
        let mut title_buf = [0u16; 256];
        let t_len =
            unsafe { GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) };
        let title = if t_len > 0 {
            String::from_utf16_lossy(&title_buf[..t_len as usize]).to_ascii_lowercase()
        } else {
            String::new()
        };

        let mut class_buf = [0u16; 128];
        let c_len =
            unsafe { GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32) };
        let class_name = if c_len > 0 {
            String::from_utf16_lossy(&class_buf[..c_len as usize]).to_ascii_lowercase()
        } else {
            String::new()
        };

        (title, class_name)
    }

    pub fn foreground_target() -> ForegroundTarget {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return ForegroundTarget::Other;
        }

        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }

        let self_pid = unsafe { GetCurrentProcessId() };
        if pid != 0 && pid == self_pid {
            return ForegroundTarget::SelfApp;
        }

        if let Some(is_eft) = process_is_tarkov(pid) {
            return if is_eft {
                ForegroundTarget::Tarkov
            } else {
                ForegroundTarget::Other
            };
        }

        let (title, class_name) = hwnd_title_and_class(hwnd);
        if class_name == "unitywndclass"
            && (title == "escapefromtarkov" || title == "escape from tarkov")
        {
            ForegroundTarget::Tarkov
        } else {
            ForegroundTarget::Other
        }
    }
}

#[cfg(target_os = "windows")]
pub fn spawn_focus_watcher(app: AppHandle, click_through: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut prev_target = win::foreground_target();

        loop {
            std::thread::sleep(Duration::from_millis(250));

            let cur = win::foreground_target();
            match cur {
                ForegroundTarget::Tarkov if prev_target != ForegroundTarget::Tarkov => {
                    if !click_through.swap(true, Ordering::Relaxed)
                        && let Some(window) = app.get_webview_window("main")
                    {
                        let _ = window.set_ignore_cursor_events(true);
                        let _ = window.emit("overlay-click-through", true);
                    }
                }
                ForegroundTarget::SelfApp if prev_target != ForegroundTarget::SelfApp => {
                    if click_through.swap(false, Ordering::Relaxed)
                        && let Some(window) = app.get_webview_window("main")
                    {
                        let _ = window.set_ignore_cursor_events(false);
                        let _ = window.emit("overlay-click-through", false);
                    }
                }
                _ => {}
            }
            prev_target = cur;
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn spawn_focus_watcher(_app: AppHandle, _click_through: Arc<AtomicBool>) {}