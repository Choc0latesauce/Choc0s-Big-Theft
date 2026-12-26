//! GTA VI-styled "Vice Director" in-game cheat menu state, categories,
//! input isolation, and continuous cheat tick.
//!
//! - Toggle: `F4` (keyboard) or `LB + RB + Y` (controller).
//! - Navigation: Arrow keys or Numpad 8/2/4/6, `Enter`/Num5 to select,
//!   `Backspace`/`Esc`/Num0 to go back; Controller D-Pad + `A` / `B`.
//! - Zero overhead when closed: a single atomic check gates all menu logic.

pub mod memory;
pub mod natives;
pub mod spawner;
pub mod training;
pub mod wallet;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use larp_gpu::overlay::director::{DirectorRow, DirectorView};
use memory::MemoryBridge;

// Menu action bitmask (fed from `modules::gameinput`).
pub const TOGGLE: u32 = 1 << 0;
pub const UP: u32 = 1 << 1;
pub const DOWN: u32 = 1 << 2;
pub const LEFT: u32 = 1 << 3;
pub const RIGHT: u32 = 1 << 4;
pub const CONFIRM: u32 = 1 << 5;
pub const BACK: u32 = 1 << 6;

const REPEAT_DELAY: Duration = Duration::from_millis(320);
const REPEAT_STEP: Duration = Duration::from_millis(85);
const SWALLOW_MAX: Duration = Duration::from_millis(450);
const TICK_INTERVAL: Duration = Duration::from_millis(50);

static OPEN: AtomicBool = AtomicBool::new(false);
static ANY_ACTIVE_CHEAT: AtomicBool = AtomicBool::new(false);

const WEATHER_NAMES: [&str; 6] = ["Sunny", "Clear", "Rain", "Thunder", "Fog", "High Pressure"];
const WEATHER_IDS: [&str; 6] = [
    "am_sunny",
    "am_clear",
    "am_rain",
    "am_thunder_storm",
    "am_fog",
    "am_highpressure",
];
const DENSITY_LABELS: [&str; 4] = ["0%", "50%", "100%", "200%"];
const DENSITY_VALUES: [f32; 4] = [0.0, 0.5, 1.0, 2.0];
const STAT_GAIN_LABELS: [&str; 6] = ["0.25x", "0.5x", "1.0x", "2.0x", "5.0x", "10.0x"];
const STAT_GAIN_VALUES: [f32; 6] = [0.25, 0.5, 1.0, 2.0, 5.0, 10.0];
const STAT_LOSS_LABELS: [&str; 5] = ["0x (No Decay)", "0.25x", "0.5x", "1.0x", "2.0x"];
const STAT_LOSS_VALUES: [f32; 5] = [0.0, 0.25, 0.5, 1.0, 2.0];
const STAMINA_MULT_LABELS: [&str; 5] = ["0.25x", "0.5x", "1.0x", "2.0x", "4.0x"];
const STAMINA_MULT_VALUES: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
const ATTRIBUTE_PRESETS: [(&str, i32); 9] = [
    ("Strength", 19),
    ("Body Muscle", 29),
    ("Max Health", 30),
    ("Max Stamina", 31),
    ("Stamina", 1),
    ("Melee Stamina", 2),
    ("Special Ability", 3),
    ("Grit", 20),
    ("Shooting", 35),
];
const VEHICLE_PRESETS: [(&str, &str); 8] = [
    ("Cheetah Classic", "cheetah2"),
    ("Banshee GTS", "banshee"),
    ("Gauntlet Hellfire", "gauntlet4"),
    ("Emerus Super", "emerus"),
    ("Furia Super", "furia"),
    ("Tempesta Super", "tempesta"),
    ("Dominator Muscle", "dominator9"),
    ("Coquette Sport", "coquette4"),
];

#[derive(Debug, Clone)]
enum ScriptAction {
    RefillHealthArmor,
    SetGodMode(bool),
    SetRagdoll(bool),
    ClearWanted,
    SetNeverWanted(bool),
    SetWantedStars(u32),
    AddWalletCash(i64, bool),
    AddBankCash(i64, bool),
    GiveAllWeapons,
    SetNoReload(bool),
    SpawnVehicle(usize),
    UnlockNoKey,
    RemoveTracker,
    RefuelVehicle,
    SetInfiniteFuel(bool),
    RepairVehicle,
    SetVehicleGod(bool),
    BoostVehicle,
    FlipVehicle,
    SetWeather(usize),
    SetClockTime(u32),
    SetFreezeTime(bool),
    SetMoonGravity(bool),
    TeleportWaypoint,
    SaveLocation(usize),
    LoadLocation(usize),
    SetStaminaDrain(f32),
    SetStaminaRecharge(f32),
    AdjustAttribute(usize, i32),
    MaxAllAttributes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Player,
    Stats,
    Wanted,
    Money,
    Weapons,
    Vehicles,
    World,
    Teleport,
    Scanner,
}

impl Page {
    fn breadcrumb(self) -> &'static str {
        match self {
            Page::Main => "MAIN MENU",
            Page::Player => "PLAYER",
            Page::Stats => "STATS & MODIFIERS",
            Page::Wanted => "WANTED LEVEL",
            Page::Money => "MONEY",
            Page::Weapons => "WEAPONS",
            Page::Vehicles => "VEHICLE SPAWNER",
            Page::World => "WORLD & ATMOSPHERE",
            Page::Teleport => "TELEPORT",
            Page::Scanner => "SCANNER & OFFSETS",
        }
    }
}

#[derive(Debug, Default)]
struct CheatToggles {
    god_mode: bool,
    inf_stamina: bool,
    fast_move: bool,
    super_jump: bool,
    never_ragdoll: bool,
    never_wanted: bool,
    wanted_stars: u32,
    freeze_cash: bool,
    inf_ammo: bool,
    no_reload: bool,
    explosive_ammo: bool,
    explosive_melee: bool,
    vehicle_idx: usize,
    vehicle_god: bool,
    infinite_fuel: bool,
    weather_idx: usize,
    time_hour: u32,
    freeze_time: bool,
    moon_gravity: bool,
    traffic_idx: usize,
    ped_idx: usize,
    stat_gain_idx: usize,
    stat_loss_idx: usize,
    stamina_drain_idx: usize,
    stamina_recharge_idx: usize,
    attr_idx: usize,
}

impl CheatToggles {
    fn new() -> Self {
        Self {
            time_hour: 12,
            traffic_idx: 2,          // 100%
            ped_idx: 2,              // 100%
            stat_gain_idx: 2,        // 1.0x
            stat_loss_idx: 3,        // 1.0x
            stamina_drain_idx: 2,    // 1.0x
            stamina_recharge_idx: 2, // 1.0x
            ..Default::default()
        }
    }

    fn any_continuous(&self) -> bool {
        self.god_mode
            || self.inf_stamina
            || self.fast_move
            || self.super_jump
            || self.never_ragdoll
            || self.never_wanted
            || self.freeze_cash
            || self.inf_ammo
            || self.no_reload
            || self.explosive_ammo
            || self.explosive_melee
            || self.vehicle_god
            || self.infinite_fuel
            || self.freeze_time
            || self.moon_gravity
    }
}

struct RepeatState {
    action: u32,
    next_at: Instant,
}

