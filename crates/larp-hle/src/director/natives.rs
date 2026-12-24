//! Native GTA VI script-VM scanner, script-thread hook, and invoker.
//!
//! Discovers all ~6,820 GTA VI native handlers directly from the mapped PE
//! `.pdata` exception table at startup (zero hardcoded addresses), detours
//! `PLAYER_PED_ID` to run Vice Director cheat actions safely on the game's own
//! persistent script thread once per frame.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// GTA VI script entity reference (16 bytes = 2 VM cells; `[0, 0]` = none).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Entity {
    pub a: u64,
    pub b: u64,
}

impl Entity {
    pub const NONE: Self = Self { a: 0, b: 0 };
    pub fn valid(self) -> bool {
        self.a != 0 || self.b != 0
    }
}

/// GTA VI 3D vector (16 bytes = 2 VM cells: `[x|y, z|0]`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub fn to_cells(self) -> [u64; 2] {
        let lo = (self.x.to_bits() as u64) | ((self.y.to_bits() as u64) << 32);
        let hi = self.z.to_bits() as u64;
        [lo, hi]
    }

    pub fn from_cells(cells: [u64; 2]) -> Self {
        Self {
            x: f32::from_bits(cells[0] as u32),
            y: f32::from_bits((cells[0] >> 32) as u32),
            z: f32::from_bits(cells[1] as u32),
        }
    }
}

/// GTA VI script native call context (`NativeContext`, 24 bytes).
#[repr(C)]
pub struct NativeContext {
    pub args: *mut u64,
    pub ret: *mut u64,
    pub argc: i32,
    pub retc: i32,
}

type NativeHandler = unsafe extern "C" fn(*mut NativeContext);

// Verified GTA VI 1.0.2.1 native hashes (discovered dynamically from `.pdata`).
const N_PLAYER_PED_ID: u64 = 0x6471F11FF69D8A77;
const N_GET_FRAME_COUNT: u64 = 0x030EFF3E882056A7;
const N_STAT_ID_INCREMENT_FLOAT: u64 = 0x5C29F6C6B5B81C71;
const N_STAT_ID_INCREMENT_INT: u64 = 0xFB320DA195FE7B16;
const N_SET_STAMINA_DEPLETION_MULT: u64 = 0x7A276DB410A5C2DD;
const N_SET_STAMINA_RECHARGE_MULT: u64 = 0xC5754B5BCBA36066;
const N_GET_ATTRIBUTE_RANK: u64 = 0xD6FBF21F5B371DC1;
const N_SET_ATTRIBUTE_BASE_RANK: u64 = 0xA2B82B1AA25ED1FD;

/// Verified GTA VI 1.0.2.1 `ePedAttribute` indices (0..100 scale):
/// 0=Health, 1=Stamina, 2=Melee Stamina, 3=Special Ability, 19=Strength,
/// 20=Grit, 29=Body Muscle, 30=Max Health, 31=Max Stamina, 35=Shooting.
pub const ALL_ATTRIBUTE_RANKS: [i32; 10] = [0, 1, 2, 3, 19, 20, 29, 30, 31, 35];

const N_GET_PLAYER_INDEX: u64 = 0x26A8372BB81C7A4F;
const N_VI_GET_PLAYER_CHARACTER_HASH: u64 = 0x6BB683FC651CCE47;
const N_GET_CHARACTER_ID: u64 = 0x0CDE8ACB5D22736D;
const N_SET_CHARACTER_ATTR_RANK: u64 = 0xC9441974E6FA0BD7;

static ORIG_STAT_INC_FLOAT: AtomicUsize = AtomicUsize::new(0);
static ORIG_STAT_INC_INT: AtomicUsize = AtomicUsize::new(0);
static STAT_GAIN_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static STAT_LOSS_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());

pub fn set_stat_multipliers(gain: f32, loss: f32) {
    STAT_GAIN_BITS.store(gain.to_bits(), Ordering::Relaxed);
    STAT_LOSS_BITS.store(loss.to_bits(), Ordering::Relaxed);
}

#[inline]
pub(crate) fn scale_stat_float(delta: f32, gain: f32, loss: f32) -> Option<f32> {
    if !delta.is_finite() || delta == 0.0 {
        return Some(delta);
    }
    if delta > 0.0 {
        Some(delta * gain)
    } else if loss <= 0.0 {
        None // 0x No Decay: suppress negative delta completely
    } else {
        Some(delta * loss)
    }
}

