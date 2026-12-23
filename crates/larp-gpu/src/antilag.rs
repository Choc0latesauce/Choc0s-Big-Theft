//! AMD Radeon Anti-Lag 2 (`LARP_ANTILAG2=1`, off by default): asks the AMD
//! driver (`amdxc64.dll`, `AmdExtD3DCreateInterface`, `IAmdExtAntiLagApi`) to
//! pace each frame's origin tick to minimize input-to-display latency on RDNA.
//!
//! Ported from `iceboerg00/larp-amd` (`493d193` + `719755d`).
//!
//! - Off by default unless `LARP_ANTILAG2=1` (or `on`/`true`): nothing is loaded
//!   or called.
//! - Automatically yields while Frame Generation is active (since generated
//!   frames pace the queue), and re-enables automatically if FG stops.
//! - Silent no-op, logged once, if `amdxc64.dll` or `IAmdExtAntiLagApi` is absent.

#![cfg(windows)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::core::{GUID, HRESULT, Interface};

/// `IAmdExtAntiLagApi` (`44085fbe-e839-40c5-bf38-0ebc5ab4d0a6`).
const IID_ANTI_LAG: GUID = GUID::from_u128(0x44085fbe_e839_40c5_bf38_0ebc5ab4d0a6);

/// SDK `APIData_v1`: 32 bytes.
#[repr(C)]
struct ApiDataV1 {
    size: u32,
    version: u32,
    /// [`MODE_ON`] or [`MODE_OFF`].
    mode: u32,
    control: *const u8,
    control_len: u32,
    max_fps: u32,
}
const _: () = assert!(std::mem::size_of::<ApiDataV1>() == 32);

/// The SDK's modes (`ffx_antilag2_dx12.h`: 0 quiet, 1 on, 2 off).
const MODE_ON: u32 = 1;
const MODE_OFF: u32 = 2;

impl ApiDataV1 {
    fn mode(mode: u32) -> ApiDataV1 {
        ApiDataV1 {
            size: 32,
            version: 1,
            mode,
            control: std::ptr::null(),
            control_len: 0,
            max_fps: 0,
        }
    }
}

/// `IUnknown` + `Update`.
#[repr(C)]
struct Vtbl {
    _query: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(this: *mut c_void) -> u32,
    update: unsafe extern "system" fn(this: *mut c_void, data: *mut c_void) -> HRESULT,
}

struct Api(*mut c_void);
// SAFETY: driver interface is invoked serially under `GIVING`.
unsafe impl Send for Api {}
// SAFETY: shared through OnceLock; all calls serialize on `GIVING`.
unsafe impl Sync for Api {}

impl Api {
    fn update(&self, mode: u32) -> HRESULT {
        let mut data = ApiDataV1::mode(mode);
        // SAFETY: live interface returned by AmdExtD3DCreateInterface; first word is its vtable.
        unsafe {
            let vtbl = *(self.0 as *const *const Vtbl);
            ((*vtbl).update)(self.0, (&raw mut data).cast())
        }
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        // SAFETY: `Api` owns the single COM reference returned by `AmdExtD3DCreateInterface`.
        unsafe {
            let vtbl = *(self.0 as *const *const Vtbl);
            ((*vtbl).release)(self.0);
        }
    }
}

const NONE: u32 = u32::MAX;
static GIVEN: AtomicU32 = AtomicU32::new(NONE);
static ASKED: AtomicBool = AtomicBool::new(false);
static PACED: AtomicU64 = AtomicU64::new(0);
static GIVING: Mutex<()> = Mutex::new(());
static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_ANTILAG2")
            .ok()
            .is_some_and(|v| matches!(v.trim(), "1" | "on" | "true"))
    })
}

pub(crate) fn should_run(wanted: bool, fg_enabled: bool) -> bool {
    wanted && !fg_enabled
}

fn fg_enabled() -> bool {
    crate::dlssfg::asked_count() != 0
}

