//! Windows PnP presence notifications for the programmer WinUSB interface.
//!
//! Primary signal is `WM_DEVICECHANGE` via `RegisterDeviceNotification`.  A
//! short presence re-check in the same thread covers hosts where message-only
//! windows drop broadcasts, so unplug/replug still settles within ~300 ms.

use super::winusb::programmer_present;
use std::{
    mem::{size_of, zeroed},
    sync::mpsc,
    thread,
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceEvent {
    Arrived,
    Removed,
}

/// Spawn a background watcher that reports programmer arrival and removal.
pub fn spawn_presence_watcher<F>(mut on_event: F)
where
    F: FnMut(PresenceEvent) + Send + 'static,
{
    thread::Builder::new()
        .name("qkflash-hotplug".into())
        .spawn(move || {
            if let Err(error) = run_presence_loop(&mut on_event) {
                eprintln!("qkflash hotplug watcher stopped: {error}");
            }
        })
        .ok();
}

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA,
        GetWindowLongPtrW, MsgWaitForMultipleObjects, PeekMessageW, PostQuitMessage,
        RegisterClassExW, RegisterDeviceNotificationW, SW_HIDE, SetWindowLongPtrW, ShowWindow,
        TranslateMessage, UnregisterClassW, UnregisterDeviceNotification, CS_HREDRAW, CS_VREDRAW,
        DEVICE_NOTIFY_ALL_INTERFACE_CLASSES, DEVICE_NOTIFY_WINDOW_HANDLE, MSG, PM_REMOVE,
        QS_ALLINPUT, WM_CREATE, WM_DESTROY, WM_DEVICECHANGE, WM_QUIT, WNDCLASSEXW,
    },
};

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const DBT_DEVTYP_DEVICEINTERFACE: u32 = 0x0000_0005;
const PRESENCE_POLL_MS: u32 = 300;

#[repr(C)]
struct DevBroadcastDeviceInterface {
    size: u32,
    device_type: u32,
    reserved: u32,
    classguid: windows_sys::core::GUID,
    name: [u16; 1],
}

struct WatcherState {
    tx: mpsc::Sender<()>,
    notifications: Vec<*mut c_void>,
}

fn run_presence_loop(on_event: &mut dyn FnMut(PresenceEvent)) -> Result<(), String> {
    let (tx, rx) = mpsc::channel::<()>();
    let class_storage = format!("QKFlashHotplug_{}\0", std::process::id());
    let class_name: Vec<u16> = class_storage.encode_utf16().collect();
    let window_name: Vec<u16> = "QKFlash Hotplug\0".encode_utf16().collect();
    let module = unsafe { GetModuleHandleW(null()) };
    if module.is_null() {
        return Err("GetModuleHandleW failed".into());
    }

    let class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: module,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: null_mut(),
    };
    if unsafe { RegisterClassExW(&class) } == 0 {
        return Err("RegisterClassExW failed".into());
    }

    let state = Box::new(WatcherState {
        tx,
        notifications: Vec::new(),
    });
    /* Top-level hidden tool window: more reliable for WM_DEVICECHANGE than
     * HWND_MESSAGE on some Windows builds. */
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            window_name.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            Box::into_raw(state) as *mut c_void,
        )
    };
    if hwnd.is_null() {
        unsafe {
            UnregisterClassW(class_name.as_ptr(), module);
        }
        return Err("CreateWindowExW failed".into());
    }
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }

    let mut last_present = programmer_present();
    let mut message = unsafe { zeroed::<MSG>() };
    loop {
        while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if message.message == WM_QUIT {
                unsafe {
                    UnregisterClassW(class_name.as_ptr(), module);
                }
                return Ok(());
            }
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }

        let pnp_signaled = rx.try_recv().is_ok();
        /* Drain coalesced wakeups. */
        while rx.try_recv().is_ok() {}

        let present = programmer_present();
        if present != last_present {
            last_present = present;
            on_event(if present {
                PresenceEvent::Arrived
            } else {
                PresenceEvent::Removed
            });
        } else if pnp_signaled {
            /* PnP fired but SetupDi still shows the previous state; retry soon. */
            thread::sleep(Duration::from_millis(50));
            let present = programmer_present();
            if present != last_present {
                last_present = present;
                on_event(if present {
                    PresenceEvent::Arrived
                } else {
                    PresenceEvent::Removed
                });
            }
        }

        unsafe {
            MsgWaitForMultipleObjects(0, null(), 0, PRESENCE_POLL_MS, QS_ALLINPUT);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let create = lparam as *const CREATESTRUCTW;
            if create.is_null() {
                return -1;
            }
            let state = unsafe { (*create).lpCreateParams as *mut WatcherState };
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);
            }
            if !register_notifications(hwnd, state) {
                eprintln!(
                    "qkflash hotplug: RegisterDeviceNotification failed; using presence poll only"
                );
            }
            0
        }
        WM_DEVICECHANGE => {
            let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WatcherState };
            if !state.is_null() {
                let _ = unsafe { (*state).tx.send(()) };
            }
            TRUE_LRESULT
        }
        WM_DESTROY => {
            let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WatcherState };
            if !state_ptr.is_null() {
                let state = unsafe { Box::from_raw(state_ptr) };
                for handle in state.notifications {
                    if !handle.is_null() {
                        unsafe {
                            UnregisterDeviceNotification(handle);
                        }
                    }
                }
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
            }
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

const TRUE_LRESULT: LRESULT = 1;

fn register_notifications(hwnd: HWND, state: *mut WatcherState) -> bool {
    if state.is_null() {
        return false;
    }
    /* Subscribe to every device-interface change, then filter with
     * programmer_present().  Per-GUID registration is easy to miss when the
     * running firmware still exposes a legacy interface GUID. */
    let mut filter = DevBroadcastDeviceInterface {
        size: size_of::<DevBroadcastDeviceInterface>() as u32,
        device_type: DBT_DEVTYP_DEVICEINTERFACE,
        reserved: 0,
        classguid: windows_sys::core::GUID {
            data1: 0,
            data2: 0,
            data3: 0,
            data4: [0; 8],
        },
        name: [0],
    };
    let handle = unsafe {
        RegisterDeviceNotificationW(
            hwnd as *mut c_void,
            &mut filter as *mut _ as *mut c_void,
            DEVICE_NOTIFY_WINDOW_HANDLE | DEVICE_NOTIFY_ALL_INTERFACE_CLASSES,
        )
    };
    if handle.is_null() {
        return false;
    }
    unsafe {
        (*state).notifications.push(handle);
    }
    true
}