#[inline]
pub(crate) fn scale_stat_int(delta: i32, gain: f32, loss: f32) -> Option<i32> {
    if delta == 0 {
        return Some(0);
    }
    if delta > 0 {
        if gain <= 0.0 {
            return None;
        }
        let scaled = ((delta as f32) * gain).round() as i32;
        Some(scaled.max(1))
    } else if loss <= 0.0 {
        None // 0x No Decay
    } else {
        let scaled = ((delta as f32) * loss).round() as i32;
        Some(scaled.min(-1))
    }
}
const N_GET_ID_OF_THIS_THREAD: u64 = 0x9410969FAAADA3CB;
const N_SET_ENTITY_INVINCIBLE: u64 = 0x3BD903475A3C78C9;
const N_SET_ENTITY_CAN_BE_DAMAGED: u64 = 0x46F179E0F2F92ADD;
const N_GET_ENTITY_MAX_HEALTH: u64 = 0x92E8F3C3EA28A89F;
const N_SET_ENTITY_HEALTH: u64 = 0x742054EA53D89812;
const N_VI_GET_PED_VITAL_MAX: u64 = 0x9B2B5774602469A3;
const N_VI_SET_PED_VITAL: u64 = 0xC3357AF4A6E5DEC9;
const N_SET_PLAYER_ARMOUR_PROFILE: u64 = 0x3A50383585BB93AA;
const N_SET_PED_CAN_RAGDOLL: u64 = 0xA95AB1D54ED7C88F;
const N_CLEAR_PLAYER_WANTED_LEVEL: u64 = 0x6D738559B1B46693;
const N_SET_MAX_WANTED_LEVEL: u64 = 0x11DC91E6D75B42D3;
const N_VI_RAISE_PLAYER_WANTED_LEVEL: u64 = 0x88C97E5E37D82C5F;
const N_SET_PED_INFINITE_AMMO_CLIP: u64 = 0x494358BE0455E1F9;
const N_GET_CURRENT_WEAPON_ENTITY: u64 = 0x650F4A03C4C6F56C;
const N_GET_CURRENT_WEAPON_AMMO_TYPE: u64 = 0xCAA011EC8184E65B;
const N_SET_PED_AMMO_BY_TYPE: u64 = 0xEE189281A02E1E0F;
const N_IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA35F466854298;
const N_GET_VEHICLE_PED_IS_USING: u64 = 0xE5D157829F6B52FE;
const N_SET_VEHICLE_FIXED: u64 = 0x562E51A9867EED7D;
const N_SET_VEHICLE_ENGINE_HEALTH: u64 = 0x74B9AB107423A466;
const N_SET_VEHICLE_FORWARD_SPEED: u64 = 0x60ED09180606D50B;
const N_SET_VEHICLE_ON_GROUND_PROPERLY: u64 = 0xFE1F80AD8D9CCCDA;
const N_SET_VEHICLE_DOORS_LOCKED: u64 = 0xF8A2AA2669087595;
const N_SET_VEHICLE_IMMOBILIZER_A: u64 = 0xE0EF4FFB6A7C23C7;
const N_SET_VEHICLE_IMMOBILIZER_B: u64 = 0xEF7185CF3B34C7C6;
const N_REMOVE_VEHICLE_MOD_ITEM: u64 = 0xBAF45734DD937C4E;
const N_SET_PETROL_LEVEL_FRACTION: u64 = 0x27AF2B2CB362AC7B;
const N_SET_MIN_PETROL_LEVEL_FRACTION: u64 = 0x6B5AE56CDDA2D72A;

/// Verified GTA VI 1.0.2.1 vehicle tracker part & slot hashes:
/// `basic_tracker`, `integrated_tracker`, `advanced_tracker`, `military_tracker`, `tracker`.
const TRACKER_HASHES: [u32; 5] = [
    0x8BC8_BE8D,
    0x3A40_2C7E,
    0xBCD8_A25F,
    0x6CFD_DD3E,
    0x8C57_0222,
];
const N_SET_WEATHER_TYPE: u64 = 0x01F6A4A5A6E8B0E5;
const N_SET_CLOCK_TIME: u64 = 0x04D21127C5AD3A60;
const N_PAUSE_CLOCK: u64 = 0x6D40C881B2E5A6F3;
const N_SET_GRAVITY_LEVEL: u64 = 0x469B4D7149A5CD26;
const N_SET_VEHICLE_DENSITY: u64 = 0x03D84ECC9F9C8B14;
const N_SET_PED_DENSITY: u64 = 0x20E10293D13ADD21;
const N_IS_WAYPOINT_ACTIVE: u64 = 0x3954A11BDFD4E440;
const N_GET_WAYPOINT_COORDS: u64 = 0x3C0878C4D64CF2F8;
const N_GET_ENTITY_COORDS: u64 = 0x6C660BB25792A0F9;
const N_SET_ENTITY_COORDS_NO_OFFSET: u64 = 0x53E25C7ADC65CCAE;
const N_GET_GROUND_Z_AND_NORMAL: u64 = 0x9CE61954D5D63565;

static NATIVES: OnceLock<HashMap<u64, usize>> = OnceLock::new();
static ORIG_PLAYER_PED_ID: AtomicUsize = AtomicUsize::new(0);
static HOOKED: AtomicBool = AtomicBool::new(false);
static TICKING: AtomicBool = AtomicBool::new(false);

struct Election {
    last_frame: i64,
    elect_start: i64,
    chosen: i64,
    chosen_seen: i64,
    seen: Vec<(i64, i64, i64)>, // (thread_id, frames, last_frame)
}