struct DirectorState {
    open: bool,
    page: Page,
    cursor: usize,
    parent_cursor: usize,
    prev_held: u32,
    repeat: Option<RepeatState>,
    swallow_until: Option<Instant>,
    last_tick: Instant,
    status: String,
    toggles: CheatToggles,
    pending: Vec<ScriptAction>,
    mem: MemoryBridge,
}

impl DirectorState {
    fn new() -> Self {
        Self {
            open: false,
            page: Page::Main,
            cursor: 0,
            parent_cursor: 0,
            prev_held: 0,
            repeat: None,
            swallow_until: None,
            last_tick: Instant::now(),
            status: "F4 / LB+RB+Y to close | Enter/A: Select | Back/B: Return".to_owned(),
            toggles: CheatToggles::new(),
            pending: Vec::new(),
            mem: MemoryBridge::default(),
        }
    }

    fn item_count(&self) -> usize {
        match self.page {
            Page::Main => 9,
            Page::Player => 6,
            Page::Stats => 8,
            Page::Wanted => 3,
            Page::Money => 7,
            Page::Weapons => 5,
            Page::Vehicles => 9,
            Page::World => 6,
            Page::Teleport => 6,
            Page::Scanner => 3,
        }
    }

    fn row_description(&self) -> &'static str {
        match (self.page, self.cursor) {
            (Page::Main, 0) => "Invincibility, health & armor refill, stamina, speed, and jump.",
            (Page::Main, 1) => "Clear wanted stars, lock at zero, or set custom wanted level.",
            (Page::Main, 2) => "Add cash increments or freeze your current cash balance.",
            (Page::Main, 3) => "Give all weapons, infinite ammo, no reload, and explosive rounds.",
            (Page::Main, 4) => "Spawn Leonida vehicles, repair, boost, flip, or enable vehicle god mode.",
            (Page::Main, 5) => "Control weather, time of day, moon gravity, and traffic/ped density.",
            (Page::Main, 6) => "Teleport to your map waypoint or manage 5 custom saved locations.",
            (Page::Main, 7) => "Adjust stat gain/decay rates, stamina multipliers, and player attributes.",
            (Page::Main, 8) => "Scan mapped guest PE for RAGE signatures or reload cheats-offsets.toml.",

            (Page::Stats, 0) => "Scales how fast stats increase (Strength, Muscle, Stamina, Shooting, Grit).",
            (Page::Stats, 1) => "Scales how fast stats decay over time (0x completely stops stat loss).",
            (Page::Stats, 2) => "Scales how quickly player stamina drains while sprinting or fighting.",
            (Page::Stats, 3) => "Scales how quickly player stamina recharges when resting.",
            (Page::Stats, 4) => "Left/Right chooses which player attribute to boost or lower below.",
            (Page::Stats, 5) => "Increases the selected player attribute by +10 (0-100 scale).",
            (Page::Stats, 6) => "Decreases the selected player attribute by -10 (0-100 scale).",
            (Page::Stats, 7) => "Sets all 10 player attributes (Strength, Muscle, Max Health/Stamina, etc.) to 100.",

            (Page::Player, 0) => "Prevents all health and fall damage to the player character.",
            (Page::Player, 1) => "Instantly restores player health and body armor to maximum.",
            (Page::Player, 2) => "Locks sprint, swim, and lung capacity stamina at 100%.",
            (Page::Player, 3) => "Increases sprint and swimming movement multipliers.",
            (Page::Player, 4) => "Enables high-altitude super jump via player frame flags.",
            (Page::Player, 5) => "Prevents knockdowns and ragdoll physics on collisions.",

            (Page::Wanted, 0) => "Immediately clears active police pursuit and wanted stars.",
            (Page::Wanted, 1) => "Continuously locks wanted level at 0 stars.",
            (Page::Wanted, 2) => "Use Left/Right to pick 0-5 stars, Enter/A to apply.",

            (Page::Money, 0) => "Deposits +$5,000 into pocket cash via real transaction ($20k cap).",
            (Page::Money, 1) => "Fills your current character's pocket cash to the $20,000 game cap.",
            (Page::Money, 2) => "Deposits +$10,000 into your BuckMe Bank account via real transaction.",
            (Page::Money, 3) => "Deposits +$100,000 into your BuckMe Bank account via real transaction.",
            (Page::Money, 4) => "Deposits +$1,000,000 into your BuckMe Bank account (up to story cap).",
            (Page::Money, 5) => "Fills your BuckMe Bank account to the maximum allowed balance.",
            (Page::Money, 6) => "Automatically refills pocket cash to $20,000 whenever you spend money.",

            (Page::Weapons, 0) => "Grants full weapon loadout (requires native dispatcher signature).",
            (Page::Weapons, 1) => "Locks active weapon reserve ammo at maximum.",
            (Page::Weapons, 2) => "Locks active weapon magazine clip so you never reload.",
            (Page::Weapons, 3) => "Enables explosive bullet impacts via player frame flags.",
            (Page::Weapons, 4) => "Enables explosive melee strikes via player frame flags.",

            (Page::Vehicles, 0) => "Left/Right picks model, Enter/A spawns (auto-unlocked & tracker-free).",
            (Page::Vehicles, 1) => "Unlocks doors & clears Key Cloner immobilizer so any car starts instantly.",
            (Page::Vehicles, 2) => "Strips basic, integrated, advanced & military trackers off your vehicle.",
            (Page::Vehicles, 3) => "Instantly fills your current vehicle's fuel tank to 100%.",
            (Page::Vehicles, 4) => "Locks fuel level at 100% in every vehicle you drive.",
            (Page::Vehicles, 5) => "Restores current vehicle engine and body health to 100%.",
            (Page::Vehicles, 6) => "Makes the currently occupied vehicle immune to damage.",
            (Page::Vehicles, 7) => "Applies an instant forward velocity boost to your vehicle.",
            (Page::Vehicles, 8) => "Levels vehicle roll/pitch to flip an overturned car upright.",

            (Page::World, 0) => "Left/Right chooses weather preset, Enter/A applies it.",
            (Page::World, 1) => "Left/Right adjusts hour (00:00-23:00), Enter/A applies.",
            (Page::World, 2) => "Freezes the world clock at the selected hour.",
            (Page::World, 3) => "Lowers world gravity for cinematic moon-gravity physics.",
            (Page::World, 4) => "Scales ambient vehicle traffic spawn density.",
            (Page::World, 5) => "Scales ambient pedestrian spawn density.",

            (Page::Teleport, 0) => "Teleports player to the active map waypoint coordinates.",
            (Page::Teleport, 1..=5) => "Enter/A: Teleport to slot  |  Right: Save current position to slot.",

            (Page::Scanner, 0) => "Scans mapped game_scarlett_master.exe and writes cheats-scan-report.txt.",
            (Page::Scanner, 1) => "Reloads cheats-offsets.toml live without restarting the game.",
            (Page::Scanner, 2) => "Shows mapped PE image base and resolved offset count.",
            _ => "Adjust world settings or activate cheats.",
        }
    }

    fn build_view(&self) -> DirectorView {
        let on_off = |b: bool| if b { "[ON]".to_owned() } else { "[OFF]".to_owned() };
        let live = natives::is_hooked();
        let native_tag = if live { "LIVE" } else { "SCAN" };
        let tag = |key: &str| if live || self.mem.is_ready(key) { "LIVE" } else { "SCAN" };

        let raw_rows: Vec<(String, String, bool, bool)> = match self.page {
            Page::Main => vec![
                ("Player".into(), ">".into(), false, true),
                ("Wanted Level".into(), ">".into(), false, true),
                ("Money".into(), ">".into(), false, true),
                ("Weapons".into(), ">".into(), false, true),
                ("Vehicle Spawner & Mods".into(), ">".into(), false, true),
                ("World & Atmosphere".into(), ">".into(), false, true),
                ("Teleport".into(), ">".into(), false, true),
                ("Stats & Modifiers".into(), ">".into(), false, true),
                ("Scanner & Offsets".into(), ">".into(), false, true),
            ],
            Page::Stats => {
                let (attr_name, _) = ATTRIBUTE_PRESETS[self.toggles.attr_idx % ATTRIBUTE_PRESETS.len()];
                vec![
                    ("Stat Gain Rate".into(), format!("< {} >", STAT_GAIN_LABELS[self.toggles.stat_gain_idx]), self.toggles.stat_gain_idx != 2, false),
                    ("Stat Loss / Decay".into(), format!("< {} >", STAT_LOSS_LABELS[self.toggles.stat_loss_idx]), self.toggles.stat_loss_idx != 3, false),
                    ("Stamina Drain Rate".into(), format!("< {} >", STAMINA_MULT_LABELS[self.toggles.stamina_drain_idx]), self.toggles.stamina_drain_idx != 2, false),
                    ("Stamina Recharge Rate".into(), format!("< {} >", STAMINA_MULT_LABELS[self.toggles.stamina_recharge_idx]), self.toggles.stamina_recharge_idx != 2, false),
                    ("Selected Attribute".into(), format!("< {attr_name} >"), false, false),
                    ("Boost Attribute (+10)".into(), native_tag.into(), false, false),
                    ("Lower Attribute (-10)".into(), native_tag.into(), false, false),
                    ("Max All Player Stats".into(), native_tag.into(), false, false),
                ]
            }
            Page::Player => vec![
                ("God Mode".into(), on_off(self.toggles.god_mode), self.toggles.god_mode, false),
                ("Refill Health & Armor".into(), native_tag.into(), false, false),
                ("Infinite Stamina".into(), on_off(self.toggles.inf_stamina), self.toggles.inf_stamina, false),
                ("Fast Run / Swim".into(), on_off(self.toggles.fast_move), self.toggles.fast_move, false),
                ("Super Jump".into(), on_off(self.toggles.super_jump), self.toggles.super_jump, false),
                ("Never Ragdoll".into(), on_off(self.toggles.never_ragdoll), self.toggles.never_ragdoll, false),
            ],
            Page::Wanted => vec![
                ("Clear Wanted Level".into(), native_tag.into(), false, false),
                ("Never Wanted (Lock 0)".into(), on_off(self.toggles.never_wanted), self.toggles.never_wanted, false),
                ("Set Wanted Stars".into(), format!("< {} >", self.toggles.wanted_stars), self.toggles.wanted_stars > 0, false),
            ],
            Page::Money => {
                let cash_tag = if live && wallet::is_ready() { "LIVE" } else { tag("player_cash") };
                let bank_tag = if live && wallet::is_bank_ready() { "LIVE" } else { cash_tag };
                vec![
                    ("Add Wallet Cash (+$5,000)".into(), cash_tag.into(), false, false),
                    ("Max Wallet Cash ($20,000)".into(), cash_tag.into(), false, false),
                    ("Add BuckMe Bank (+$10,000)".into(), bank_tag.into(), false, false),
                    ("Add BuckMe Bank (+$100,000)".into(), bank_tag.into(), false, false),
                    ("Add BuckMe Bank (+$1,000,000)".into(), bank_tag.into(), false, false),
                    ("Max BuckMe Bank".into(), bank_tag.into(), false, false),
                    ("Auto-Refill Wallet ($20k)".into(), on_off(self.toggles.freeze_cash), self.toggles.freeze_cash, false),
                ]
            }
            Page::Weapons => {
                let spawner_tag = if live && spawner::is_ready() { "LIVE" } else { "SCAN" };
                vec![
                    ("Give All Weapons".into(), spawner_tag.into(), false, false),
                    ("Infinite Ammo".into(), on_off(self.toggles.inf_ammo), self.toggles.inf_ammo, false),
                    ("No Reload".into(), on_off(self.toggles.no_reload), self.toggles.no_reload, false),
                    ("Explosive Ammo".into(), on_off(self.toggles.explosive_ammo), self.toggles.explosive_ammo, false),
                    ("Explosive Melee".into(), on_off(self.toggles.explosive_melee), self.toggles.explosive_melee, false),
                ]
            }
            Page::Vehicles => {
                let (model, _id) = VEHICLE_PRESETS[self.toggles.vehicle_idx % VEHICLE_PRESETS.len()];
                vec![
                    ("Spawn Vehicle".into(), format!("< {model} >"), false, false),
                    ("Unlock / Bypass Key Cloner".into(), native_tag.into(), false, false),
                    ("Remove Vehicle Tracker".into(), native_tag.into(), false, false),
                    ("Refuel Vehicle (100%)".into(), native_tag.into(), false, false),
                    ("Infinite Fuel".into(), on_off(self.toggles.infinite_fuel), self.toggles.infinite_fuel, false),
                    ("Repair Current Vehicle".into(), native_tag.into(), false, false),
                    ("Vehicle God Mode".into(), on_off(self.toggles.vehicle_god), self.toggles.vehicle_god, false),
                    ("Boost / Super Speed".into(), native_tag.into(), false, false),
                    ("Flip Upright".into(), native_tag.into(), false, false),
                ]
            }
            Page::World => vec![
                ("Weather".into(), format!("< {} >", WEATHER_NAMES[self.toggles.weather_idx]), false, false),
                ("Time of Day".into(), format!("< {:02}:00 >", self.toggles.time_hour), false, false),
                ("Freeze Time".into(), on_off(self.toggles.freeze_time), self.toggles.freeze_time, false),
                ("Moon Gravity".into(), on_off(self.toggles.moon_gravity), self.toggles.moon_gravity, false),
                ("Traffic Density".into(), format!("< {} >", DENSITY_LABELS[self.toggles.traffic_idx]), false, false),
                ("Pedestrian Density".into(), format!("< {} >", DENSITY_LABELS[self.toggles.ped_idx]), false, false),
            ],
            Page::Teleport => {
                let mut rows = vec![("Teleport to Waypoint".into(), native_tag.into(), false, false)];
                for i in 0..5 {
                    let loc = self.mem.locations[i];
                    let val = if loc.set {
                        format!("{:.0},{:.0},{:.0}", loc.x, loc.y, loc.z)
                    } else {
                        "Empty (Right=Save)".into()
                    };
                    rows.push((format!("User Location {}", i + 1), val, loc.set, false));
                }
                rows
            }
            Page::Scanner => vec![
                ("Run Pattern Scan".into(), "SCAN".into(), false, false),
                ("Reload cheats-offsets.toml".into(), "RELOAD".into(), false, false),
                (
                    "Native Invoker".into(),
                    if live {
                        format!("LIVE ({} natives)", natives::bound_count())
                    } else {
                        format!("{} / {} offsets", self.mem.resolved.len(), self.mem.entries.len())
                    },
                    live || !self.mem.resolved.is_empty(),
                    false,
                ),
            ],
        };

        let total = raw_rows.len();
        let cursor = self.cursor.min(total.saturating_sub(1));
        let rows = raw_rows
            .into_iter()
            .enumerate()
            .map(|(i, (label, value, enabled, is_submenu))| DirectorRow {
                label,
                value,
                selected: i == cursor,
                enabled,
                is_submenu,
            })
            .collect();

        DirectorView {
            title: "Director Mode".to_owned(),
            subtitle: "Cheats by choc0".to_owned(),
            breadcrumb: self.page.breadcrumb().to_owned(),
            counter: format!("{} / {}", cursor + 1, total),
            rows,
            description: self.row_description().to_owned(),
            status: self.status.clone(),
        }
    }

    fn redraw(&self) {
        if self.open {
            larp_gpu::overlay::show_director(self.build_view());
        } else {
            larp_gpu::overlay::hide_director();
        }
    }

    fn activate(&mut self, dir: i32) {
        match (self.page, self.cursor) {
            (Page::Main, idx) if dir == 0 => {
                self.parent_cursor = idx;
                self.page = match idx {
                    0 => Page::Player,
                    1 => Page::Wanted,
                    2 => Page::Money,
                    3 => Page::Weapons,
                    4 => Page::Vehicles,
                    5 => Page::World,
                    6 => Page::Teleport,
                    7 => Page::Stats,
                    _ => Page::Scanner,
                };
                self.cursor = 0;
            }
            // Stats & Modifiers
            (Page::Stats, 0) => {
                let n = STAT_GAIN_LABELS.len();
                if dir < 0 {
                    self.toggles.stat_gain_idx = self.toggles.stat_gain_idx.saturating_sub(1);
                } else if dir > 0 {
                    self.toggles.stat_gain_idx = (self.toggles.stat_gain_idx + 1).min(n - 1);
                }
                let gain = STAT_GAIN_VALUES[self.toggles.stat_gain_idx];
                let loss = STAT_LOSS_VALUES[self.toggles.stat_loss_idx];
                natives::set_stat_multipliers(gain, loss);
                self.status = format!("Stat Gain Rate: {} (live)", STAT_GAIN_LABELS[self.toggles.stat_gain_idx]);
            }
            (Page::Stats, 1) => {
                let n = STAT_LOSS_LABELS.len();
                if dir < 0 {
                    self.toggles.stat_loss_idx = self.toggles.stat_loss_idx.saturating_sub(1);
                } else if dir > 0 {
                    self.toggles.stat_loss_idx = (self.toggles.stat_loss_idx + 1).min(n - 1);
                }
                let gain = STAT_GAIN_VALUES[self.toggles.stat_gain_idx];
                let loss = STAT_LOSS_VALUES[self.toggles.stat_loss_idx];
                natives::set_stat_multipliers(gain, loss);
                self.status = format!("Stat Loss / Decay: {} (live)", STAT_LOSS_LABELS[self.toggles.stat_loss_idx]);
            }
            (Page::Stats, 2) => {
                let n = STAMINA_MULT_LABELS.len();
                if dir < 0 {
                    self.toggles.stamina_drain_idx = self.toggles.stamina_drain_idx.saturating_sub(1);
                } else if dir > 0 {
                    self.toggles.stamina_drain_idx = (self.toggles.stamina_drain_idx + 1).min(n - 1);
                }
                let mult = STAMINA_MULT_VALUES[self.toggles.stamina_drain_idx];
                self.pending.push(ScriptAction::SetStaminaDrain(mult));
                self.status = format!("Stamina Drain Rate: {}", STAMINA_MULT_LABELS[self.toggles.stamina_drain_idx]);
            }
            (Page::Stats, 3) => {
                let n = STAMINA_MULT_LABELS.len();
                if dir < 0 {
                    self.toggles.stamina_recharge_idx = self.toggles.stamina_recharge_idx.saturating_sub(1);
                } else if dir > 0 {
                    self.toggles.stamina_recharge_idx = (self.toggles.stamina_recharge_idx + 1).min(n - 1);
                }
                let mult = STAMINA_MULT_VALUES[self.toggles.stamina_recharge_idx];
                self.pending.push(ScriptAction::SetStaminaRecharge(mult));
                self.status = format!("Stamina Recharge Rate: {}", STAMINA_MULT_LABELS[self.toggles.stamina_recharge_idx]);
            }
            (Page::Stats, 4) => {
                let n = ATTRIBUTE_PRESETS.len();
                if dir < 0 {
                    self.toggles.attr_idx = (self.toggles.attr_idx + n - 1) % n;
                } else if dir > 0 {
                    self.toggles.attr_idx = (self.toggles.attr_idx + 1) % n;
                }
            }
            (Page::Stats, 5) if dir == 0 => {
                self.pending.push(ScriptAction::AdjustAttribute(self.toggles.attr_idx, 10));
                let (name, _) = ATTRIBUTE_PRESETS[self.toggles.attr_idx % ATTRIBUTE_PRESETS.len()];
                self.status = format!("Boosting {name} (+10)...");
            }
            (Page::Stats, 6) if dir == 0 => {
                self.pending.push(ScriptAction::AdjustAttribute(self.toggles.attr_idx, -10));
                let (name, _) = ATTRIBUTE_PRESETS[self.toggles.attr_idx % ATTRIBUTE_PRESETS.len()];
                self.status = format!("Lowering {name} (-10)...");
            }
            (Page::Stats, 7) if dir == 0 => {
                self.pending.push(ScriptAction::MaxAllAttributes);
                self.status = "Maxing all player attributes...".into();
            }
            // Player
            (Page::Player, 0) => {
                self.toggles.god_mode = !self.toggles.god_mode;
                self.pending.push(ScriptAction::SetGodMode(self.toggles.god_mode));
                self.status = format!("God Mode: {}", if self.toggles.god_mode { "ON" } else { "OFF" });
            }
            (Page::Player, 1) if dir == 0 => {
                self.pending.push(ScriptAction::RefillHealthArmor);
                self.status = "Refilling Health & Armor...".into();
            }
            (Page::Player, 2) => {
                self.toggles.inf_stamina = !self.toggles.inf_stamina;
                self.status = format!("Infinite Stamina: {}", if self.toggles.inf_stamina { "ON" } else { "OFF" });
            }
            (Page::Player, 3) => {
                self.toggles.fast_move = !self.toggles.fast_move;
                let mult = if self.toggles.fast_move { 1.49f32 } else { 1.0f32 };
                let ok = self.mem.write("player_run_speed", mult) | self.mem.write("player_swim_speed", mult);
                self.status = if ok {
                    format!("Fast Run/Swim: {}", if self.toggles.fast_move { "1.49x" } else { "1.0x" })
                } else {
                    "Fast Run/Swim toggled (optional player_run_speed offset)".into()
                };
            }
            (Page::Player, 4) => {
                self.toggles.super_jump = !self.toggles.super_jump;
                self.status = format!("Super Jump: {}", if self.toggles.super_jump { "ON" } else { "OFF" });
            }
            (Page::Player, 5) => {
                self.toggles.never_ragdoll = !self.toggles.never_ragdoll;
                self.pending.push(ScriptAction::SetRagdoll(!self.toggles.never_ragdoll));
                self.status = format!("Never Ragdoll: {}", if self.toggles.never_ragdoll { "ON" } else { "OFF" });
            }

            // Wanted Level
            (Page::Wanted, 0) if dir == 0 => {
                self.toggles.wanted_stars = 0;
                self.pending.push(ScriptAction::ClearWanted);
                self.status = "Clearing Wanted Level...".into();
            }
            (Page::Wanted, 1) => {
                self.toggles.never_wanted = !self.toggles.never_wanted;
                if self.toggles.never_wanted {
                    self.toggles.wanted_stars = 0;
                }
                self.pending.push(ScriptAction::SetNeverWanted(self.toggles.never_wanted));
                self.status = format!("Never Wanted: {}", if self.toggles.never_wanted { "ON" } else { "OFF" });
            }
            (Page::Wanted, 2) => {
                if dir < 0 {
                    self.toggles.wanted_stars = self.toggles.wanted_stars.saturating_sub(1);
                } else if dir > 0 {
                    self.toggles.wanted_stars = (self.toggles.wanted_stars + 1).min(5);
                } else {
                    self.pending.push(ScriptAction::SetWantedStars(self.toggles.wanted_stars));
                    self.status = format!("Setting Wanted Level to {} star(s)...", self.toggles.wanted_stars);
                }
            }

            // Money
            (Page::Money, 0) if dir == 0 => {
                self.pending.push(ScriptAction::AddWalletCash(5_000, false));
                self.status = "Depositing +$5,000 into Wallet...".into();
            }
            (Page::Money, 1) if dir == 0 => {
                self.pending.push(ScriptAction::AddWalletCash(wallet::K_WALLET_CAP, true));
                self.status = "Filling Wallet to $20,000...".into();
            }
            (Page::Money, 2..=5) if dir == 0 => {
                let (amt, fill) = match self.cursor {
                    2 => (10_000, false),
                    3 => (100_000, false),
                    4 => (1_000_000, false),
                    _ => (wallet::K_BUCKME_CAP, true),
                };
                self.pending.push(ScriptAction::AddBankCash(amt, fill));
                self.status = if fill {
                    "Filling BuckMe Bank account...".into()
                } else {
                    format!("Depositing +${amt} into BuckMe Bank...")
                };
            }
            (Page::Money, 6) => {
                self.toggles.freeze_cash = !self.toggles.freeze_cash;
                if self.toggles.freeze_cash {
                    self.pending.push(ScriptAction::AddWalletCash(wallet::K_WALLET_CAP, true));
                }
                self.status = format!(
                    "Auto-Refill Wallet ($20k): {}",
                    if self.toggles.freeze_cash { "ON" } else { "OFF" }
                );
            }

            // Weapons
            (Page::Weapons, 0) if dir == 0 => {
                self.pending.push(ScriptAction::GiveAllWeapons);
                self.status = "Giving Leonida weapon loadout...".into();
            }
            (Page::Weapons, 1) => {
                self.toggles.inf_ammo = !self.toggles.inf_ammo;
                self.status = format!("Infinite Ammo: {}", if self.toggles.inf_ammo { "ON" } else { "OFF" });
            }
            (Page::Weapons, 2) => {
                self.toggles.no_reload = !self.toggles.no_reload;
                self.pending.push(ScriptAction::SetNoReload(self.toggles.no_reload));
                self.status = format!("No Reload: {}", if self.toggles.no_reload { "ON" } else { "OFF" });
            }
            (Page::Weapons, 3) => {
                self.toggles.explosive_ammo = !self.toggles.explosive_ammo;
                self.status = format!("Explosive Ammo: {}", if self.toggles.explosive_ammo { "ON" } else { "OFF" });
            }
            (Page::Weapons, 4) => {
                self.toggles.explosive_melee = !self.toggles.explosive_melee;
                self.status = format!("Explosive Melee: {}", if self.toggles.explosive_melee { "ON" } else { "OFF" });
            }

            // Vehicles
            (Page::Vehicles, 0) => {
                let n = VEHICLE_PRESETS.len();
                if dir < 0 {
                    self.toggles.vehicle_idx = (self.toggles.vehicle_idx + n - 1) % n;
                } else if dir > 0 {
                    self.toggles.vehicle_idx = (self.toggles.vehicle_idx + 1) % n;
                } else {
                    let (name, _id) = VEHICLE_PRESETS[self.toggles.vehicle_idx];
                    self.pending.push(ScriptAction::SpawnVehicle(self.toggles.vehicle_idx));
                    self.status = format!("Spawning {name}...");
                }
            }
            (Page::Vehicles, 1) if dir == 0 => {
                self.pending.push(ScriptAction::UnlockNoKey);
                self.status = "Unlocking & bypassing Key Cloner...".into();
            }
            (Page::Vehicles, 2) if dir == 0 => {
                self.pending.push(ScriptAction::RemoveTracker);
                self.status = "Removing vehicle tracker...".into();
            }
            (Page::Vehicles, 3) if dir == 0 => {
                self.pending.push(ScriptAction::RefuelVehicle);
                self.status = "Refueling current vehicle...".into();
            }
            (Page::Vehicles, 4) => {
                self.toggles.infinite_fuel = !self.toggles.infinite_fuel;
                self.pending.push(ScriptAction::SetInfiniteFuel(self.toggles.infinite_fuel));
                self.status = format!("Infinite Fuel: {}", if self.toggles.infinite_fuel { "ON" } else { "OFF" });
            }
            (Page::Vehicles, 5) if dir == 0 => {
                self.pending.push(ScriptAction::RepairVehicle);
                self.status = "Repairing current vehicle...".into();
            }
            (Page::Vehicles, 6) => {
                self.toggles.vehicle_god = !self.toggles.vehicle_god;
                self.pending.push(ScriptAction::SetVehicleGod(self.toggles.vehicle_god));
                self.status = format!("Vehicle God Mode: {}", if self.toggles.vehicle_god { "ON" } else { "OFF" });
            }
            (Page::Vehicles, 7) if dir == 0 => {
                self.pending.push(ScriptAction::BoostVehicle);
                self.status = "Boosting current vehicle...".into();
            }
            (Page::Vehicles, 8) if dir == 0 => {
                self.pending.push(ScriptAction::FlipVehicle);
                self.status = "Flipping vehicle upright...".into();
            }

            // World
            (Page::World, 0) => {
                let n = WEATHER_NAMES.len();
                if dir < 0 {
                    self.toggles.weather_idx = (self.toggles.weather_idx + n - 1) % n;
                } else if dir > 0 {
                    self.toggles.weather_idx = (self.toggles.weather_idx + 1) % n;
                } else {
                    self.pending.push(ScriptAction::SetWeather(self.toggles.weather_idx));
                    self.status = format!("Setting weather to {}...", WEATHER_NAMES[self.toggles.weather_idx]);
                }
            }
            (Page::World, 1) => {
                if dir < 0 {
                    self.toggles.time_hour = (self.toggles.time_hour + 23) % 24;
                } else if dir > 0 {
                    self.toggles.time_hour = (self.toggles.time_hour + 1) % 24;
                } else {
                    self.pending.push(ScriptAction::SetClockTime(self.toggles.time_hour));
                    self.status = format!("Setting time to {:02}:00...", self.toggles.time_hour);
                }
            }
            (Page::World, 2) => {
                self.toggles.freeze_time = !self.toggles.freeze_time;
                self.pending.push(ScriptAction::SetFreezeTime(self.toggles.freeze_time));
                self.status = format!("Freeze Time: {}", if self.toggles.freeze_time { "ON" } else { "OFF" });
            }
            (Page::World, 3) => {
                self.toggles.moon_gravity = !self.toggles.moon_gravity;
                self.pending.push(ScriptAction::SetMoonGravity(self.toggles.moon_gravity));
                self.status = format!("Moon Gravity: {}", if self.toggles.moon_gravity { "ON" } else { "OFF" });
            }
            (Page::World, 4) => {
                let n = DENSITY_LABELS.len();
                if dir < 0 {
                    self.toggles.traffic_idx = self.toggles.traffic_idx.saturating_sub(1);
                } else if dir > 0 {
                    self.toggles.traffic_idx = (self.toggles.traffic_idx + 1).min(n - 1);
                }
                self.status = format!("Traffic Density: {} (live per-frame)", DENSITY_LABELS[self.toggles.traffic_idx]);
            }
            (Page::World, 5) => {
                let n = DENSITY_LABELS.len();
                if dir < 0 {
                    self.toggles.ped_idx = self.toggles.ped_idx.saturating_sub(1);
                } else if dir > 0 {
                    self.toggles.ped_idx = (self.toggles.ped_idx + 1).min(n - 1);
                }
                self.status = format!("Pedestrian Density: {} (live per-frame)", DENSITY_LABELS[self.toggles.ped_idx]);
            }

            // Teleport
            (Page::Teleport, 0) if dir == 0 => {
                self.pending.push(ScriptAction::TeleportWaypoint);
                self.status = "Teleporting to Map Waypoint...".into();
            }
            (Page::Teleport, 1..=5) => {
                let slot = self.cursor - 1;
                if dir > 0 {
                    self.pending.push(ScriptAction::SaveLocation(slot));
                    self.status = format!("Saving current position to Location {}...", slot + 1);
                } else if dir == 0 {
                    if !self.mem.locations[slot].set {
                        self.status = format!("Location {} empty (press Right to save)", slot + 1);
                    } else {
                        self.pending.push(ScriptAction::LoadLocation(slot));
                        self.status = format!("Teleporting to Location {}...", slot + 1);
                    }
                }
            }

            // Scanner & Offsets
            (Page::Scanner, 0) if dir == 0 => {
                let (hits, path) = self.mem.run_diagnostic_scan();
                self.status = format!(
                    "Scan done ({hits} hits) -> {}",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("cheats-scan-report.txt")
                );
            }
            (Page::Scanner, 1) if dir == 0 => {
                let (found, total) = self.mem.reload_offsets();
                self.status = format!("Reloaded cheats-offsets.toml: {found}/{total} resolved");
            }
            (Page::Scanner, 2) if dir == 0 => {
                self.status = format!(
                    "Natives: {} bound | PE: 0x{:X} ({} MB)",
                    natives::bound_count(),
                    self.mem.image_base,
                    self.mem.image_size >> 20
                );
            }
            _ => {}
        }

        ANY_ACTIVE_CHEAT.store(self.toggles.any_continuous(), Ordering::Relaxed);
    }

    fn apply_continuous_cheats(&mut self) {
        if self.toggles.god_mode {
            let _ = self.mem.write::<u8>("player_god_mode", 1);
        }
        if self.toggles.inf_stamina {
            let _ = self.mem.write::<f32>("player_stamina", 100.0);
        }
        if self.toggles.fast_move {
            let _ = self.mem.write::<f32>("player_run_speed", 1.49);
            let _ = self.mem.write::<f32>("player_swim_speed", 1.49);
        }
        if self.toggles.never_ragdoll {
            let _ = self.mem.write::<u8>("player_ragdoll", 0x01);
        }
        if self.toggles.never_wanted {
            let _ = self.mem.write::<u32>("wanted_level", 0);
        }
        if self.toggles.freeze_cash {
            let _ = self.mem.write::<i32>("player_cash", 999_999_999);
        }
        if self.toggles.inf_ammo {
            let _ = self.mem.write::<u32>("weapon_ammo", 9999);
        }
        if self.toggles.no_reload {
            let _ = self.mem.write::<u32>("weapon_clip", 99);
        }
        if self.toggles.super_jump || self.toggles.explosive_ammo || self.toggles.explosive_melee {
            let mut flags = self.mem.read::<u32>("player_frame_flags").unwrap_or(0);
            if self.toggles.explosive_ammo {
                flags |= 1 << 11;
            }
            if self.toggles.explosive_melee {
                flags |= 1 << 13;
            }
            if self.toggles.super_jump {
                flags |= 1 << 14;
            }
            let _ = self.mem.write::<u32>("player_frame_flags", flags);
        }
        if self.toggles.vehicle_god {
            let _ = self.mem.write::<u8>("vehicle_god_mode", 1);
            let _ = self.mem.write::<f32>("vehicle_health", 1000.0);
        }
        if self.toggles.freeze_time {
            let _ = self.mem.write::<u32>("world_time_hour", self.toggles.time_hour);
            let _ = self.mem.write::<u32>("world_time_minute", 0);
        }
        if self.toggles.moon_gravity {
            let _ = self.mem.write::<f32>("world_gravity", 2.4);
        }
    }
}

