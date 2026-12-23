//! Safe guest-memory & pattern-scanner bridge for Vice Director.
//!
//! Reads/writes guest RAM only through `VirtualQuery`-verified addresses so
//! unresolved or stale offsets can never fault the title. All RVAs, pointer
//! chains, and IDA-style AOB byte signatures live in an editable
//! `cheats-offsets.toml` file beside `MiniXS.exe` (overridable via
//! `LARP_CHEATS_OFFSETS`) and can be reloaded live in-game without restarting.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One configured cheat target in `cheats-offsets.toml`.
#[derive(Debug, Clone, Default)]
pub struct OffsetEntry {
    /// Static RVA relative to the mapped title image base (`0x...`), if known.
    pub rva: Option<usize>,
    /// Optional IDA-style byte pattern (`"48 8B 05 ? ? ? ? 48 85 C0"`).
    pub pattern: Option<String>,
    /// Byte offset inside the matched pattern to the 32-bit RIP-relative displacement.
    pub rip_offset: usize,
    /// Total instruction length for RIP-relative resolution (`match_addr + rip_len + rel32`).
    pub rip_len: usize,
    /// Multi-level pointer chain offsets applied after resolving the base address.
    pub offsets: Vec<usize>,
}

/// Saved 3D world position for Teleport User Locations 1..5.
#[derive(Debug, Clone, Copy, Default)]
pub struct SavedPos {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub set: bool,
}

/// Runtime guest memory bridge holding image bounds, loaded offsets, and
/// resolved addresses.
#[derive(Debug, Clone)]
pub struct MemoryBridge {
    pub image_base: usize,
    pub image_size: usize,
    pub image_hash: String,
    pub offsets_path: PathBuf,
    pub locations_path: PathBuf,
    pub entries: BTreeMap<String, OffsetEntry>,
    pub resolved: BTreeMap<String, usize>,
    pub locations: [SavedPos; 5],
}

impl Default for MemoryBridge {
    fn default() -> Self {
        let dir = default_config_dir();
        Self {
            image_base: 0,
            image_size: 0,
            image_hash: String::new(),
            offsets_path: dir.join("cheats-offsets.toml"),
            locations_path: dir.join("cheats-locations.toml"),
            entries: BTreeMap::new(),
            resolved: BTreeMap::new(),
            locations: [SavedPos::default(); 5],
        }
    }
}

fn default_config_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("LARP_CHEATS_OFFSETS") {
        let p = PathBuf::from(p);
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                return parent.to_path_buf();
            }
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

impl MemoryBridge {
    /// Initializes the bridge with the mapped title PE image base/size and
    /// loads (or creates) `cheats-offsets.toml` + `cheats-locations.toml`.
    pub fn init(&mut self, base: usize, size: usize, hash: &str) {
        self.image_base = base;
        self.image_size = size;
        self.image_hash = hash.to_owned();
        if let Some(explicit) = std::env::var_os("LARP_CHEATS_OFFSETS") {
            let p = PathBuf::from(explicit);
            self.offsets_path = p;
        }
        self.ensure_default_offsets_file();
        self.reload_offsets();
        self.load_locations();
    }