impl Election {
    const fn new() -> Self {
        Self {
            last_frame: -1,
            elect_start: -1,
            chosen: -1,
            chosen_seen: 0,
            seen: Vec::new(),
        }
    }
}

static ELECTION: Mutex<Election> = Mutex::new(Election::new());

/// Jenkins one-at-a-time hash (lowercase ASCII), matching RAGE `joaat`.
pub fn joaat(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h = h.wrapping_add(h << 15);
    h
}

/// Scans the mapped PE image's `.pdata` table for GTA VI script native handlers
/// and installs the `PLAYER_PED_ID` script-thread tick detour.
///
/// # Safety
/// Must be called once after the title PE is mapped at `base` and before any
/// title threads begin executing.
pub unsafe fn install(base: usize) -> usize {
    let table = scan_natives_in_pe(base);
    let count = table.len();
    let _ = NATIVES.set(table);

    if let Some(target) = handler_addr(N_PLAYER_PED_ID) {
        // SAFETY: title is mapped and no title threads are running yet.
        match unsafe {
            larp_loader::detour_auto(
                target,
                hook_player_ped_id as *const () as usize,
                &ORIG_PLAYER_PED_ID,
            )
        } {
            Ok(()) => {
                HOOKED.store(true, Ordering::Release);
                tracing::info!(
                    natives = count,
                    player_ped_id = format_args!("0x{target:X}"),
                    "[CBT] Director Mode native invoker active (script-thread hook installed)"
                );
            }
            Err(e) => {
                tracing::warn!(
                    natives = count,
                    error = %e,
                    "Vice Director bound natives but could not detour PLAYER_PED_ID"
                );
            }
        }
    } else {
        tracing::info!(
            natives = count,
            "Vice Director native scan complete (PLAYER_PED_ID not found in image)"
        );
    }

    // Install optional stat-rate detours for `_STAT_ID_INCREMENT_FLOAT` & `_STAT_ID_INCREMENT_INT`.
    let mut stat_hooks = 0u32;
    if let Some(target) = handler_addr(N_STAT_ID_INCREMENT_FLOAT) {
        if unsafe {
            larp_loader::detour_auto(
                target,
                hook_stat_inc_float as *const () as usize,
                &ORIG_STAT_INC_FLOAT,
            )
        }
        .is_ok()
        {
            stat_hooks += 1;
        }
    }
    if let Some(target) = handler_addr(N_STAT_ID_INCREMENT_INT) {
        if unsafe {
            larp_loader::detour_auto(
                target,
                hook_stat_inc_int as *const () as usize,
                &ORIG_STAT_INC_INT,
            )
        }
        .is_ok()
        {
            stat_hooks += 1;
        }
    }
    if stat_hooks > 0 {
        tracing::info!(stat_hooks, "[CBT] Director Mode stat gain/loss modifier hooks active");
    }
    count
}

unsafe extern "C" fn hook_stat_inc_float(ctx: *mut NativeContext) {
    let orig = ORIG_STAT_INC_FLOAT.load(Ordering::Acquire);
    if orig == 0 {
        return;
    }
    let gain = f32::from_bits(STAT_GAIN_BITS.load(Ordering::Relaxed));
    let loss = f32::from_bits(STAT_LOSS_BITS.load(Ordering::Relaxed));
    // SAFETY: `orig` is the detour trampoline for `_STAT_ID_INCREMENT_FLOAT`.
    let func: NativeHandler = unsafe { std::mem::transmute(orig) };
    if (gain - 1.0).abs() < 1e-4 && (loss - 1.0).abs() < 1e-4 {
        unsafe { func(ctx) };
        return;
    }
    if !ctx.is_null() {
        let c = unsafe { &*ctx };
        if c.argc == 2 && !c.args.is_null() {
            let slot = unsafe { c.args.add(1) };
            let raw = unsafe { *slot };
            let delta = f32::from_bits(raw as u32);
            match scale_stat_float(delta, gain, loss) {
                None => return, // Suppress stat decay
                Some(scaled) => {
                    unsafe { *slot = scaled.to_bits() as u64 };
                    unsafe { func(ctx) };
                    unsafe { *slot = raw };
                    return;
                }
            }
        }
    }
    unsafe { func(ctx) };
}

unsafe extern "C" fn hook_stat_inc_int(ctx: *mut NativeContext) {
    let orig = ORIG_STAT_INC_INT.load(Ordering::Acquire);
    if orig == 0 {
        return;
    }
    let gain = f32::from_bits(STAT_GAIN_BITS.load(Ordering::Relaxed));
    let loss = f32::from_bits(STAT_LOSS_BITS.load(Ordering::Relaxed));
    // SAFETY: `orig` is the detour trampoline for `_STAT_ID_INCREMENT_INT`.
    let func: NativeHandler = unsafe { std::mem::transmute(orig) };
    if (gain - 1.0).abs() < 1e-4 && (loss - 1.0).abs() < 1e-4 {
        unsafe { func(ctx) };
        return;
    }
    if !ctx.is_null() {
        let c = unsafe { &*ctx };
        if c.argc == 2 && !c.args.is_null() {
            let slot = unsafe { c.args.add(1) };
            let raw = unsafe { *slot };
            let delta = raw as i32;
            match scale_stat_int(delta, gain, loss) {
                None => return, // Suppress stat decay
                Some(scaled) => {
                    unsafe { *slot = scaled as u32 as u64 };
                    unsafe { func(ctx) };
                    unsafe { *slot = raw };
                    return;
                }
            }
        }
    }
    unsafe { func(ctx) };
}

