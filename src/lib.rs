//! Persistent Cars, a ViceHook plugin (`.asi`) for GTA VI 1.0.2.1: the cars you keep come back every time you load
//! in, parked at your safehouse with their mods, and an F2 menu shows where each one is.
//!
//! ViceHook (MIT) loads this as a plugin and runs [`script_main`] on its script fiber once a frame. Its exports are
//! looked up at load (`vh.rs`).

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

mod catalog;
mod draw;
mod keys;
mod mods;
mod vh;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleFileNameW};
use windows_sys::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};

static MODULE: AtomicIsize = AtomicIsize::new(0);
static ONE: AtomicIsize = AtomicIsize::new(0);
static REGISTERED: AtomicBool = AtomicBool::new(false);

/// The plugin's name: its log, its data folder beside it, its one-copy mutex.
pub(crate) const NAME: &str = "PersistentCars";

/// Where the plugin keeps its files (`<mods>/PersistentCars`).
pub(crate) fn data_dir() -> PathBuf {
    plugin_dir().join(NAME)
}

/// The folder this plugin was put in (ViceHook answers with the mods folder for its copies).
pub(crate) fn plugin_dir() -> PathBuf {
    let mut buf = [0u16; 520];
    // SAFETY: our own module and buffer.
    let n = unsafe { GetModuleFileNameW(MODULE.load(Ordering::Relaxed) as HMODULE, buf.as_mut_ptr(), buf.len() as u32) };
    let path = PathBuf::from(String::from_utf16_lossy(&buf[..n as usize]));
    path.parent().map(PathBuf::from).unwrap_or_default()
}

fn log_to_file() {
    let file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(plugin_dir().join(format!("{NAME}.log")));
    if let Ok(file) = file {
        let _ = tracing_subscriber::fmt().with_ansi(false).with_writer(Mutex::new(file)).try_init();
    }
}

/// Only one copy of the plugin in this process registers.
fn first_copy() -> bool {
    // SAFETY: a plain query.
    let name: Vec<u16> = format!("Local\\{NAME}-{}", unsafe { GetCurrentProcessId() }).encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated name; the handle is kept until the copy is unloaded.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    // SAFETY: right after the call.
    let other = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if handle.is_null() {
        return false;
    }
    if other {
        // SAFETY: our handle.
        unsafe { CloseHandle(handle) };
        return false;
    }
    ONE.store(handle as isize, Ordering::Relaxed);
    true
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HMODULE, reason: u32, _: *mut core::ffi::c_void) -> i32 {
    match reason {
        DLL_PROCESS_ATTACH => {
            MODULE.store(module as isize, Ordering::Relaxed);
            // SAFETY: our own module.
            unsafe { DisableThreadLibraryCalls(module) };
            // Loaded by a layer before ViceHook (a runner's own mods loader): this copy stays idle.
            let Some(hook) = vh::bind() else { return 1 };
            if !first_copy() {
                return 1;
            }
            log_to_file();
            tracing::info!(version = env!("CARGO_PKG_VERSION"), dir = %plugin_dir().display(), hook = format_args!("{:#08x}", (hook.version)()), "persistent cars: loaded");
            (hook.keyboard_register)(on_key);
            if let Some(register) = hook.unload_register {
                register(module, on_unload);
            }
            (hook.script_register)(module, script_main);
            REGISTERED.store(true, Ordering::Relaxed);
        }
        DLL_PROCESS_DETACH => {
            mods::unhook();
            if REGISTERED.swap(false, Ordering::Relaxed)
                && let Some(hook) = vh::get()
            {
                (hook.keyboard_unregister)(on_key);
                (hook.script_unregister)(module);
            }
            let one = ONE.swap(0, Ordering::Relaxed);
            if one != 0 {
                // SAFETY: our mutex.
                unsafe { CloseHandle(one as HANDLE) };
            }
        }
        _ => {}
    }
    1
}

/// Before a reload unloads us (ViceHook 0.10.0+): our one hook comes off first.
extern "C" fn on_unload() {
    mods::unhook();
}

static HELD: Mutex<[bool; 256]> = Mutex::new([false; 256]);

extern "C" fn on_key(key: u32, _repeats: u16, _scan: u8, _ext: i32, _alt: i32, _was: i32, up: i32) {
    if let Ok(mut held) = HELD.lock()
        && let Some(k) = held.get_mut(key as usize)
    {
        *k = up == 0;
    }
}

/// Whether key `vk` is held, as ViceHook reports it.
pub(crate) fn key_held(vk: usize) -> bool {
    HELD.lock().unwrap_or_else(|e| e.into_inner()).get(vk).copied().unwrap_or(false)
}

extern "C" fn script_main() {
    let Some(hook) = vh::get() else { return };
    let base = (hook.game_base)() as usize;
    // SAFETY: ViceHook's answer: the game's mapped image.
    let ready = std::panic::catch_unwind(|| unsafe { mods::start(base) }).unwrap_or(false);
    (hook.log)(c"Persistent Cars: started (PersistentCars.log has the details)".as_ptr());
    let mut art = draw::Art::load();
    loop {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if ready {
                mods::tick();
            }
            let menu = mods::car_menu();
            if let Some(view) = &menu {
                (hook.block_input)(vh::BLOCK_KEYBOARD | vh::BLOCK_PAD_NAV);
                draw::cars_menu(hook, &mut art, view);
            } else {
                draw::cars_banner(hook, &mut art, mods::shown_since());
            }
            if let Some(words) = mods::notice() {
                draw::cars_notice(hook, &mut art, &words, menu.is_some());
            }
        }));
        (hook.wait)(0);
    }
}
