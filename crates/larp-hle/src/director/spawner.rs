//! Async GTA VI entity & inventory spawner (Vehicles + Weapons).
//!
//! Uses ViceHook/Kerosene's pattern-resolved `pin`/`unpin` strong-handle engine
//! helpers and MiniXS's exact `title_tls_index()` to invoke
//! `VI_CREATE_VEHICLE_ASYNC` (with 64-bit MurmurHash3 x64_128 model keys) and
//! `VI_GIVE_ITEM_TO_PED_ASYNC` (with verified GTA VI 1.0.2.1 weapon hashes and
//! `Fit::SwapRemove`) safely on the elected script thread, polling pinned tasks
//! across frames without blocking or requiring fibers.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use super::memory::{find_pattern_in_slice, parse_pattern};
use super::natives::{self, Entity, Vec3};

const K_VEHICLE_TASK: u64 = 0xB160_382E_3F59_FF92;
const K_GIVE_TASK: u64 = 0x8DD8_5191_8FCD_CCA4;
const N_CREATE_VEHICLE_ASYNC: u64 = 0xE964_9529_58DE_F7B3;
const N_GIVE_ITEM_TO_PED_ASYNC: u64 = 0xF6B9_0B9A_3B4F_8493;
const N_GET_ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;
const N_GET_OFFSET_IN_WORLD: u64 = 0x4F1E_D7B7_E766_0CD7;
const N_SET_PED_INTO_VEHICLE: u64 = 0x61E3_F9C2_08A4_F29D;
const N_GET_PED_AMMO_TYPE_FROM_WEAPON: u64 = 0xCD94_608B_8015_2C74;
const N_SET_PED_AMMO_BY_TYPE: u64 = 0xEE18_9281_A02E_1E0F;
const N_SET_CURRENT_PED_WEAPON: u64 = 0xAB68_83F3_5209_6D4D;

// Engine `pin` & `unpin` patterns (from ViceHook patterns.cpp, build-independent).
const PAT_PIN: &str = "41 57 41 56 41 54 56 57 53 48 83 EC 38 48 89 D7 8B 05 ? ? ? ?";
const PAT_UNPIN: &str = "41 57 41 56 41 54 56 57 53 48 83 EC 28 83 39 00 48 89 CE";

// Kerosene `VI_GIVE_ITEM_TO_PED_ASYNC` item-request cell constants:
// count=1 | (-1 << 32), reason=joaat("default") << 32, Fit::SwapRemove = 1 | (2 << 32).
const GIVE_COUNT_1: u64 = 1 | (0xFFFF_FFFFu64 << 32);
const GIVE_REASON_DEFAULT: u64 = 0xE4DF_46D5u64 << 32;
const GIVE_FIT_SWAP_REMOVE: u64 = 1 | (2u64 << 32);

/// Verified GTA VI 1.0.2.1 Assault Loadout (fills all 6 body/wheel slots:
/// 2 long guns, 2 handguns, 1 melee, 1 throwable).
pub const LEONIDA_WEAPONS: [(u32, &str, bool); 6] = [
    (0x5DD5_E66D, "Kozlov KZ-59", true),   // Long gun 1 (auto-equip)
    (0x298D_4E30, "Duke 556", false),      // Long gun 2
    (0x5875_B5DC, "Klose K17", false),     // Handgun 1
    (0xA96D_4140, "Scorpio Akulus", false), // Handgun 2
    (0x4969_611C, "Combat Knife", false),  // Melee
    (0xC24E_18BF, "Frag Grenade", false),  // Throwable
];

static GAME_BASE: AtomicUsize = AtomicUsize::new(0);
static GAME_SIZE: AtomicUsize = AtomicUsize::new(0);
static PIN_FN: AtomicUsize = AtomicUsize::new(0);
static UNPIN_FN: AtomicUsize = AtomicUsize::new(0);
static TLS_SLOT: AtomicUsize = AtomicUsize::new(usize::MAX);

type PinFn = unsafe extern "C" fn(*mut u64, *mut std::ffi::c_void);
type UnpinFn = unsafe extern "C" fn(*mut u64);