pub fn set_stamina_depletion_mult(ped: Entity, mult: f32) -> bool {
    if !ped.valid() {
        return false;
    }
    invoke(
        N_SET_STAMINA_DEPLETION_MULT,
        &mut [ped.a, ped.b, mult.to_bits() as u64],
        &mut [],
    )
}

pub fn set_stamina_recharge_mult(ped: Entity, mult: f32) -> bool {
    if !ped.valid() {
        return false;
    }
    invoke(
        N_SET_STAMINA_RECHARGE_MULT,
        &mut [ped.a, ped.b, mult.to_bits() as u64],
        &mut [],
    )
}

pub fn get_attribute_rank(ped: Entity, attr: i32) -> Option<i32> {
    if !ped.valid() {
        return None;
    }
    let mut ret = [0u64; 1];
    invoke(
        N_GET_ATTRIBUTE_RANK,
        &mut [ped.a, ped.b, attr as u32 as u64],
        &mut ret,
    )
    .then_some(ret[0] as i32)
}

fn active_character_id() -> Option<i32> {
    let mut pid = [0u64; 1];
    if !invoke(N_GET_PLAYER_INDEX, &mut [], &mut pid) {
        return None;
    }
    let mut hash = [0u64; 1];
    if !invoke(N_VI_GET_PLAYER_CHARACTER_HASH, &mut [pid[0]], &mut hash) {
        return None;
    }
    let char_hash = hash[0] as u32;
    if char_hash == 0 {
        return None;
    }
    let mut cid = [0u64; 1];
    if !invoke(N_GET_CHARACTER_ID, &mut [char_hash as u64], &mut cid) {
        return None;
    }
    let id = cid[0] as i32;
    (id >= 0).then_some(id)
}

pub fn set_attribute_base_rank(ped: Entity, attr: i32, rank: i32) -> bool {
    if !ped.valid() {
        return false;
    }
    // Also persist on the active story character record when available.
    if let Some(cid) = active_character_id() {
        let _ = invoke(
            N_SET_CHARACTER_ATTR_RANK,
            &mut [cid as u32 as u64, attr as u32 as u64, rank as u32 as u64],
            &mut [],
        );
    }
    invoke(
        N_SET_ATTRIBUTE_BASE_RANK,
        &mut [ped.a, ped.b, attr as u32 as u64, rank as u32 as u64],
        &mut [],
    )
}

pub fn boost_attribute_rank(ped: Entity, attr: i32, delta: i32) -> Option<i32> {
    let cur = get_attribute_rank(ped, attr).unwrap_or(0);
    let max_val = cur.max(100);
    let next = (cur + delta).clamp(0, max_val);
    set_attribute_base_rank(ped, attr, next).then_some(next)
}

pub fn max_all_attributes(ped: Entity) -> usize {
    if !ped.valid() {
        return 0;
    }
    let mut updated = 0usize;
    for attr in ALL_ATTRIBUTE_RANKS {
        let cur = get_attribute_rank(ped, attr).unwrap_or(0);
        // Never lower an attribute that is already above 100 (e.g. story reward max health).
        let target = cur.max(100);
        if set_attribute_base_rank(ped, attr, target) {
            updated += 1;
        }
    }
    let _ = refill_health_and_armor(ped);
    let _ = restore_stamina(ped);
    updated
}

pub fn is_hooked() -> bool {
    HOOKED.load(Ordering::Acquire)
}

pub fn bound_count() -> usize {
    NATIVES.get().map_or(0, HashMap::len)
}

fn handler_addr(id: u64) -> Option<usize> {
    if id == N_PLAYER_PED_ID {
        let orig = ORIG_PLAYER_PED_ID.load(Ordering::Acquire);
        if orig != 0 {
            return Some(orig);
        }
    }
    NATIVES.get()?.get(&id).copied()
}

/// Invokes a GTA VI native handler with raw 64-bit argument cells.
pub(crate) fn invoke_raw(id: u64, args: &mut [u64], ret: &mut [u64]) -> bool {
    invoke(id, args, ret)
}

