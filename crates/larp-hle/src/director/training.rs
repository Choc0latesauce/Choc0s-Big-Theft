//! Native GTA VI 1.0.2.1 Character Training / Fitness Stats editor
//! (`ScriptCharacterPhysique` in the story VM arena).
//!
//! Directly updates Jason's and Lucia's real Strength, Cardio, and Focus levels
//! (shown in the phone's Fitness app), syncs the corresponding `STATS::STAT_ID`
//! counters, and applies the Muscle (`29`), Max Health (`30`), and Max Stamina
//! (`31`) character attribute rewards.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::natives::{self, Entity};

const ARENA_BASE_RVA: usize = 0x0ABC_E178;
const ARENA_SIZE_RVA: usize = 0x0ABC_E1B0;
const MAP_TYPE_RVA: usize = 0x0ABC_4750;

const CHARACTERS: [u32; 2] = [0x072B_3FF4, 0xD058_819F]; // Jason, Lucia
const SCOPES: [u32; 2] = [0x2535_0E5C, 0xB363_4B85]; // Jason, Lucia

const N_STAT_ID_IS_VALID: u64 = 0xE368_BC00_3B70_1E68;
const N_STAT_ID_GET_INT: u64 = 0x37FD_10C1_8980_43D5;
const N_STAT_ID_SET_INT: u64 = 0x6A19_A111_5B22_0A20;

const N_GET_CHARACTER_ID: u64 = 0x0CDE_8ACB_5D22_736D;
const N_GET_CHAR_ATTR: u64 = 0x5BEA_2E0B_9957_1F5A;
const N_SET_CHAR_ATTR: u64 = 0xC944_1974_E6FA_0BD7;

const ATTR_MUSCLE: i32 = 29;
const ATTR_MAX_HEALTH: i32 = 30;
const ATTR_MAX_STAMINA: i32 = 31;

static GAME_BASE: AtomicUsize = AtomicUsize::new(0);