#[derive(Debug)]
enum TaskKind {
    Vehicle {
        label: String,
        warp_ped: Entity,
    },
    Weapon {
        label: String,
        ped: Entity,
        hash: u32,
        equip: bool,
    },
}

struct PinnedTask {
    holder: [u64; 4],
    frames_left: u32,
    kind: TaskKind,
}

static TASKS: Mutex<Vec<PinnedTask>> = Mutex::new(Vec::new());

/// GTA VI 64-bit model key: low 64 bits (`h1 + h2`) of MurmurHash3 x64_128 (seed 0)
/// of the lowercase model name (`vicehook/tools/spawnlist.py::name64`).
pub fn model_key64(name: &str) -> u64 {
    const C1: u64 = 0x87C3_7B91_1142_53D5;
    const C2: u64 = 0x4CF5_AD43_2745_937F;
    let lower = name.to_ascii_lowercase();
    let data = lower.as_bytes();
    let mut h1: u64 = 0;
    let mut h2: u64 = 0;

    let blocks = data.len() / 16;
    for i in 0..blocks {
        let off = i * 16;
        let k1 = u64::from_le_bytes(data[off..off + 8].try_into().unwrap());
        let k2 = u64::from_le_bytes(data[off + 8..off + 16].try_into().unwrap());

        h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 = h1
            .rotate_left(27)
            .wrapping_add(h2)
            .wrapping_mul(5)
            .wrapping_add(0x52DC_E729);

        h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 = h2
            .rotate_left(31)
            .wrapping_add(h1)
            .wrapping_mul(5)
            .wrapping_add(0x3849_5AB5);
    }

    let tail = &data[blocks * 16..];
    let mut k1_bytes = [0u8; 8];
    let mut k2_bytes = [0u8; 8];
    let n1 = tail.len().min(8);
    k1_bytes[..n1].copy_from_slice(&tail[..n1]);
    if tail.len() > 8 {
        let n2 = tail.len() - 8;
        k2_bytes[..n2].copy_from_slice(&tail[8..]);
    }
    let k1 = u64::from_le_bytes(k1_bytes);
    let k2 = u64::from_le_bytes(k2_bytes);
    if k2 != 0 {
        h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
    }
    if k1 != 0 {
        h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
    }

    let len = data.len() as u64;
    h1 ^= len;
    h2 ^= len;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    h1 = fmix64(h1);
    h2 = fmix64(h2);
    h1.wrapping_add(h2)
}

#[inline]
fn fmix64(mut k: u64) -> u64 {
    k ^= k >> 33;
    k = k.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    k ^= k >> 33;
    k = k.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    k ^ (k >> 33)
}

/// Resolves `pin` and `unpin` inside the mapped PE's executable sections.
pub fn init(base: usize, size: usize) {
    GAME_BASE.store(base, Ordering::Release);
    GAME_SIZE.store(size, Ordering::Release);
    if let Some(idx) = larp_loader::title_tls_index() {
        TLS_SLOT.store(idx as usize, Ordering::Release);
    }
    if base < 0x10000 || size < 0x1000 {
        return;
    }
    let pin = scan_exec_sections(base, PAT_PIN).unwrap_or(0);
    let unpin = scan_exec_sections(base, PAT_UNPIN).unwrap_or(0);
    PIN_FN.store(pin, Ordering::Release);
    UNPIN_FN.store(unpin, Ordering::Release);
    if pin != 0 && unpin != 0 {
        tracing::info!(
            pin = format_args!("0x{:X}", pin.saturating_sub(base)),
            unpin = format_args!("0x{:X}", unpin.saturating_sub(base)),
            tls_slot = TLS_SLOT.load(Ordering::Acquire),
            "[CBT] Director Mode async spawner ready (pin/unpin resolved)"
        );
    }
}

pub fn is_ready() -> bool {
    PIN_FN.load(Ordering::Acquire) != 0 && UNPIN_FN.load(Ordering::Acquire) != 0
}