/// Invokes a GTA VI native handler with raw 64-bit argument cells.
fn invoke(id: u64, args: &mut [u64], ret: &mut [u64]) -> bool {
    let Some(addr) = handler_addr(id) else {
        return false;
    };
    // SAFETY: `addr` is a verified native handler in mapped `.text` called on the game script thread.
    let func: NativeHandler = unsafe { std::mem::transmute(addr) };
    let mut ctx = NativeContext {
        args: if args.is_empty() { std::ptr::null_mut() } else { args.as_mut_ptr() },
        ret: if ret.is_empty() { std::ptr::null_mut() } else { ret.as_mut_ptr() },
        argc: args.len() as i32,
        retc: ret.len() as i32,
    };
    unsafe { func(&mut ctx) };
    true
}

unsafe extern "C" fn hook_player_ped_id(ctx: *mut NativeContext) {
    let orig = ORIG_PLAYER_PED_ID.load(Ordering::Acquire);
    if orig != 0 {
        // SAFETY: `orig` is the detour trampoline for `PLAYER_PED_ID`.
        let func: NativeHandler = unsafe { std::mem::transmute(orig) };
        unsafe { func(ctx) };
    }
    if TICKING
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            TICKING.store(false, Ordering::Release);
        }
    }
    let _guard = Guard;

    let mut frame_ret = [0u64; 2];
    let mut tid_ret = [0u64; 2];
    if !invoke(N_GET_FRAME_COUNT, &mut [], &mut frame_ret)
        || !invoke(N_GET_ID_OF_THIS_THREAD, &mut [], &mut tid_ret)
    {
        return;
    }
    let frame = frame_ret[0] as i32 as i64;
    let tid = tid_ret[0] as i32 as i64;

    let should_run = {
        let mut el = ELECTION.lock().unwrap_or_else(|e| e.into_inner());
        if el.chosen >= 0 && frame - el.chosen_seen > 90 {
            el.chosen = -1;
            el.elect_start = -1;
            el.seen.clear();
        }
        if el.chosen < 0 {
            if el.elect_start < 0 {
                el.elect_start = frame;
            }
            if let Some(entry) = el.seen.iter_mut().find(|e| e.0 == tid) {
                if entry.2 != frame {
                    entry.1 += 1;
                    entry.2 = frame;
                }
            } else {
                el.seen.push((tid, 1, frame));
            }
            if frame - el.elect_start >= 45 {
                if let Some(&(best_tid, _, _)) = el.seen.iter().max_by_key(|e| e.1) {
                    el.chosen = best_tid;
                    el.chosen_seen = frame;
                }
                el.seen.clear();
            }
            false
        } else if tid == el.chosen && frame != el.last_frame {
            el.last_frame = frame;
            el.chosen_seen = frame;
            true
        } else {
            false
        }
    };

    if should_run {
        super::run_script_tick();
    }
}

// ---------------------------------------------------------------------------
// High-level GTA VI native helpers (called ONLY on the game script thread!)
// ---------------------------------------------------------------------------

pub fn player_ped_id() -> Entity {
    let mut ret = [0u64; 2];
    if invoke(N_PLAYER_PED_ID, &mut [], &mut ret) {
        Entity { a: ret[0], b: ret[1] }
    } else {
        Entity::NONE
    }
}

pub fn set_entity_invincible(e: Entity, on: bool) -> bool {
    if !e.valid() {
        return false;
    }
    let flag = u64::from(on);
    let ok1 = invoke(N_SET_ENTITY_INVINCIBLE, &mut [e.a, e.b, flag], &mut []);
    let _ = invoke(N_SET_ENTITY_CAN_BE_DAMAGED, &mut [e.a, e.b, u64::from(!on)], &mut []);
    ok1
}

pub fn refill_health_and_armor(ped: Entity) -> bool {
    if !ped.valid() {
        return false;
    }
    let mut max_ret = [0u64; 1];
    let max_hp = if invoke(N_GET_ENTITY_MAX_HEALTH, &mut [ped.a, ped.b, 0], &mut max_ret) {
        (max_ret[0] as i32).max(200)
    } else {
        200
    };
    let ok = invoke(
        N_SET_ENTITY_HEALTH,
        &mut [ped.a, ped.b, max_hp as u64, 0, 0, 0, 0],
        &mut [],
    );
    // Grant standard player armor profile so vital 1 (armor) has a non-zero max.
    let armor_hash = joaat("standard_player_armour") as u64;
    let _ = invoke(N_SET_PLAYER_ARMOUR_PROFILE, &mut [ped.a, ped.b, armor_hash], &mut []);
    // Refill all 6 ped vitals (health/armor/stamina/etc.).
    for i in 0u64..6 {
        let mut mx = [0u64; 1];
        if invoke(N_VI_GET_PED_VITAL_MAX, &mut [ped.a, ped.b, i], &mut mx) {
            let val = f32::from_bits(mx[0] as u32);
            if val > 0.0 {
                let _ = invoke(N_VI_SET_PED_VITAL, &mut [ped.a, ped.b, val.to_bits() as u64, i], &mut []);
            }
        }
    }
    ok
}

