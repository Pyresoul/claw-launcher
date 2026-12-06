//! Intel Graphics Control Library (ControlLib.dll, ships with the Intel driver): global frame limit.
//! Layouts follow igcl_api.h (x64); verified on the Claw 2026-12-06 with a C# probe (init 36 B, getset 56 B).
use crate::fps::Limit;
use core::ffi::c_void;

#[repr(C)]
struct InitArgs {
    size: u32,
    version: u8,
    app_version: u32,
    flags: u32,
    supported_version: u32,
    application_uid: [u8; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PropInt {
    enable: bool,
    value: i32,
}

#[repr(C)]
struct FeatureGetSet {
    size: u32,
    version: u8,
    feature_type: u32,
    application_name: *mut i8,
    application_name_length: i8,
    b_set: bool,
    value_type: u32,
    value: PropInt,
    custom_value_size: i32,
    custom_value: *mut c_void,
}

const CTL_3D_FEATURE_FRAME_LIMIT: u32 = 2;
const CTL_PROPERTY_VALUE_TYPE_INT32: u32 = 2;
/// CTL_MAKE_VERSION(1, 1)
const APP_VERSION: u32 = (1 << 16) | 1;

type CtlInit = unsafe extern "C" fn(*mut InitArgs, *mut *mut c_void) -> i32;
type CtlEnumerate = unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
type CtlGetSet3D = unsafe extern "C" fn(*mut c_void, *mut FeatureGetSet) -> i32;
type CtlClose = unsafe extern "C" fn(*mut c_void) -> i32;

pub fn get_frame_limit() -> Result<Limit, String> {
    frame_limit(None)
}

pub fn set_frame_limit(limit: Limit) -> Result<(), String> {
    let got = frame_limit(Some(limit))?;
    crate::msi::log(&format!("fps: set {limit:?} -> driver {got:?}"));
    // A driver that ignores the call still answers 0; the read-back tells.
    if limit.enable && got != limit {
        return Err(format!("Intel-Treiber hat das Limit nicht übernommen ({} FPS gemeldet)", got.value));
    }
    Ok(())
}

/// Global frame limit of the first Intel adapter; `Some` sets it first. Returns what the driver reports.
fn frame_limit(set: Option<Limit>) -> Result<Limit, String> {
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    let err = |what: &str, code: i32| format!("Intel-Treiber: {what} fehlgeschlagen (0x{code:X})");
    unsafe {
        // The library stays loaded: the driver keeps it in memory anyway.
        // System32 only: on PCs without the Intel driver a planted ControlLib.dll elsewhere must not load.
        let lib = LoadLibraryExW(w!("ControlLib.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|e| format!("Intel-Treiber nicht gefunden: {e}"))?;
        let sym = |name| GetProcAddress(lib, name).ok_or_else(|| "Intel-Treiber zu alt".to_string());
        let init: CtlInit = std::mem::transmute(sym(s!("ctlInit"))?);
        let enumerate: CtlEnumerate = std::mem::transmute(sym(s!("ctlEnumerateDevices"))?);
        let getset: CtlGetSet3D = std::mem::transmute(sym(s!("ctlGetSet3DFeature"))?);
        let close: CtlClose = std::mem::transmute(sym(s!("ctlClose"))?);

        let mut args = InitArgs { size: size_of_u32::<InitArgs>(), version: 0, app_version: APP_VERSION, flags: 0, supported_version: 0, application_uid: [0; 16] };
        let mut api = std::ptr::null_mut();
        let r = init(&mut args, &mut api);
        if r != 0 {
            return Err(err("Init", r));
        }
        let result = (|| {
            let mut count = 0u32;
            let r = enumerate(api, &mut count, std::ptr::null_mut());
            if r != 0 || count == 0 {
                return Err(err("Geräteliste", r));
            }
            let mut devices = vec![std::ptr::null_mut(); count as usize];
            let r = enumerate(api, &mut count, devices.as_mut_ptr());
            if r != 0 || count == 0 || devices[0].is_null() {
                return Err(err("Geräteliste", r));
            }
            let mut empty = [0i8; 1]; // empty application name = global setting
            let mut call = |b_set: bool, value: PropInt| {
                let mut f = FeatureGetSet {
                    size: size_of_u32::<FeatureGetSet>(),
                    version: 0,
                    feature_type: CTL_3D_FEATURE_FRAME_LIMIT,
                    application_name: empty.as_mut_ptr(),
                    application_name_length: 0,
                    b_set,
                    value_type: CTL_PROPERTY_VALUE_TYPE_INT32,
                    value,
                    custom_value_size: 0,
                    custom_value: std::ptr::null_mut(),
                };
                let r = getset(devices[0], &mut f);
                if r != 0 { Err(err(if b_set { "Setzen" } else { "Lesen" }, r)) } else { Ok(Limit { enable: f.value.enable, value: f.value.value }) }
            };
            if let Some(l) = set {
                call(true, PropInt { enable: l.enable, value: l.value })?;
            }
            call(false, PropInt { enable: false, value: 0 })
        })();
        close(api);
        result
    }
}

fn size_of_u32<T>() -> u32 {
    std::mem::size_of::<T>() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn layouts_match_igcl_api_h() {
        assert_eq!(size_of::<InitArgs>(), 36);
        assert_eq!(offset_of!(InitArgs, app_version), 8);
        assert_eq!(offset_of!(InitArgs, application_uid), 20);
        assert_eq!(size_of::<FeatureGetSet>(), 56);
        assert_eq!(offset_of!(FeatureGetSet, feature_type), 8);
        assert_eq!(offset_of!(FeatureGetSet, application_name), 16);
        assert_eq!(offset_of!(FeatureGetSet, application_name_length), 24);
        assert_eq!(offset_of!(FeatureGetSet, b_set), 25);
        assert_eq!(offset_of!(FeatureGetSet, value_type), 28);
        assert_eq!(offset_of!(FeatureGetSet, value), 32);
        assert_eq!(offset_of!(FeatureGetSet, custom_value_size), 40);
        assert_eq!(offset_of!(FeatureGetSet, custom_value), 48);
    }
}