/// Starts an async vehicle spawn in front of `ped` and pins the returned task.
pub fn start_spawn_vehicle(ped: Entity, model_id: &str, label: &str) -> Result<String, String> {
    if !is_ready() {
        return Err("Spawner unavailable: pin/unpin patterns not found".into());
    }
    let token = token_for(K_VEHICLE_TASK)
        .ok_or_else(|| "Vehicle task token not found in current script program".to_owned())?;

    // Compute spawn position 5.5m in front of player + player heading.
    let offset = Vec3 { x: 0.0, y: 5.5, z: 0.5 }.to_cells();
    let mut pos_ret = [0u64; 2];
    let pos = if natives::invoke_raw(
        N_GET_OFFSET_IN_WORLD,
        &mut [ped.a, ped.b, offset[0], offset[1]],
        &mut pos_ret,
    ) {
        Vec3::from_cells(pos_ret)
    } else {
        natives::get_entity_coords(ped).unwrap_or_default()
    };
    let mut head_ret = [0u64; 1];
    let heading = if natives::invoke_raw(N_GET_ENTITY_HEADING, &mut [ped.a, ped.b], &mut head_ret) {
        f32::from_bits(head_ret[0] as u32)
    } else {
        0.0f32
    };

    // Exact 14-cell block from GTA VI 1.0.2.1 (`vicehook/src/spawn.cpp:243`).
    let model_hash = model_key64(model_id);
    let pos_cells = pos.to_cells();
    let mut cells: [u64; 14] = [0; 14];
    cells[0] = model_hash;
    cells[3] = 0xFFFF_FFFF_0000_0000;
    cells[4] = pos_cells[0];
    cells[5] = pos_cells[1];
    cells[6] = heading.to_bits() as u64;
    cells[7] = 0x10100;
    cells[10] = 0xBF80_0000_0000_0000;
    cells[13] = token as u64;

    let mut ret = [0u64; 2];
    if !natives::invoke_raw(N_CREATE_VEHICLE_ASYNC, &mut cells, &mut ret) || ret[0] < 0x10000 {
        return Err(format!("Spawn {label}: create native returned no task"));
    }
    pin_task(
        ret[0],
        TaskKind::Vehicle {
            label: label.to_owned(),
            warp_ped: ped,
        },
    )?;
    Ok(format!("Spawning {label}..."))
}

/// Starts async give-item tasks for the verified 6-slot Leonida Assault Loadout.
pub fn start_give_all_weapons(ped: Entity) -> Result<String, String> {
    if !is_ready() {
        return Err("Weapon giver unavailable: pin/unpin patterns not found".into());
    }
    // Kerosene uses `K_VEHICLE_TASK` (always present in the script program's type table).
    let token = token_for(K_VEHICLE_TASK)
        .or_else(|| token_for(K_GIVE_TASK))
        .ok_or_else(|| "Give-item task token not found in current script program".to_owned())?;

    let mut queued = 0usize;
    for &(weapon_hash, label, equip) in &LEONIDA_WEAPONS {
        let mut cells: [u64; 10] = [
            ped.a,
            ped.b,
            0,
            0,
            weapon_hash as u64,
            GIVE_COUNT_1,
            GIVE_REASON_DEFAULT,
            GIVE_FIT_SWAP_REMOVE,
            0,
            token as u64,
        ];

        let mut ret = [0u64; 2];
        if natives::invoke_raw(N_GIVE_ITEM_TO_PED_ASYNC, &mut cells, &mut ret) && ret[0] >= 0x10000 {
            if pin_task(
                ret[0],
                TaskKind::Weapon {
                    label: label.to_owned(),
                    ped,
                    hash: weapon_hash,
                    equip,
                },
            )
            .is_ok()
            {
                queued += 1;
            }
        }
    }
    if queued == 0 {
        Err("Give Weapons: no tasks accepted".into())
    } else {
        Ok(format!("Equipping {queued} Leonida weapons..."))
    }
}

static UNLOCK_WATCH: Mutex<Vec<(Entity, u32)>> = Mutex::new(Vec::new());