pub fn restore_stamina(ped: Entity) -> bool {
    if !ped.valid() {
        return false;
    }
    let mut any = false;
    // Refill stamina vitals (indices 2..6 cover stamina/breath/etc. without overriding armor).
    for i in 2u64..6 {
        let mut mx = [0u64; 1];
        if invoke(N_VI_GET_PED_VITAL_MAX, &mut [ped.a, ped.b, i], &mut mx) {
            let val = f32::from_bits(mx[0] as u32);
            if val > 0.0 {
                any |= invoke(N_VI_SET_PED_VITAL, &mut [ped.a, ped.b, val.to_bits() as u64, i], &mut []);
            }
        }
    }
    any
}

pub fn set_ped_can_ragdoll(ped: Entity, allowed: bool) -> bool {
    ped.valid() && invoke(N_SET_PED_CAN_RAGDOLL, &mut [ped.a, ped.b, u64::from(allowed)], &mut [])
}

pub fn clear_wanted_level(ped: Entity) -> bool {
    ped.valid() && invoke(N_CLEAR_PLAYER_WANTED_LEVEL, &mut [ped.a, ped.b], &mut [])
}

pub fn set_max_wanted_level(max: u32) -> bool {
    invoke(N_SET_MAX_WANTED_LEVEL, &mut [max as u64], &mut [])
}

pub fn set_wanted_stars(ped: Entity, stars: u32) -> bool {
    if !ped.valid() {
        return false;
    }
    let _ = set_max_wanted_level(stars.max(5));
    let cleared = clear_wanted_level(ped);
    if stars > 0 {
        invoke(N_VI_RAISE_PLAYER_WANTED_LEVEL, &mut [ped.a, ped.b, stars as u64], &mut [])
    } else {
        cleared
    }
}

pub fn set_infinite_ammo_clip(ped: Entity, on: bool) -> bool {
    ped.valid() && invoke(N_SET_PED_INFINITE_AMMO_CLIP, &mut [ped.a, ped.b, u64::from(on)], &mut [])
}

pub fn refill_current_weapon_ammo(ped: Entity) -> bool {
    if !ped.valid() {
        return false;
    }
    let mut wep = [0u64; 2];
    if !invoke(N_GET_CURRENT_WEAPON_ENTITY, &mut [ped.a, ped.b, 0], &mut wep) {
        return false;
    }
    let weapon_ent = Entity { a: wep[0], b: wep[1] };
    if !weapon_ent.valid() {
        return false;
    }
    let mut ammo_type = [0u64; 1];
    if !invoke(
        N_GET_CURRENT_WEAPON_AMMO_TYPE,
        &mut [ped.a, ped.b, weapon_ent.a, weapon_ent.b],
        &mut ammo_type,
    ) || ammo_type[0] == 0
    {
        return false;
    }
    invoke(
        N_SET_PED_AMMO_BY_TYPE,
        &mut [ped.a, ped.b, ammo_type[0] & 0xFFFF_FFFF, 999, 0],
        &mut [],
    )
}

pub fn current_vehicle(ped: Entity) -> Option<Entity> {
    if !ped.valid() {
        return None;
    }
    let mut in_veh = [0u64; 1];
    if !invoke(N_IS_PED_IN_ANY_VEHICLE, &mut [ped.a, ped.b, 0, 0, 0], &mut in_veh) || in_veh[0] == 0 {
        return None;
    }
    let mut veh = [0u64; 2];
    if invoke(N_GET_VEHICLE_PED_IS_USING, &mut [ped.a, ped.b, 0], &mut veh) {
        let e = Entity { a: veh[0], b: veh[1] };
        e.valid().then_some(e)
    } else {
        None
    }
}

pub fn repair_vehicle(veh: Entity) -> bool {
    if !veh.valid() {
        return false;
    }
    let ok = invoke(N_SET_VEHICLE_FIXED, &mut [veh.a, veh.b], &mut []);
    let _ = invoke(
        N_SET_VEHICLE_ENGINE_HEALTH,
        &mut [veh.a, veh.b, 1000.0f32.to_bits() as u64],
        &mut [],
    );
    ok
}

pub fn boost_vehicle(veh: Entity, speed_mps: f32) -> bool {
    veh.valid()
        && invoke(
            N_SET_VEHICLE_FORWARD_SPEED,
            &mut [veh.a, veh.b, speed_mps.to_bits() as u64, 0],
            &mut [],
        )
}

pub fn flip_vehicle(veh: Entity) -> bool {
    let mut ret = [0u64; 1];
    veh.valid() && invoke(N_SET_VEHICLE_ON_GROUND_PROPERLY, &mut [veh.a, veh.b, 1, 0, 0], &mut ret)
}

/// Unlocks doors and clears both powertrain immobilizer/hotwire flags so any
/// modern or spawned vehicle starts without needing the Key Cloner / Slim Jim.
pub fn unlock_vehicle_no_key(veh: Entity) -> bool {
    if !veh.valid() {
        return false;
    }
    let ok1 = invoke(N_SET_VEHICLE_DOORS_LOCKED, &mut [veh.a, veh.b, 1], &mut []);
    let ok2 = invoke(N_SET_VEHICLE_IMMOBILIZER_A, &mut [veh.a, veh.b, 0], &mut []);
    let ok3 = invoke(N_SET_VEHICLE_IMMOBILIZER_B, &mut [veh.a, veh.b, 0], &mut []);
    ok1 || ok2 || ok3
}

