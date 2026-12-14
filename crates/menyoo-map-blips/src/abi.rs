//! Menyoo 4.1 ships a 33-function v5 table. The v6 SDK's safe methods take
//! references to the full 35-function struct and init normally reports v6.
//! Pad the older table locally and report the host ABI to the loader.
use menyoo_plugin_sdk::{
    __private, MENYOO_PLUGIN_API_V5_SIZE, MenyooPluginApi as Api, MenyooPluginInfo as Info,
    PluginContext,
};
use std::ffi::c_char;
use std::mem::MaybeUninit;
use std::sync::Mutex;

static TABLE: Mutex<Option<Box<Api>>> = Mutex::new(None);
extern "C" fn no_header(_: *const c_char) -> bool {
    false
}
extern "C" fn no_clear() {}

#[unsafe(no_mangle)]
unsafe extern "C" fn menyoo_plugin_init(api: *const Api, info: *mut Info) -> i32 {
    // SAFETY: the loader supplies at least the API header and a writable info.
    let Some(ctx) = (unsafe { PluginContext::from_raw(api) }) else {
        return -1;
    };
    if !ctx.has_v5() || info.is_null() {
        return -1;
    }
    let v6 = ctx.has_v6();
    let mut padded = MaybeUninit::<Api>::uninit();
    let out = padded.as_mut_ptr();
    // SAFETY: copy exactly the validated prefix. v5 differs only in the two
    // tail slots. Never form a reference to a v6 table in the host's v5 buffer.
    let table = unsafe {
        if v6 {
            out.write(api.read());
        } else {
            std::ptr::copy_nonoverlapping(
                api.cast::<u8>(),
                out.cast::<u8>(),
                MENYOO_PLUGIN_API_V5_SIZE,
            );
            (&raw mut (*out).set_custom_header_png).write(no_header);
            (&raw mut (*out).clear_custom_header_png).write(no_clear);
        }
        Box::new(padded.assume_init())
    };
    let ptr = &*table as *const Api;
    {
        let mut slot = TABLE.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return -1;
        }
        *slot = Some(table);
    }
    // SAFETY: TABLE owns the complete table until after shutdown_entry.
    let result = unsafe {
        __private::init_entry(
            ptr,
            info,
            c"Map Blips",
            c"0.1.0",
            c"C1yHAX",
            c"Orte auf der Spielkarte einblenden (Story-Modus)",
            super::init,
        )
    };
    if result == 0 {
        // SAFETY: writable output from the host, checked above.
        unsafe {
            (*info).api_version = if v6 { 6 } else { 5 };
        }
    } else {
        TABLE.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
    result
}

#[unsafe(no_mangle)]
extern "C" fn menyoo_plugin_tick() {
    __private::tick_entry(Some(super::tick));
}

#[unsafe(no_mangle)]
extern "C" fn menyoo_plugin_shutdown() {
    __private::shutdown_entry(Some(super::shutdown));
    TABLE.lock().unwrap_or_else(|e| e.into_inner()).take();
}