static STATE: Mutex<Option<DirectorState>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut DirectorState) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(DirectorState::new);
    f(state)
}

/// Registers the mapped title PE image base/size and loads `cheats-offsets.toml`.
pub fn init(base: usize, size: usize, hash: &str) {
    with_state(|s| s.mem.init(base, size, hash));
    tracing::info!(
        base = format_args!("0x{base:X}"),
        size_mb = size >> 20,
        "[CBT] Director Mode cheat menu initialized (F4 or LB+RB+Y to toggle)"
    );
}

/// Scans the mapped PE `.pdata` for GTA VI script native handlers and installs
/// the `PLAYER_PED_ID` script-thread hook.
///
/// # Safety
/// Must be called once after the title image is mapped and before title threads start.
pub unsafe fn install_natives(base: usize) {
    // SAFETY: caller upholds `natives::install` contract.
    let count = unsafe { natives::install(base) };
    let size = with_state(|s| s.mem.image_size);
    spawner::init(base, size);
    wallet::init(base, size);
    training::init(base);
    with_state(|s| {
        if natives::is_hooked() {
            let spawn_txt = if spawner::is_ready() { " + Spawner" } else { "" };
            s.status = format!("LIVE: {count} GTA VI natives{spawn_txt} | F4 / LB+RB+Y");
        }
    });
}