/// Polls all in-flight pinned tasks once per script frame, unpinning completed
/// ones, warping into newly spawned vehicles, and filling ammo on new weapons.
pub fn poll_tasks() -> Option<String> {
    // Re-apply No-Key unlock & tracker removal 1s and 4s after spawn in case
    // the game re-arms the immobilizer on the vehicle's first frames.
    if let Ok(mut watch) = UNLOCK_WATCH.lock() {
        watch.retain_mut(|(veh, frames)| {
            if *frames == 0 {
                let _ = natives::unlock_vehicle_no_key(*veh);
                let _ = natives::remove_vehicle_tracker(*veh);
                false
            } else {
                *frames -= 1;
                true
            }
        });
    }

    let mut guard = TASKS.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_empty() {
        return None;
    }
    let mut status = None;
    let mut i = 0;
    while i < guard.len() {
        let done_entity = {
            let t = &mut guard[i];
            let handle = t.holder[0] as u32;
            let obj = resolve_strong(handle);
            let mut q = [0u64; 8];
            let st = if obj >= 0x10000 && read_bytes(obj, &mut q) {
                (q[2] >> 16) & 0xFF
            } else {
                0
            };
            if st >= 5 {
                let unpin_addr = UNPIN_FN.load(Ordering::Acquire);
                if unpin_addr != 0 {
                    // SAFETY: task reached terminal status (>= 5), safe to unpin.
                    let unpin: UnpinFn = unsafe { std::mem::transmute(unpin_addr) };
                    unsafe { unpin(t.holder.as_mut_ptr()) };
                }
                if st != 5 || q[4] != 0 {
                    Some(Err(st))
                } else {
                    Some(Ok(Entity { a: q[5], b: q[6] }))
                }
            } else {
                t.frames_left = t.frames_left.saturating_sub(1);
                None
            }
        };

        if let Some(res) = done_entity {
            let finished = guard.remove(i);
            match (finished.kind, res) {
                (TaskKind::Vehicle { label, warp_ped }, Ok(veh)) if veh.valid() => {
                    // Unlock doors, clear Key Cloner immobilizer bits, and strip trackers.
                    let _ = natives::unlock_vehicle_no_key(veh);
                    let _ = natives::remove_vehicle_tracker(veh);
                    if let Ok(mut watch) = UNLOCK_WATCH.lock() {
                        watch.push((veh, 30));
                        watch.push((veh, 120));
                    }
                    // Warp player directly into driver seat (-1).
                    let _ = natives::invoke_raw(
                        N_SET_PED_INTO_VEHICLE,
                        &mut [warp_ped.a, warp_ped.b, veh.a, veh.b, (-1i32) as u32 as u64],
                        &mut [],
                    );
                    status = Some(format!("Spawned {label} (unlocked & tracker-free)!"));
                }
                (TaskKind::Vehicle { label, .. }, _) => {
                    status = Some(format!("Spawn {label} refused by engine"));
                }
                (TaskKind::Weapon { label, ped, hash, equip }, Ok(_)) => {
                    fill_weapon_ammo(ped, hash);
                    if equip {
                        let _ = natives::invoke_raw(
                            N_SET_CURRENT_PED_WEAPON,
                            &mut [ped.a, ped.b, hash as u64, 1, 0, 0, 0, 0],
                            &mut [],
                        );
                    }
                    status = Some(format!("Equipped {label}!"));
                }
                (TaskKind::Weapon { .. }, Err(_)) => {}
            }
        } else if guard[i].frames_left == 0 {
            // Never unpin an unfinished task (would corrupt GC heap); stop polling it.
            guard.remove(i);
        } else {
            i += 1;
        }
    }
    status
}

fn fill_weapon_ammo(ped: Entity, weapon_hash: u32) {
    let mut ammo_ret = [0u64; 1];
    if natives::invoke_raw(
        N_GET_PED_AMMO_TYPE_FROM_WEAPON,
        &mut [ped.a, ped.b, weapon_hash as u64],
        &mut ammo_ret,
    ) {
        let ammo_type = ammo_ret[0] as u32;
        if ammo_type != 0 {
            let _ = natives::invoke_raw(
                N_SET_PED_AMMO_BY_TYPE,
                &mut [ped.a, ped.b, ammo_type as u64, 9999, 0],
                &mut [],
            );
        }
    }
}