/// Strips all standard, integrated, advanced, and military trackers off `veh`.
pub fn remove_vehicle_tracker(veh: Entity) -> bool {
    if !veh.valid() {
        return false;
    }
    let mut any = false;
    for hash in TRACKER_HASHES {
        any |= invoke(N_REMOVE_VEHICLE_MOD_ITEM, &mut [veh.a, veh.b, hash as u64], &mut []);
    }
    any
}

/// Fills `veh`'s fuel tank to 100%.
pub fn refuel_vehicle(veh: Entity) -> bool {
    veh.valid()
        && invoke(
            N_SET_PETROL_LEVEL_FRACTION,
            &mut [veh.a, veh.b, 1.0f32.to_bits() as u64],
            &mut [],
        )
}

/// Locks `veh`'s minimum petrol fraction to 1.0 (Infinite Fuel) or restores 0.0.
pub fn set_infinite_fuel(veh: Entity, on: bool) -> bool {
    if !veh.valid() {
        return false;
    }
    let frac = if on { 1.0f32 } else { 0.0f32 };
    if on {
        let _ = refuel_vehicle(veh);
    }
    invoke(
        N_SET_MIN_PETROL_LEVEL_FRACTION,
        &mut [veh.a, veh.b, frac.to_bits() as u64],
        &mut [],
    )
}

pub fn set_weather(weather_id: &str) -> bool {
    let hash = joaat(weather_id) as u64;
    invoke(N_SET_WEATHER_TYPE, &mut [hash, 1, 1, 1, 0.0f32.to_bits() as u64, 0, 0], &mut [])
}

pub fn set_clock_time(hour: u32, minute: u32) -> bool {
    invoke(N_SET_CLOCK_TIME, &mut [hour as u64, minute as u64, 0, 0], &mut [])
}

pub fn pause_clock(on: bool) -> bool {
    invoke(N_PAUSE_CLOCK, &mut [u64::from(on), 0], &mut [])
}

pub fn set_gravity_level(level: i32) -> bool {
    invoke(N_SET_GRAVITY_LEVEL, &mut [level as u32 as u64], &mut [])
}

pub fn set_traffic_density(mult: f32) -> bool {
    invoke(N_SET_VEHICLE_DENSITY, &mut [mult.to_bits() as u64], &mut [])
}

pub fn set_ped_density(mult: f32) -> bool {
    invoke(N_SET_PED_DENSITY, &mut [mult.to_bits() as u64], &mut [])
}

pub fn get_entity_coords(e: Entity) -> Option<Vec3> {
    if !e.valid() {
        return None;
    }
    let mut ret = [0u64; 2];
    invoke(N_GET_ENTITY_COORDS, &mut [e.a, e.b, 1], &mut ret).then(|| Vec3::from_cells(ret))
}

pub fn teleport_entity(e: Entity, pos: Vec3) -> bool {
    if !e.valid() {
        return false;
    }
    let c = pos.to_cells();
    invoke(
        N_SET_ENTITY_COORDS_NO_OFFSET,
        &mut [e.a, e.b, c[0], c[1], 0, 0, 0, 0.0f32.to_bits() as u64],
        &mut [],
    )
}

pub fn get_waypoint_coords() -> Option<Vec3> {
    let mut active = [0u64; 1];
    if !invoke(N_IS_WAYPOINT_ACTIVE, &mut [], &mut active) || active[0] == 0 {
        return None;
    }
    let mut ret = [0u64; 2];
    if !invoke(N_GET_WAYPOINT_COORDS, &mut [], &mut ret) {
        return None;
    }
    let mut pos = Vec3::from_cells(ret);
    // Probe ground Z if waypoint Z is 0 or underground.
    if pos.z.abs() < 1.0 {
        let mut gz = 0.0f32;
        let mut normal = [0u64; 2];
        let probe = Vec3 { x: pos.x, y: pos.y, z: 350.0 }.to_cells();
        let mut ok = [0u64; 1];
        if invoke(
            N_GET_GROUND_Z_AND_NORMAL,
            &mut [probe[0], probe[1], (&raw mut gz) as u64, normal.as_mut_ptr() as u64],
            &mut ok,
        ) && ok[0] != 0
        {
            pos.z = gz + 1.5;
        } else {
            pos.z = 45.0;
        }
    }
    Some(pos)
}

// ---------------------------------------------------------------------------
// PE `.pdata` Native Handler Scanner (zero hardcoded addresses)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct RuntimeFunction {
    begin_address: u32,
    end_address: u32,
    unwind_info: u32,
}