pub fn init(base: usize) {
    GAME_BASE.store(base, Ordering::Release);
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct SkillVal {
    level: i32,
    points: i32,
    sessions: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Record {
    character: u32,
    body: i32,
    weight: i32,
    weight_points: i32,
    weight_change: f32,
    strength: SkillVal,
    cardio: SkillVal,
    focus_level: i32,
    focus_points: i32,
    update_stamp: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MapHeader {
    kind: usize,
    count: u32,
    capacity: u32,
    stride: usize,
    flags: usize,
    descriptor: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    bucket: u64,
    key: u64,
    owner: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Owner {
    prefix: [u8; 12],
    character: u32,
    index: u32,
    scope: u32,
    other_fields: [u8; 56],
    physique: usize,
}

#[derive(Clone, Copy)]
struct Arena {
    base: usize,
    size: usize,
    map_type: usize,
}

impl Arena {
    fn contains(&self, p: usize, n: usize) -> bool {
        p >= self.base && n <= self.size && (p - self.base) <= (self.size - n)
    }
}

fn current_arena(image: usize) -> Option<Arena> {
    if image < 0x10000 {
        return None;
    }
    let mut base = 0usize;
    let mut size = 0usize;
    if !read_val(image + ARENA_BASE_RVA, &mut base)
        || !read_val(image + ARENA_SIZE_RVA, &mut size)
        || base < 0x10000
        || !(4096..=(64 * 1024 * 1024)).contains(&size)
        || base.checked_add(size).is_none()
    {
        return None;
    }
    if !is_rw_private_or_mapped(base, size) {
        return None;
    }
    Some(Arena {
        base,
        size,
        map_type: image + MAP_TYPE_RVA,
    })
}

fn resolve_physique(arena: &Arena, map_addr: usize, slot: u32, who: usize) -> Option<(usize, Record)> {
    let mut h = MapHeader {
        kind: 0,
        count: 0,
        capacity: 0,
        stride: 0,
        flags: 0,
        descriptor: 0,
    };
    if !arena.contains(map_addr, std::mem::size_of::<MapHeader>())
        || !read_val(map_addr, &mut h)
        || h.kind != arena.map_type
        || h.stride != std::mem::size_of::<Entry>()
        || h.count == 0
        || h.count > h.capacity
        || h.capacity > 256
        || slot >= h.capacity
        || !arena.contains(
            map_addr,
            std::mem::size_of::<MapHeader>() + (h.capacity as usize) * std::mem::size_of::<Entry>(),
        )
    {
        return None;
    }
    let mut e = Entry {
        bucket: 0,
        key: 0,
        owner: 0,
    };
    let entry_addr = map_addr + std::mem::size_of::<MapHeader>() + (slot as usize) * std::mem::size_of::<Entry>();
    if !read_val(entry_addr, &mut e) || e.key != u64::from(CHARACTERS[who]) {
        return None;
    }
    let mut owner = Owner {
        prefix: [0; 12],
        character: 0,
        index: 0,
        scope: 0,
        other_fields: [0; 56],
        physique: 0,
    };
    if !arena.contains(e.owner, std::mem::size_of::<Owner>())
        || !read_val(e.owner, &mut owner)
        || owner.character != CHARACTERS[who]
        || owner.index != who as u32
        || owner.scope != SCOPES[who]
        || !arena.contains(owner.physique, std::mem::size_of::<usize>() + std::mem::size_of::<Record>())
    {
        return None;
    }
    let field = owner.physique + std::mem::size_of::<usize>();
    let mut r: Record = unsafe { std::mem::zeroed() };
    if !read_val(field, &mut r) || r.character != CHARACTERS[who] {
        return None;
    }
    let max_str = if who == 1 { 4 } else { 3 };
    if !(0..=max_str).contains(&r.strength.level)
        || !(0..=3).contains(&r.cardio.level)
        || !(0..=3).contains(&r.weight)
        || !(0..=3).contains(&r.focus_level)
        || r.body < 0
        || r.body > 4 * max_str + 3
    {
        return None;
    }
    Some((field, r))
}

fn find_physique_records(arena: &Arena) -> [Option<(usize, Record)>; 2] {
    let mut found: [Option<(usize, Record)>; 2] = [None, None];
    let mut offset = 0usize;
    let step = std::mem::size_of::<usize>();
    let mut chunk = vec![0usize; 0x10000 / step];

    while offset < arena.size {
        let bytes = (arena.size - offset).min(chunk.len() * step);
        let words = bytes / step;
        let start = arena.base + offset;
        // SAFETY: entire arena range verified committed RW above.
        unsafe {
            std::ptr::copy_nonoverlapping(start as *const usize, chunk.as_mut_ptr(), words);
        }
        for (i, &word) in chunk[..words].iter().enumerate() {
            if word != arena.map_type {
                continue;
            }
            let map_addr = start + i * step;
            let mut h = MapHeader {
                kind: 0,
                count: 0,
                capacity: 0,
                stride: 0,
                flags: 0,
                descriptor: 0,
            };
            if !arena.contains(map_addr, std::mem::size_of::<MapHeader>())
                || !read_val(map_addr, &mut h)
                || h.kind != arena.map_type
                || h.stride != std::mem::size_of::<Entry>()
                || h.count == 0
                || h.count > h.capacity
                || h.capacity > 256
            {
                continue;
            }
            for slot in 0..h.capacity {
                for who in 0..2 {
                    if let Some(hit) = resolve_physique(arena, map_addr, slot, who) {
                        found[who] = Some(hit);
                    }
                }
            }
            if found[0].is_some() && found[1].is_some() {
                return found;
            }
        }
        offset += bytes;
    }
    found
}

fn sync_stat_int(who: usize, skill_hash: u32, level: i32) {
    #[repr(C, align(16))]
    struct StatKey([u32; 4]);
    let key = StatKey([0x29BF_0DEE, skill_hash, SCOPES[who], !0u32]);
    let key_ptr = (&key as *const StatKey) as u64;
    let mut valid = [0u64; 1];
    if !natives::invoke_raw(N_STAT_ID_IS_VALID, &mut [key_ptr], &mut valid) || valid[0] == 0 {
        return;
    }
    let mut cur = 0i64;
    let cur_ptr = (&mut cur as *mut i64) as u64;
    let mut got = [0u64; 1];
    if natives::invoke_raw(N_STAT_ID_GET_INT, &mut [key_ptr, cur_ptr], &mut got)
        && got[0] != 0
        && (cur as i32) != level
    {
        let _ = natives::invoke_raw(N_STAT_ID_SET_INT, &mut [key_ptr, level as u32 as u64], &mut []);
    }
}

fn sync_character_rewards(who: usize, ped: Entity, str_delta: i32, cardio_delta: i32) {
    let mut cid_ret = [0u64; 1];
    if !natives::invoke_raw(N_GET_CHARACTER_ID, &mut [u64::from(CHARACTERS[who])], &mut cid_ret) {
        return;
    }
    let cid = cid_ret[0] as i32;
    if cid < 0 {
        return;
    }
    // Set Muscle attribute (29) to 100 on the character record.
    let _ = natives::invoke_raw(
        N_SET_CHAR_ATTR,
        &mut [cid as u32 as u64, ATTR_MUSCLE as u32 as u64, 100],
        &mut [],
    );

    // Apply +10 per regular Strength/Cardio level gained to Max Health (30) & Max Stamina (31).
    for (attr, delta) in [(ATTR_MAX_HEALTH, str_delta), (ATTR_MAX_STAMINA, cardio_delta)] {
        if delta <= 0 {
            continue;
        }
        let mut old_ret = [0u64; 1];
        if natives::invoke_raw(
            N_GET_CHAR_ATTR,
            &mut [cid as u32 as u64, attr as u32 as u64],
            &mut old_ret,
        ) {
            let old = old_ret[0] as i32;
            if (1..=1000).contains(&old) {
                let next = (old + delta * 10).clamp(100, 1000);
                let _ = natives::invoke_raw(
                    N_SET_CHAR_ATTR,
                    &mut [cid as u32 as u64, attr as u32 as u64, next as u32 as u64],
                    &mut [],
                );
                let _ = natives::set_attribute_base_rank(ped, attr, next);
            }
        }
    }
}

/// Maxes Strength, Cardio, and Focus in `ScriptCharacterPhysique` for Jason and
/// Lucia (as shown in the Fitness app), syncing `STATS::STAT_ID` and character
/// attribute rewards. Returns how many characters were updated (`0..=2`).
pub fn max_character_training(ped: Entity) -> usize {
    let image = GAME_BASE.load(Ordering::Acquire);
    let Some(arena) = current_arena(image) else {
        return 0;
    };
    let records = find_physique_records(&arena);
    let mut updated = 0usize;

    for (who, entry) in records.into_iter().enumerate() {
        let Some((field, rec)) = entry else { continue };
        let max_str = if who == 1 { 4 } else { 3 };
        let target_str = SkillVal {
            level: max_str,
            points: rec.strength.points.max(0),
            sessions: 0,
        };
        let target_cardio = SkillVal {
            level: 3,
            points: rec.cardio.points.max(0),
            sessions: 0,
        };
        let target_body = (4 * max_str + rec.weight).min(16);

        let str_delta = 3 - rec.strength.level.min(3);
        let cardio_delta = 3 - rec.cardio.level.min(3);

        // Write Strength, Body shape, Cardio, and Focus level into ScriptCharacterPhysique.
        let mut ok = true;
        if rec.strength != target_str {
            ok &= write_val(field + std::mem::offset_of!(Record, strength), target_str);
        }
        if rec.body != target_body {
            ok &= write_val(field + std::mem::offset_of!(Record, body), target_body);
        }
        if rec.cardio != target_cardio {
            ok &= write_val(field + std::mem::offset_of!(Record, cardio), target_cardio);
        }
        if rec.focus_level != 3 {
            ok &= write_val(field + std::mem::offset_of!(Record, focus_level), 3i32);
        }

        if ok {
            sync_stat_int(who, 0xBA36_579A, max_str); // Strength
            sync_stat_int(who, 0x151F_A137, 3);       // Cardio
            sync_stat_int(who, 0xE391_E9E5, 3);       // Focus
            sync_character_rewards(who, ped, str_delta, cardio_delta);
            updated += 1;
        }
    }
    updated
}

fn is_rw_private_or_mapped(addr: usize, len: usize) -> bool {
    if addr < 0x10000 || len == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_MAPPED, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE,
            PAGE_WRITECOPY, VirtualQuery,
        };
        let end = addr.saturating_add(len);
        let mut cursor = addr;
        while cursor < end {
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let got = unsafe {
                VirtualQuery(
                    cursor as *const _,
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if got == 0
                || mbi.State != MEM_COMMIT
                || (mbi.Type != MEM_PRIVATE && mbi.Type != MEM_MAPPED)
                || (mbi.Protect != PAGE_READWRITE && mbi.Protect != PAGE_WRITECOPY)
            {
                return false;
            }
            let next = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
            if next <= cursor {
                return false;
            }
            cursor = next;
        }
        true
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn read_val<T: Copy>(addr: usize, out: &mut T) -> bool {
    if addr < 0x10000 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut got = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                addr as *const _,
                (out as *mut T).cast(),
                std::mem::size_of::<T>(),
                &mut got,
            )
        };
        ok != 0 && got == std::mem::size_of::<T>()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn write_val<T: Copy>(addr: usize, val: T) -> bool {
    if addr < 0x10000 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut written = 0usize;
        let ok = unsafe {
            WriteProcessMemory(
                GetCurrentProcess(),
                addr as *mut _,
                (&val as *const T).cast(),
                std::mem::size_of::<T>(),
                &mut written,
            )
        };
        ok != 0 && written == std::mem::size_of::<T>()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physique_abi_layout_matches_xbox_1021() {
        assert_eq!(std::mem::size_of::<SkillVal>(), 12);
        assert_eq!(std::mem::offset_of!(Record, strength), 20);
        assert_eq!(std::mem::offset_of!(Record, cardio), 32);
        assert_eq!(std::mem::offset_of!(Record, focus_level), 44);
        assert_eq!(std::mem::size_of::<MapHeader>(), 40);
        assert_eq!(std::mem::size_of::<Entry>(), 24);
        assert_eq!(std::mem::offset_of!(Owner, physique), 0x50);
    }
}