fn pin_task(task: u64, kind: TaskKind) -> Result<(), String> {
    if !is_readable_range(task as usize, 0x40) {
        return Err("Task pointer unreadable".into());
    }
    let pin_addr = PIN_FN.load(Ordering::Acquire);
    if pin_addr == 0 {
        return Err("pin helper unavailable".into());
    }
    let mut holder = [0u64; 4];
    // SAFETY: `pin_addr` is the pattern-verified strong-handle `pin(holder, obj)` helper.
    let pin: PinFn = unsafe { std::mem::transmute(pin_addr) };
    unsafe { pin(holder.as_mut_ptr(), task as *mut std::ffi::c_void) };
    if (holder[0] as u32) == 0 {
        return Err("Engine could not pin async task".into());
    }
    let mut guard = TASKS.lock().unwrap_or_else(|e| e.into_inner());
    guard.push(PinnedTask {
        holder,
        frames_left: 300,
        kind,
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// Game TLS block & script program token lookup (`vicehook/src/spawn.cpp`)
// ---------------------------------------------------------------------------

#[cfg(target_arch = "x86_64")]
fn read_gs_qword(offset: u32) -> u64 {
    let val: u64;
    // SAFETY: reading TEB TLS array pointer at `gs:[0x58]` on Windows x86_64.
    unsafe {
        std::arch::asm!(
            "mov {}, gs:[{:e}]",
            out(reg) val,
            in(reg) offset,
            options(nostack, pure, readonly)
        );
    }
    val
}

fn tls_block_at(slot: usize) -> Option<usize> {
    #[cfg(target_arch = "x86_64")]
    {
        let arr = read_gs_qword(0x58) as usize;
        if arr < 0x10000 {
            return None;
        }
        let mut blk = 0u64;
        if read_bytes((arr + slot * 8) as u64, &mut blk) && blk >= 0x10000 {
            Some(blk as usize)
        } else {
            None
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = slot;
        None
    }
}

fn in_game(p: u64) -> bool {
    let base = GAME_BASE.load(Ordering::Acquire) as u64;
    let size = GAME_SIZE.load(Ordering::Acquire) as u64;
    base != 0 && p >= base && p < base.saturating_add(size)
}

fn program_via(slot: usize) -> Option<u64> {
    let blk = tls_block_at(slot)?;
    let mut ctx = 0u64;
    let mut vt = 0u64;
    let mut f4 = 0u64;
    if !read_bytes((blk + 0x1478) as u64, &mut ctx)
        || ctx < 0x10000
        || !read_bytes(ctx, &mut vt)
        || !in_game(vt)
        || !read_bytes(vt + 0x20, &mut f4)
        || !in_game(f4)
    {
        return None;
    }
    // SAFETY: `vt` and `f4` lie inside the mapped title image; returns the active script program.
    let get_prog: unsafe extern "C" fn(u64) -> u64 = unsafe { std::mem::transmute(f4 as usize) };
    let prog = unsafe { get_prog(ctx) };
    let mut count = 0u32;
    let mut tab = 0u64;
    if prog < 0x10000
        || !read_bytes(prog + 0x144, &mut count)
        || count == 0
        || !read_bytes(prog + 0x148, &mut tab)
        || !is_readable_range(tab as usize, 24)
    {
        return None;
    }
    Some(prog)
}

fn current_script_program() -> Option<u64> {
    if let Some(idx) = larp_loader::title_tls_index() {
        let idx = idx as usize;
        if let Some(p) = program_via(idx) {
            TLS_SLOT.store(idx, Ordering::Release);
            return Some(p);
        }
    }
    let cached = TLS_SLOT.load(Ordering::Acquire);
    if cached != usize::MAX {
        if let Some(p) = program_via(cached) {
            return Some(p);
        }
    }
    for k in 0..128 {
        if let Some(p) = program_via(k) {
            TLS_SLOT.store(k, Ordering::Release);
            return Some(p);
        }
    }
    None
}

fn token_for(type_hash: u64) -> Option<u32> {
    let prog = current_script_program()?;
    let mut tab = 0u64;
    let mut count = 0u32;
    if !read_bytes(prog + 0x148, &mut tab) || !read_bytes(prog + 0x144, &mut count) {
        return None;
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RangeEntry {
        module: u64,
        _unk: u64,
        base: u32,
        end: u32,
    }
    for i in 0..count.min(64) {
        let mut e = RangeEntry::default();
        let mut recs = 0u64;
        if !read_bytes(tab + (i as u64) * 24, &mut e) || !read_bytes(e.module + 0x30, &mut recs) {
            continue;
        }
        if recs < 0x10000 || e.end <= e.base {
            continue;
        }
        let n = (e.end - e.base).min(65536);
        for k in 0..n {
            let mut h = 0u64;
            if !read_bytes(recs + (k as u64) * 136 + 0x10, &mut h) {
                break;
            }
            if h == type_hash {
                return Some(e.base + k);
            }
        }
    }
    None
}

fn resolve_strong(handle: u32) -> u64 {
    let slot = larp_loader::title_tls_index()
        .map(|i| i as usize)
        .unwrap_or_else(|| TLS_SLOT.load(Ordering::Acquire));
    if slot == usize::MAX {
        return 0;
    }
    let Some(blk) = tls_block_at(slot) else {
        return 0;
    };
    let mut ctx = 0u64;
    let mut slots = 0u64;
    let mut stride = 0u32;
    if !read_bytes((blk + 0x1470) as u64, &mut ctx)
        || ctx < 0x10000
        || !read_bytes(ctx + 0x1610, &mut slots)
        || !read_bytes(ctx + 0x161C, &mut stride)
        || stride == 0
    {
        return 0;
    }
    let idx = ((handle >> 4) & 0x00FF_FFFF) as u64;
    let mut val = 0u64;
    if read_bytes(slots + idx * (stride as u64), &mut val) {
        val & 0x00FF_FFFF_FFFF_FFFF
    } else {
        0
    }
}

fn scan_exec_sections(base: usize, pat_str: &str) -> Option<usize> {
    let pat = parse_pattern(pat_str)?;
    let e_lfanew = unsafe { *((base + 0x3C) as *const u32) } as usize;
    let nt = base + e_lfanew;
    if unsafe { *(nt as *const u32) } != 0x0000_4550 {
        return None;
    }
    let num_sections = unsafe { *((nt + 6) as *const u16) } as usize;
    let opt_size = unsafe { *((nt + 20) as *const u16) } as usize;
    let sec_base = nt + 24 + opt_size;
    let mut found: Option<usize> = None;
    for i in 0..num_sections {
        let sec = sec_base + i * 40;
        let chars = unsafe { *((sec + 36) as *const u32) };
        if (chars & 0x2000_0000) == 0 {
            continue; // Not IMAGE_SCN_MEM_EXECUTE
        }
        let vsize = unsafe { *((sec + 8) as *const u32) } as usize;
        let vaddr = unsafe { *((sec + 12) as *const u32) } as usize;
        let lo = base + vaddr;
        if vsize < pat.len() || !is_readable_range(lo, vsize) {
            continue;
        }
        // SAFETY: executable section verified readable.
        let slice = unsafe { std::slice::from_raw_parts(lo as *const u8, vsize) };
        if let Some(off) = find_pattern_in_slice(slice, &pat) {
            if found.is_some() {
                return None; // Ambiguous
            }
            found = Some(lo + off);
        }
    }
    found
}

fn is_readable_range(addr: usize, len: usize) -> bool {
    if addr < 0x10000 || len == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
        };
        let end = addr.saturating_add(len);
        let mut q = addr;
        while q < end {
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let got = unsafe {
                VirtualQuery(
                    q as *const _,
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if got == 0 || mbi.State != MEM_COMMIT || (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0 {
                return false;
            }
            let next = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
            if next <= q {
                return false;
            }
            q = next;
        }
        true
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn read_bytes<T: Copy>(addr: u64, out: &mut T) -> bool {
    if !is_readable_range(addr as usize, std::mem::size_of::<T>()) {
        return false;
    }
    // SAFETY: `is_readable_range` verified committed readable pages covering `T`.
    *out = unsafe { (addr as *const T).read_unaligned() };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_key64_matches_known_gta6_hashes() {
        assert_eq!(model_key64("player_story000_00"), 0x6B13_B6B4_3F95_9856);
        assert_eq!(model_key64("prop_am_gurney_01a"), 0x69A9_0EE1_8852_48A2);
        assert_eq!(model_key64("banshee"), 0x4892_BE1F_9E76_DE37);
        assert_eq!(
            model_key64("a_f_m_aa_corporate_formal_mixed_high_00"),
            0x05FE_32FB_3876_D61D
        );
    }
}