fn api(make: bool) -> Option<&'static Api> {
    let loaded = if make {
        API.get_or_init(|| {
            let made = crate::host::host()
                .map(|h| h.device.clone())
                .ok_or_else(|| "no host device".to_owned())
                .and_then(|device| create(&device));
            match &made {
                Ok(_) => tracing::info!("AMD Radeon Anti-Lag 2 active (LARP_ANTILAG2=1)"),
                Err(why) => tracing::info!("AMD Radeon Anti-Lag 2 requested but unavailable: {why}"),
            }
            made
        })
    } else {
        API.get()?
    };
    loaded.as_ref().ok()
}

fn create(device: &windows::Win32::Graphics::Direct3D12::ID3D12Device) -> Result<Api, String> {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    use windows::core::s;
    type Create = unsafe extern "system" fn(
        outer: *mut c_void,
        riid: *const GUID,
        out: *mut *mut c_void,
    ) -> HRESULT;
    // SAFETY: queries already-loaded AMD D3D12 user-mode driver DLL.
    let module = unsafe { GetModuleHandleA(s!("amdxc64.dll")) }
        .map_err(|_| "amdxc64.dll not loaded".to_owned())?;
    // SAFETY: resolves documented AMD extension factory export.
    let proc = unsafe { GetProcAddress(module, s!("AmdExtD3DCreateInterface")) }
        .ok_or_else(|| "driver does not export AmdExtD3DCreateInterface".to_owned())?;
    // SAFETY: matches AMD Anti-Lag 2 SDK factory signature.
    let create_fn: Create = unsafe { std::mem::transmute(proc) };
    let mut out = std::ptr::null_mut();
    // SAFETY: host D3D12 device passed as outer IUnknown; `out` is stack storage.
    let hr = unsafe { create_fn(device.as_raw(), &IID_ANTI_LAG, &mut out) };
    if hr.is_err() || out.is_null() {
        return Err(format!("driver returned no IAmdExtAntiLagApi ({hr:?})"));
    }
    let api = Api(out);
    let hr = api.update(MODE_ON);
    if hr.is_err() {
        return Err(format!("driver refused Anti-Lag 2 initialization ({hr:?})"));
    }
    Ok(api)
}

/// Called once per frame origin tick: paces via AMD Radeon Anti-Lag 2 when
/// requested and Frame Generation is not active.
pub(crate) fn tick_start() {
    let wanted = wanted();
    if !wanted && GIVEN.load(Relaxed) != MODE_ON {
        return;
    }
    let run = should_run(wanted, fg_enabled());
    let mode = if run { MODE_ON } else { MODE_OFF };
    let _one = GIVING.lock().unwrap_or_else(PoisonError::into_inner);
    let given = GIVEN.load(Relaxed);
    if !run && given != MODE_ON {
        return;
    }
    let fresh = run && API.get().is_none();
    let Some(api) = api(run) else {
        return;
    };
    let hr = if fresh { HRESULT(0) } else { api.update(mode) };
    if hr.is_err() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(?hr, run, "Anti-Lag 2: driver refused tick update (said once)")
        });
    } else if given != NONE && run != (given == MODE_ON) {
        let asked_before = ASKED.load(Relaxed);
        if wanted != asked_before {
            tracing::info!(on = run, "Anti-Lag 2: switched");
        } else {
            tracing::info!(on = run, "Anti-Lag 2: yielded/resumed around frame generation");
        }
    }
    if hr.is_ok() {
        GIVEN.store(mode, Relaxed);
        ASKED.store(wanted, Relaxed);
        if run {
            PACED.fetch_add(1, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_run_yields_during_frame_generation() {
        assert!(!should_run(false, false));
        assert!(!should_run(false, true));
        assert!(should_run(true, false));
        assert!(!should_run(true, true));
    }

    #[test]
    fn api_data_v1_layout_matches_sdk() {
        let d = ApiDataV1::mode(MODE_ON);
        assert_eq!(d.size, 32);
        assert_eq!(d.version, 1);
        assert_eq!(d.mode, MODE_ON);
        assert!(d.control.is_null());
        assert_eq!(d.control_len, 0);
        assert_eq!(d.max_fps, 0);
    }
}