/// Called once per game frame on the game's elected script thread from
/// `natives::hook_player_ped_id`. Drains queued one-shot cheat actions and
/// enforces active continuous cheats via real GTA VI script natives.
pub(crate) fn run_script_tick() {
    let (actions, toggles, locations) = {
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(s) = guard.as_mut() else { return };
        let actions = std::mem::take(&mut s.pending);
        let snap = (
            s.toggles.god_mode,
            s.toggles.inf_stamina,
            s.toggles.never_ragdoll,
            s.toggles.never_wanted,
            s.toggles.inf_ammo,
            s.toggles.no_reload,
            s.toggles.vehicle_god,
            s.toggles.infinite_fuel,
            s.toggles.traffic_idx,
            s.toggles.ped_idx,
            s.toggles.freeze_cash,
        );
        (actions, snap, s.mem.locations)
    };

    let ped = natives::player_ped_id();
    if !ped.valid() {
        return;
    }

    let mut status_update: Option<String> = None;
    let mut saved_slot: Option<(usize, natives::Vec3)> = None;

    for action in actions {
        match action {
            ScriptAction::RefillHealthArmor => {
                let ok = natives::refill_health_and_armor(ped);
                status_update = Some(if ok {
                    "Health & Armor refilled!".into()
                } else {
                    "Could not refill health (ped invalid)".into()
                });
            }
            ScriptAction::SetGodMode(on) => {
                let _ = natives::set_entity_invincible(ped, on);
                status_update = Some(format!("God Mode: {}", if on { "ON" } else { "OFF" }));
            }
            ScriptAction::SetRagdoll(allowed) => {
                let _ = natives::set_ped_can_ragdoll(ped, allowed);
            }
            ScriptAction::ClearWanted => {
                let ok = natives::clear_wanted_level(ped);
                status_update = Some(if ok {
                    "Wanted Level cleared!".into()
                } else {
                    "Clear Wanted failed".into()
                });
            }
            ScriptAction::SetNeverWanted(on) => {
                let _ = natives::set_max_wanted_level(if on { 0 } else { 5 });
                if on {
                    let _ = natives::clear_wanted_level(ped);
                }
            }
            ScriptAction::SetWantedStars(stars) => {
                let ok = natives::set_wanted_stars(ped, stars);
                status_update = Some(if ok {
                    format!("Wanted Level set to {stars} star(s)!")
                } else {
                    "Set Wanted failed".into()
                });
            }
            ScriptAction::AddWalletCash(amount, fill) => match wallet::credit_wallet(ped, amount, fill) {
                Ok(msg) | Err(msg) => status_update = Some(msg),
            },
            ScriptAction::AddBankCash(amount, fill) => match wallet::credit_bank(amount, fill) {
                Ok(msg) | Err(msg) => status_update = Some(msg),
            },
            ScriptAction::GiveAllWeapons => match spawner::start_give_all_weapons(ped) {
                Ok(msg) | Err(msg) => status_update = Some(msg),
            },
            ScriptAction::SetNoReload(on) => {
                let _ = natives::set_infinite_ammo_clip(ped, on);
            }
            ScriptAction::SpawnVehicle(idx) => {
                let (label, model_id) = VEHICLE_PRESETS[idx % VEHICLE_PRESETS.len()];
                match spawner::start_spawn_vehicle(ped, model_id, label) {
                    Ok(msg) | Err(msg) => status_update = Some(msg),
                }
            }
            ScriptAction::UnlockNoKey => {
                if let Some(veh) = natives::current_vehicle(ped) {
                    let _ = natives::unlock_vehicle_no_key(veh);
                    status_update = Some("Vehicle unlocked & Key Cloner bypassed!".into());
                } else {
                    status_update = Some("Get inside a vehicle first!".into());
                }
            }
            ScriptAction::RemoveTracker => {
                if let Some(veh) = natives::current_vehicle(ped) {
                    let _ = natives::remove_vehicle_tracker(veh);
                    status_update = Some("Vehicle trackers stripped!".into());
                } else {
                    status_update = Some("Get inside a vehicle first!".into());
                }
            }
            ScriptAction::RefuelVehicle => {
                if let Some(veh) = natives::current_vehicle(ped) {
                    let _ = natives::refuel_vehicle(veh);
                    status_update = Some("Vehicle refueled to 100%!".into());
                } else {
                    status_update = Some("Get inside a vehicle first!".into());
                }
            }
            ScriptAction::SetInfiniteFuel(on) => {
                if let Some(veh) = natives::current_vehicle(ped) {
                    let _ = natives::set_infinite_fuel(veh, on);
                }
            }
            ScriptAction::RepairVehicle => {
                if let Some(veh) = natives::current_vehicle(ped) {
                    let _ = natives::repair_vehicle(veh);
                    status_update = Some("Vehicle repaired!".into());
                } else {
                    status_update = Some("Get inside a vehicle first!".into());
                }
            }
            ScriptAction::SetVehicleGod(on) => {
                if let Some(veh) = natives::current_vehicle(ped) {
                    let _ = natives::set_entity_invincible(veh, on);
                }
            }
            ScriptAction::BoostVehicle => {
                if let Some(veh) = natives::current_vehicle(ped) {
                    let _ = natives::boost_vehicle(veh, 65.0);
                    status_update = Some("Vehicle boosted!".into());
                } else {
                    status_update = Some("Get inside a vehicle first!".into());
                }
            }
            ScriptAction::FlipVehicle => {
                if let Some(veh) = natives::current_vehicle(ped) {
                    let _ = natives::flip_vehicle(veh);
                    status_update = Some("Vehicle flipped upright!".into());
                } else {
                    status_update = Some("Get inside a vehicle first!".into());
                }
            }
            ScriptAction::SetWeather(idx) => {
                let id = WEATHER_IDS[idx % WEATHER_IDS.len()];
                let name = WEATHER_NAMES[idx % WEATHER_NAMES.len()];
                let _ = natives::set_weather(id);
                status_update = Some(format!("Weather set to {name}!"));
            }
            ScriptAction::SetClockTime(hour) => {
                let _ = natives::set_clock_time(hour, 0);
                status_update = Some(format!("Clock set to {hour:02}:00!"));
            }
            ScriptAction::SetFreezeTime(on) => {
                let _ = natives::pause_clock(on);
            }
            ScriptAction::SetMoonGravity(on) => {
                let _ = natives::set_gravity_level(if on { 2 } else { 0 });
            }
            ScriptAction::TeleportWaypoint => {
                if let Some(pos) = natives::get_waypoint_coords() {
                    let target = natives::current_vehicle(ped).unwrap_or(ped);
                    let _ = natives::teleport_entity(target, pos);
                    status_update = Some(format!(
                        "Teleported to Waypoint ({:.0}, {:.0}, {:.0})!",
                        pos.x, pos.y, pos.z
                    ));
                } else {
                    status_update = Some("Set a Map Waypoint first!".into());
                }
            }
            ScriptAction::SaveLocation(slot) => {
                if let Some(pos) = natives::get_entity_coords(ped) {
                    saved_slot = Some((slot, pos));
                    status_update = Some(format!(
                        "Saved Location {} ({:.0}, {:.0}, {:.0})!",
                        slot + 1,
                        pos.x,
                        pos.y,
                        pos.z
                    ));
                }
            }
            ScriptAction::LoadLocation(slot) => {
                let loc = locations[slot];
                if loc.set {
                    let target = natives::current_vehicle(ped).unwrap_or(ped);
                    let _ = natives::teleport_entity(
                        target,
                        natives::Vec3 { x: loc.x, y: loc.y, z: loc.z },
                    );
                    status_update = Some(format!("Teleported to Location {}!", slot + 1));
                }
            }
            ScriptAction::SetStaminaDrain(mult) => {
                let _ = natives::set_stamina_depletion_mult(ped, mult);
            }
            ScriptAction::SetStaminaRecharge(mult) => {
                let _ = natives::set_stamina_recharge_mult(ped, mult);
            }
            ScriptAction::AdjustAttribute(idx, delta) => {
                let (name, attr_id) = ATTRIBUTE_PRESETS[idx % ATTRIBUTE_PRESETS.len()];
                if let Some(rank) = natives::boost_attribute_rank(ped, attr_id, delta) {
                    status_update = Some(format!("{name} is now {rank} / 100!"));
                } else {
                    status_update = Some(format!("Could not update {name}"));
                }
            }
            ScriptAction::MaxAllAttributes => {
                let chars = training::max_character_training(ped);
                let count = natives::max_all_attributes(ped);
                status_update = Some(if chars > 0 {
                    format!("Maxed Strength/Cardio/Focus ({chars} leads) + {count} attributes!")
                } else {
                    format!("Maxed {count} player attributes to 100!")
                });
            }
        }
    }

    // Enforce continuous per-frame native cheats.
    let (god, stamina, no_ragdoll, never_wanted, inf_ammo, no_reload, veh_god, inf_fuel, traffic_idx, ped_idx, auto_refill_wallet) = toggles;
    if god {
        let _ = natives::set_entity_invincible(ped, true);
    }
    if stamina {
        let _ = natives::restore_stamina(ped);
    }
    if no_ragdoll {
        let _ = natives::set_ped_can_ragdoll(ped, false);
    }
    if never_wanted {
        let _ = natives::clear_wanted_level(ped);
    }
    if inf_ammo {
        let _ = natives::refill_current_weapon_ammo(ped);
    }
    if no_reload {
        let _ = natives::set_infinite_ammo_clip(ped, true);
    }
    if veh_god {
        if let Some(veh) = natives::current_vehicle(ped) {
            let _ = natives::set_entity_invincible(veh, true);
        }
    }
    if inf_fuel {
        if let Some(veh) = natives::current_vehicle(ped) {
            let _ = natives::set_infinite_fuel(veh, true);
        }
    }
    if traffic_idx != 2 {
        let _ = natives::set_traffic_density(DENSITY_VALUES[traffic_idx]);
    }
    if ped_idx != 2 {
        let _ = natives::set_ped_density(DENSITY_VALUES[ped_idx]);
    }

    if let Some(msg) = spawner::poll_tasks() {
        status_update = Some(msg);
    }
    if let Some(msg) = wallet::poll_pending(ped, auto_refill_wallet) {
        status_update = Some(msg);
    }

    if status_update.is_some() || saved_slot.is_some() {
        with_state(|s| {
            if let Some((slot, pos)) = saved_slot {
                s.mem.locations[slot] = memory::SavedPos {
                    x: pos.x,
                    y: pos.y,
                    z: pos.z,
                    set: true,
                };
                s.mem.save_locations();
            }
            if let Some(msg) = status_update {
                s.status = msg;
            }
            if s.open {
                s.redraw();
            }
        });
    }
}