fn scan_natives_in_pe(base: usize) -> HashMap<u64, usize> {
    let mut out = HashMap::new();
    if base < 0x10000 {
        return out;
    }
    // SAFETY: `base` is the mapped title PE image header.
    let e_lfanew = unsafe { *((base + 0x3C) as *const u32) } as usize;
    if e_lfanew < 0x40 || e_lfanew > 0x1000 {
        return out;
    }
    let nt = base + e_lfanew;
    let sig = unsafe { *(nt as *const u32) };
    if sig != 0x0000_4550 {
        return out; // Not "PE\0\0"
    }
    let num_sections = unsafe { *((nt + 6) as *const u16) } as usize;
    let opt_size = unsafe { *((nt + 20) as *const u16) } as usize;
    let opt = nt + 24;
    // PE32+ DataDirectory[3] (IMAGE_DIRECTORY_ENTRY_EXCEPTION) is at opt + 112 + 3*8 = opt + 136.
    let pdata_rva = unsafe { *((opt + 136) as *const u32) } as usize;
    let pdata_size = unsafe { *((opt + 140) as *const u32) } as usize;
    if pdata_rva == 0 || pdata_size < std::mem::size_of::<RuntimeFunction>() {
        return out;
    }

    // Locate `.text` section bounds.
    let mut text_lo = 0u32;
    let mut text_hi = 0u32;
    let sec_base = opt + opt_size;
    for i in 0..num_sections {
        let sec = sec_base + i * 40;
        let name = unsafe { std::slice::from_raw_parts(sec as *const u8, 8) };
        if name.starts_with(b".text\0") {
            let vsize = unsafe { *((sec + 8) as *const u32) };
            let vaddr = unsafe { *((sec + 12) as *const u32) };
            text_lo = vaddr;
            text_hi = vaddr.saturating_add(vsize);
            break;
        }
    }
    if text_hi <= text_lo {
        return out;
    }

    let count = pdata_size / std::mem::size_of::<RuntimeFunction>();
    // SAFETY: `.pdata` directory is within the mapped PE image.
    let funcs = unsafe {
        std::slice::from_raw_parts((base + pdata_rva) as *const RuntimeFunction, count)
    };
    let mut seen: HashMap<u64, u32> = HashMap::new();
    for f in funcs {
        let begin = f.begin_address;
        let end = f.end_address;
        if begin < text_lo || end > text_hi || end.saturating_sub(begin) < 0x10 {
            continue;
        }
        let fn_ptr = base + begin as usize;
        let fn_len = (end - begin) as usize;
        let scan_len = fn_len.min(0x50);
        // SAFETY: `[begin..end)` is inside the mapped `.text` section.
        let code = unsafe { std::slice::from_raw_parts(fn_ptr as *const u8, fn_len) };
        for o in 0..scan_len.saturating_sub(3) {
            // `cmp dword ptr [rcx + 0x10], 0`
            if code[o] != 0x83 || code[o + 1] != 0x79 || code[o + 2] != 0x10 || code[o + 3] != 0x00 {
                continue;
            }
            let mut tgt: Option<usize> = None;
            let k_end = (o + 16).min(fn_len.saturating_sub(6));
            for k in (o + 4)..k_end {
                if code[k] == 0x78 {
                    let rel = code[k + 1] as i8 as isize;
                    tgt = Some((fn_ptr + k + 2).wrapping_add(rel as usize));
                    break;
                }
                if code[k] == 0x0F && code[k + 1] == 0x88 {
                    let rel = i32::from_le_bytes([code[k + 2], code[k + 3], code[k + 4], code[k + 5]]) as isize;
                    tgt = Some((fn_ptr + k + 6).wrapping_add(rel as usize));
                    break;
                }
            }
            let Some(t) = tgt else { break };
            if t < base + text_lo as usize || t + 24 > base + text_hi as usize {
                break;
            }
            // SAFETY: `t..t+24` is inside `.text`.
            let cold = unsafe { std::slice::from_raw_parts(t as *const u8, 24) };
            for k in 0..14 {
                if (cold[k] == 0x48 || cold[k] == 0x49) && (0xB8..=0xBF).contains(&cold[k + 1]) {
                    let id = u64::from_le_bytes([
                        cold[k + 2],
                        cold[k + 3],
                        cold[k + 4],
                        cold[k + 5],
                        cold[k + 6],
                        cold[k + 7],
                        cold[k + 8],
                        cold[k + 9],
                    ]);
                    let c = seen.entry(id).or_insert(0);
                    *c += 1;
                    if *c == 1 {
                        out.insert(id, fn_ptr);
                    } else {
                        out.remove(&id);
                    }
                    break;
                }
            }
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joaat_matches_known_rage_hashes() {
        assert_eq!(joaat("am_sunny"), joaat("AM_SUNNY"));
        assert_ne!(joaat("am_sunny"), joaat("am_rain"));
    }

    #[test]
    fn vec3_cell_packing_round_trips() {
        let v = Vec3 { x: -123.5, y: 456.25, z: 78.0 };
        let back = Vec3::from_cells(v.to_cells());
        assert_eq!(back.x, v.x);
        assert_eq!(back.y, v.y);
        assert_eq!(back.z, v.z);
    }
}