    /// Writes a cleanly documented template `cheats-offsets.toml` if none exists.
    pub fn ensure_default_offsets_file(&self) {
        if self.offsets_path.exists() {
            return;
        }
        if let Some(parent) = self.offsets_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&self.offsets_path, DEFAULT_OFFSETS_TOML);
    }

    /// Reloads `cheats-offsets.toml` live from disk and resolves all static RVAs
    /// and AOB byte patterns against the mapped title image.
    pub fn reload_offsets(&mut self) -> (usize, usize) {
        self.entries.clear();
        self.resolved.clear();
        if let Ok(text) = std::fs::read_to_string(&self.offsets_path) {
            self.entries = parse_offsets_toml(&text);
        }
        let total = self.entries.len();
        let mut found = 0usize;
        let keys: Vec<String> = self.entries.keys().cloned().collect();
        for key in keys {
            if let Some(addr) = self.resolve_entry_base(&key) {
                self.resolved.insert(key, addr);
                found += 1;
            }
        }
        (found, total)
    }

    /// Returns whether `key` currently resolves to a valid readable/writable guest address.
    pub fn is_ready(&self, key: &str) -> bool {
        self.resolve_chain(key).is_some()
    }

    /// Resolves the static base address (via RVA or AOB pattern) for `key`.
    fn resolve_entry_base(&self, key: &str) -> Option<usize> {
        let entry = self.entries.get(key)?;
        if self.image_base == 0 {
            return None;
        }
        if let Some(rva) = entry.rva {
            if rva > 0 {
                return Some(self.image_base.saturating_add(rva));
            }
        }
        if let Some(pat_str) = entry.pattern.as_deref() {
            let pat = parse_pattern(pat_str)?;
            if !pat.is_empty() && self.image_size > pat.len() {
                let hit = scan_image_safe(self.image_base, self.image_size, &pat)?;
                if entry.rip_len > 0 && entry.rip_offset + 4 <= entry.rip_len {
                    let rel = read_val::<i32>(hit + entry.rip_offset)?;
                    let target = (hit + entry.rip_len).wrapping_add(rel as isize as usize);
                    return Some(target);
                }
                return Some(hit);
            }
        }
        None
    }

    /// Follows the multi-level pointer chain for `key` safely via `VirtualQuery`.
    pub fn resolve_chain(&self, key: &str) -> Option<usize> {
        let entry = self.entries.get(key)?;
        let mut addr = *self.resolved.get(key)?;
        if entry.offsets.is_empty() {
            return is_readable(addr, 1).then_some(addr);
        }
        for (i, &off) in entry.offsets.iter().enumerate() {
            let ptr = read_val::<usize>(addr)?;
            if ptr < 0x10000 {
                return None;
            }
            addr = ptr.checked_add(off)?;
            if i + 1 < entry.offsets.len() && !is_readable(addr, std::mem::size_of::<usize>()) {
                return None;
            }
        }
        is_readable(addr, 1).then_some(addr)
    }

    pub fn read<T: Copy>(&self, key: &str) -> Option<T> {
        let addr = self.resolve_chain(key)?;
        read_val::<T>(addr)
    }

    pub fn write<T: Copy>(&self, key: &str, value: T) -> bool {
        let Some(addr) = self.resolve_chain(key) else {
            return false;
        };
        write_val::<T>(addr, value)
    }

    /// Runs a diagnostic pattern scan across the mapped PE image for all
    /// configured patterns + common RAGE x64 signatures and writes a report
    /// to `cheats-scan-report.txt` beside `cheats-offsets.toml`.
    pub fn run_diagnostic_scan(&mut self) -> (usize, PathBuf) {
        let (found, total) = self.reload_offsets();
        let report_path = self
            .offsets_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("cheats-scan-report.txt");

        let mut out = String::new();
        out.push_str("# Vice Director — Diagnostic Signature & Offset Scan Report\n");
        out.push_str(&format!(
            "image_base = 0x{:X}\nimage_size = 0x{:X}\nimage_hash = {}\nresolved   = {} / {}\n\n",
            self.image_base, self.image_size, self.image_hash, found, total
        ));

        out.push_str("## Configured Entries (cheats-offsets.toml)\n");
        for (k, entry) in &self.entries {
            let status = match self.resolved.get(k) {
                Some(&addr) => {
                    let rva = addr.saturating_sub(self.image_base);
                    let chain = if self.resolve_chain(k).is_some() { "READY" } else { "BASE_OK_CHAIN_NULL" };
                    format!("{chain} (rva=0x{rva:X}, addr=0x{addr:X})")
                }
                None => {
                    if entry.rva.is_some() || entry.pattern.is_some() {
                        "NOT_FOUND".to_owned()
                    } else {
                        "UNSET".to_owned()
                    }
                }
            };
            out.push_str(&format!("  {k:<26} = {status}\n"));
        }

        // Probe built-in RAGE x64 heuristic patterns (non-destructive read-only scan).
        out.push_str("\n## Built-in RAGE x64 Heuristic Probes\n");
        let mut extra_hits = 0usize;
        for &(name, pat_str, rip_off, rip_len) in BUILTIN_RAGE_PROBES {
            if let Some(pat) = parse_pattern(pat_str) {
                if self.image_base != 0 && self.image_size > pat.len() {
                    if let Some(hit) = scan_image_safe(self.image_base, self.image_size, &pat) {
                        extra_hits += 1;
                        let hit_rva = hit.saturating_sub(self.image_base);
                        let target_info = if rip_len > 0 {
                            read_val::<i32>(hit + rip_off)
                                .map(|rel| {
                                    let t = (hit + rip_len).wrapping_add(rel as isize as usize);
                                    format!(" -> rip_rva=0x{:X}", t.saturating_sub(self.image_base))
                                })
                                .unwrap_or_default()
                        } else {
                            String::new()
                        };
                        out.push_str(&format!("  {name:<26} = HIT at rva=0x{hit_rva:X}{target_info}\n"));
                    } else {
                        out.push_str(&format!("  {name:<26} = no match\n"));
                    }
                } else {
                    out.push_str(&format!("  {name:<26} = image not mapped\n"));
                }
            }
        }

        let _ = std::fs::write(&report_path, out);
        (found + extra_hits, report_path)
    }

    pub fn load_locations(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.locations_path) else {
            return;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                if let Some(idx_str) = k.strip_prefix("slot") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if (1..=5).contains(&idx) {
                            let parts: Vec<f32> = v
                                .split(',')
                                .filter_map(|p| p.trim().parse::<f32>().ok())
                                .collect();
                            if parts.len() == 3 {
                                self.locations[idx - 1] = SavedPos {
                                    x: parts[0],
                                    y: parts[1],
                                    z: parts[2],
                                    set: true,
                                };
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn save_locations(&self) {
        let mut out = String::from("# Vice Director saved teleport slots (x, y, z)\n");
        for (i, loc) in self.locations.iter().enumerate() {
            if loc.set {
                out.push_str(&format!("slot{} = {:.3}, {:.3}, {:.3}\n", i + 1, loc.x, loc.y, loc.z));
            }
        }
        let _ = std::fs::write(&self.locations_path, out);
    }
}

/// Built-in non-destructive RAGE x64 heuristic patterns for diagnostic discovery.
const BUILTIN_RAGE_PROBES: &[(&str, &str, usize, usize)] = &[
    ("rage_world_factory", "48 8B 05 ? ? ? ? 45 ? ? ? ? 48 8B 48 08 48 85 C9", 3, 7),
    ("rage_blip_list", "4C 8D 05 ? ? ? ? 0F B7 C1", 3, 7),
    ("rage_clock_time", "48 8D 0D ? ? ? ? 8B 01 89 44 24", 3, 7),
    ("rage_native_table", "48 8D 0D ? ? ? ? 48 8B 14 FA E8", 3, 7),
];

/// Parses an IDA-style pattern string (`"48 8B ? 05"`) into `Vec<Option<u8>>`.
pub fn parse_pattern(s: &str) -> Option<Vec<Option<u8>>> {
    let mut out = Vec::new();
    for tok in s.split_whitespace() {
        if tok == "?" || tok == "??" {
            out.push(None);
        } else {
            out.push(Some(u8::from_str_radix(tok, 16).ok()?));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Scans a byte slice for `pattern`, returning the first match offset.
pub fn find_pattern_in_slice(haystack: &[u8], pattern: &[Option<u8>]) -> Option<usize> {
    if pattern.is_empty() || haystack.len() < pattern.len() {
        return None;
    }
    let first = pattern[0];
    let limit = haystack.len() - pattern.len();
    for i in 0..=limit {
        if let Some(b) = first {
            if haystack[i] != b {
                continue;
            }
        }
        if pattern[1..]
            .iter()
            .enumerate()
            .all(|(j, &want)| want.is_none_or(|b| haystack[i + 1 + j] == b))
        {
            return Some(i);
        }
    }
    None
}

/// Safely scans `[base..base + size)` page-region by page-region using `VirtualQuery`.
fn scan_image_safe(base: usize, size: usize, pattern: &[Option<u8>]) -> Option<usize> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
        };
        let end = base.saturating_add(size);
        let mut cursor = base;
        while cursor < end {
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let got = unsafe {
                VirtualQuery(
                    cursor as *const _,
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if got == 0 || mbi.RegionSize == 0 {
                break;
            }
            let region_end = (mbi.BaseAddress as usize)
                .saturating_add(mbi.RegionSize)
                .min(end);
            let readable = mbi.State == MEM_COMMIT
                && (mbi.Protect & PAGE_NOACCESS) == 0
                && (mbi.Protect & PAGE_GUARD) == 0;
            if readable && region_end > cursor {
                let len = region_end - cursor;
                // SAFETY: `VirtualQuery` confirmed committed, non-guard, readable memory.
                let slice = unsafe { std::slice::from_raw_parts(cursor as *const u8, len) };
                if let Some(off) = find_pattern_in_slice(slice, pattern) {
                    return Some(cursor + off);
                }
            }
            cursor = region_end;
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = (base, size, pattern);
        None
    }
}

fn is_readable(addr: usize, len: usize) -> bool {
    if addr < 0x10000 || len == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
        };
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let got = unsafe {
            VirtualQuery(
                addr as *const _,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if got == 0 || mbi.State != MEM_COMMIT {
            return false;
        }
        if (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0 {
            return false;
        }
        let end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        addr.saturating_add(len) <= end
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn is_writable(addr: usize, len: usize) -> bool {
    if addr < 0x10000 || len == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
            PAGE_GUARD, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
        };
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let got = unsafe {
            VirtualQuery(
                addr as *const _,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if got == 0 || mbi.State != MEM_COMMIT || (mbi.Protect & PAGE_GUARD) != 0 {
            return false;
        }
        let prot = mbi.Protect & 0xFF;
        let writable = matches!(
            prot,
            PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
        );
        let end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        writable && addr.saturating_add(len) <= end
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn read_val<T: Copy>(addr: usize) -> Option<T> {
    if !is_readable(addr, std::mem::size_of::<T>()) {
        return None;
    }
    // SAFETY: `is_readable` verified committed readable pages covering `T`.
    Some(unsafe { (addr as *const T).read_unaligned() })
}

fn write_val<T: Copy>(addr: usize, val: T) -> bool {
    if !is_writable(addr, std::mem::size_of::<T>()) {
        return false;
    }
    // SAFETY: `is_writable` verified committed writable pages covering `T`.
    unsafe { (addr as *mut T).write_unaligned(val) };
    true
}

/// Lightweight parser for `cheats-offsets.toml` (`[offsets.<name>]` sections).
pub fn parse_offsets_toml(text: &str) -> BTreeMap<String, OffsetEntry> {
    let mut map = BTreeMap::new();
    let mut current: Option<String> = None;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim();
            current = sec.strip_prefix("offsets.").map(str::to_owned);
            if let Some(ref key) = current {
                map.entry(key.clone()).or_insert_with(OffsetEntry::default);
            }
            continue;
        }
        let Some(ref key) = current else {
            continue;
        };
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        let entry = map.entry(key.clone()).or_insert_with(OffsetEntry::default);
        match k {
            "rva" => {
                entry.rva = parse_usize_token(v);
            }
            "pattern" => {
                let s = unquote(v);
                if !s.is_empty() {
                    entry.pattern = Some(s);
                }
            }
            "rip_offset" => {
                entry.rip_offset = parse_usize_token(v).unwrap_or(0);
            }
            "rip_len" => {
                entry.rip_len = parse_usize_token(v).unwrap_or(0);
            }
            "offsets" => {
                let inner = v.trim_start_matches('[').trim_end_matches(']');
                entry.offsets = inner
                    .split(',')
                    .filter_map(|t| parse_usize_token(t.trim()))
                    .collect();
            }
            _ => {}
        }
    }
    map
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if (t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')) {
        t[1..t.len() - 1].to_owned()
    } else {
        t.to_owned()
    }
}

fn parse_usize_token(s: &str) -> Option<usize> {
    let t = unquote(s);
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        usize::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<usize>().ok()
    }
}

/// Template `cheats-offsets.toml` created automatically on first launch.
pub const DEFAULT_OFFSETS_TOML: &str = r#"# Vice Director — Guest Memory Offsets & AOB Pattern Table
# Edit RVAs / pointer chains / AOB byte signatures here and select
# "Scanner & Offsets -> Reload cheats-offsets.toml" in-game (F4) without restarting.
#
# Each entry accepts either:
#   rva = "0x1234567"          # Static RVA from mapped game_scarlett_master.exe base
# or:
#   pattern = "48 8B 05 ? ? ? ?"
#   rip_offset = 3             # Byte offset to rel32 inside pattern
#   rip_len = 7                # Total instruction length
# plus optional multi-level pointer chain:
#   offsets = ["0x8", "0x280"]

[offsets.player_god_mode]
rva = ""
offsets = []

[offsets.player_health]
rva = ""
offsets = []

[offsets.player_max_health]
rva = ""
offsets = []

[offsets.player_armor]
rva = ""
offsets = []

[offsets.player_stamina]
rva = ""
offsets = []

[offsets.player_run_speed]
rva = ""
offsets = []

[offsets.player_swim_speed]
rva = ""
offsets = []

[offsets.player_frame_flags]
rva = ""
offsets = []

[offsets.player_ragdoll]
rva = ""
offsets = []

[offsets.wanted_level]
rva = ""
offsets = []

[offsets.player_cash]
rva = ""
offsets = []

[offsets.weapon_ammo]
rva = ""
offsets = []

[offsets.weapon_clip]
rva = ""
offsets = []

[offsets.vehicle_health]
rva = ""
offsets = []

[offsets.vehicle_god_mode]
rva = ""
offsets = []

[offsets.vehicle_boost]
rva = ""
offsets = []

[offsets.vehicle_roll]
rva = ""
offsets = []

[offsets.world_weather]
rva = ""
offsets = []

[offsets.world_time_hour]
rva = ""
offsets = []

[offsets.world_time_minute]
rva = ""
offsets = []

[offsets.world_gravity]
rva = ""
offsets = []

[offsets.world_traffic_density]
rva = ""
offsets = []

[offsets.world_ped_density]
rva = ""
offsets = []

[offsets.player_pos_x]
rva = ""
offsets = []

[offsets.player_pos_y]
rva = ""
offsets = []

[offsets.player_pos_z]
rva = ""
offsets = []

[offsets.waypoint_x]
rva = ""
offsets = []

[offsets.waypoint_y]
rva = ""
offsets = []

[offsets.waypoint_z]
rva = ""
offsets = []
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_offsets_toml_with_rva_pattern_and_chains() {
        let sample = r#"
# comment
[offsets.player_health]
rva = "0x1A2B3C"
offsets = ["0x8", "0x280"]

[offsets.wanted_level]
pattern = "48 8B 05 ? ? ? ? 48 85 C0"
rip_offset = 3
rip_len = 7
offsets = ["0x8", "0x10A8", "0x888"]
"#;
        let map = parse_offsets_toml(sample);
        assert_eq!(map.len(), 2);
        let hp = &map["player_health"];
        assert_eq!(hp.rva, Some(0x1A2B3C));
        assert_eq!(hp.offsets, vec![0x8, 0x280]);
        let w = &map["wanted_level"];
        assert_eq!(w.pattern.as_deref(), Some("48 8B 05 ? ? ? ? 48 85 C0"));
        assert_eq!(w.rip_offset, 3);
        assert_eq!(w.rip_len, 7);
        assert_eq!(w.offsets, vec![0x8, 0x10A8, 0x888]);
    }

    #[test]
    fn pattern_scanner_matches_wildcards() {
        let bytes = [0x90, 0x48, 0x8B, 0x05, 0x11, 0x22, 0x33, 0x44, 0x48, 0x85, 0xC0];
        let pat = parse_pattern("48 8B 05 ? ? ? ? 48 85 C0").unwrap();
        assert_eq!(find_pattern_in_slice(&bytes, &pat), Some(1));
        let miss = parse_pattern("48 8B 05 ? ? ? ? 48 85 FF").unwrap();
        assert_eq!(find_pattern_in_slice(&bytes, &miss), None);
    }
}