/// Fast atomic check: true while the Vice Director menu is open.
pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// Processes menu actions from `modules::gameinput`. Returns `true` when the
/// Vice Director menu owns input (isolating navigation inputs from the title).
pub fn poll_input(held: u32) -> bool {
    let now = Instant::now();
    // Fast path when closed and neither toggle nor any continuous cheat is active.
    if !OPEN.load(Ordering::Acquire) && (held & TOGGLE) == 0 && !ANY_ACTIVE_CHEAT.load(Ordering::Relaxed) {
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = guard.as_mut() {
            s.prev_held = held;
            if let Some(until) = s.swallow_until {
                if held != 0 && now < until {
                    return true;
                }
                s.swallow_until = None;
            }
        }
        return false;
    }

    with_state(|s| {
        if ANY_ACTIVE_CHEAT.load(Ordering::Relaxed) && now.duration_since(s.last_tick) >= TICK_INTERVAL {
            s.last_tick = now;
            s.apply_continuous_cheats();
        }

        let pressed = held & !s.prev_held;
        s.prev_held = held;

        // Toggle menu open/close on F4 or LB+RB+Y edge.
        if (pressed & TOGGLE) != 0 {
            s.open = !s.open;
            OPEN.store(s.open, Ordering::Release);
            s.repeat = None;
            if !s.open {
                s.swallow_until = Some(now + SWALLOW_MAX);
            }
            s.redraw();
            return true;
        }

        if !s.open {
            if let Some(until) = s.swallow_until {
                if held != 0 && now < until {
                    return true;
                }
                s.swallow_until = None;
            }
            return false;
        }

        // Repeat handling for held Up/Down/Left/Right directions.
        let nav_mask = UP | DOWN | LEFT | RIGHT;
        let nav_held = held & nav_mask;
        let mut step = pressed;
        if (pressed & nav_mask) != 0 {
            s.repeat = Some(RepeatState {
                action: pressed & nav_mask,
                next_at: now + REPEAT_DELAY,
            });
        } else if let Some(ref mut rep) = s.repeat {
            if (nav_held & rep.action) != 0 {
                if now >= rep.next_at {
                    step |= rep.action;
                    rep.next_at = now + REPEAT_STEP;
                }
            } else {
                s.repeat = None;
            }
        }

        let mut dirty = false;
        let count = s.item_count().max(1);
        if (step & UP) != 0 {
            s.cursor = (s.cursor + count - 1) % count;
            dirty = true;
        } else if (step & DOWN) != 0 {
            s.cursor = (s.cursor + 1) % count;
            dirty = true;
        } else if (step & LEFT) != 0 {
            s.activate(-1);
            dirty = true;
        } else if (step & RIGHT) != 0 {
            s.activate(1);
            dirty = true;
        } else if (pressed & CONFIRM) != 0 {
            s.activate(0);
            dirty = true;
        } else if (pressed & BACK) != 0 {
            if s.page == Page::Main {
                s.open = false;
                OPEN.store(false, Ordering::Release);
                s.swallow_until = Some(now + SWALLOW_MAX);
            } else {
                s.page = Page::Main;
                s.cursor = s.parent_cursor;
            }
            dirty = true;
        }

        if dirty {
            s.redraw();
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_and_submenu_navigation_work() {
        let mut s = DirectorState::new();
        assert!(!s.open);
        assert_eq!(s.page, Page::Main);
        assert_eq!(s.item_count(), 9);

        // Enter Player submenu
        s.cursor = 0;
        s.activate(0);
        assert_eq!(s.page, Page::Player);
        assert_eq!(s.item_count(), 6);

        // Toggle God Mode on
        s.cursor = 0;
        s.activate(0);
        assert!(s.toggles.god_mode);
        assert!(s.toggles.any_continuous());

        let view = s.build_view();
        assert_eq!(view.breadcrumb, "PLAYER");
        assert_eq!(view.counter, "1 / 6");
        assert_eq!(view.rows[0].value, "[ON]");
    }
}
