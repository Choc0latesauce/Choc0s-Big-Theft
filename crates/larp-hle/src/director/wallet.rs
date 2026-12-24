//! Native GTA VI Story-Mode Wallet & BuckMe Bank Transaction Editor.
//!
//! Uses the verified GTA VI 1.0.2.1 (`TimeDateStamp = 0x6AF783D4`) inventory
//! transaction helpers (with full 12-byte prologue verification) to credit:
//! - **Pocket Cash (Wallet):** Real `K_PAY_RVA` transaction into the currently
//!   controlled character's own purse (up to the game's `$20,000` pocket cap).
//! - **BuckMe Bank Account:** Real `K_NEW_TRANSACTION_RVA` / `K_FIND_SLOTS_RVA`
//!   / `K_MAKE_CHANGE_RVA` / `K_ADD_CHANGE_RVA` / `K_COMMIT_RVA` deposit
//!   transaction into `PATHSET_PLAYER_CURRENCY_BANK` (`0x545AA73A`), supporting
//!   large balances up to the story account limit and updating the HUD natively.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use super::natives::Entity;

const EXPECTED_TIMESTAMP: u32 = 0x6AF7_83D4; // 1794606036 (Xbox Series 1.0.2.1)
const EXPECTED_IMAGE_SIZE: u32 = 0x0B06_D000;

/// GTA VI's real pocket-cash cap per character (above $20,000 shops reject purchases).
pub const K_WALLET_CAP: i64 = 20_000;
/// Maximum BuckMe Bank deposit target (the game's own story account cap applies first).
pub const K_BUCKME_CAP: i64 = 999_999_999;

const K_MONEY_ITEM: u32 = 0x7C40_7083; // joaat("currency_cash")
const K_BANK_BUCKET: u32 = 0x545A_A73A; // PATHSET_PLAYER_CURRENCY_BANK
const K_PAY_REASON: u32 = 0xBC94_03C8;

const K_INFO_RVA: usize = 0x0AB5_6E38;
const K_PED_HANDLE_OFF: usize = 0x9C;
const K_QUERY_OFF: usize = 0x198;
const K_TX_CHANGES_OFF: usize = 0x16C;
const K_SLOT_SIZE: usize = 0x38;

const K_ENTITY_FROM_HANDLE_RVA: usize = 0x050A_B0D0;
const K_BANK_RVA: usize = 0x00B7_C910;
const K_STASH_RVA: usize = 0x00B7_C990;
const K_CASH_RVA: usize = 0x00B7_C9E0;
const K_INVENTORY_CASH_RVA: usize = 0x00B7_CA10;
const K_TOTAL_RVA: usize = 0x00B7_CA30;
const K_HUD_RVA: usize = 0x00B7_CA60;
const K_READY_RVA: usize = 0x0012_9270;
const K_CURRENCY_DEF_RVA: usize = 0x0333_8D40;

// Wallet payment transaction RVAs.
const K_PED_ENTITY_RVA: usize = 0x0526_E340;
const K_PAY_RVA: usize = 0x011F_C930;
const K_NO_TRANSACTION_RVA: usize = 0x0AB3_CD80;

// BuckMe Bank deposit transaction RVAs.
const K_NEW_TRANSACTION_RVA: usize = 0x02EC_2410;
const K_FIND_SLOTS_RVA: usize = 0x008F_8C70;
const K_MAKE_CHANGE_RVA: usize = 0x02EB_A520;
const K_ADD_CHANGE_RVA: usize = 0x015A_4F20;
const K_FREE_CHANGE_RVA: usize = 0x00BF_E920;
const K_COMMIT_RVA: usize = 0x00DA_ABA0;
const K_FREE_RVA: usize = 0x04D9_C130;
const K_NO_ITEM_ID_RVA: usize = 0x0ABB_6900;

const BASE_SIGS: &[(usize, [u8; 12])] = &[
    (K_HUD_RVA, [0x48, 0x83, 0xEC, 0x48, 0x48, 0x8D, 0x44, 0x24, 0x40, 0x4C, 0x8D, 0x5C]),
    (K_BANK_RVA, [0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0x1D, 0xA5, 0xFD, 0x09, 0x48]),
    (K_STASH_RVA, [0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0x9D, 0xA4, 0xFD, 0x09, 0x48]),
    (K_CASH_RVA, [0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0x4D, 0xA4, 0xFD, 0x09, 0x48]),
    (K_TOTAL_RVA, [0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0xFD, 0xA3, 0xFD, 0x09, 0x48]),
    (K_READY_RVA, [0x48, 0x89, 0xD0, 0x48, 0x85, 0xD2, 0x74, 0x0A, 0x89, 0xCA, 0x48, 0x89]),
    (K_CURRENCY_DEF_RVA, [0x56, 0x48, 0x8B, 0x05, 0x58, 0xE8, 0x87, 0x07, 0x48, 0x85, 0xC0, 0x74]),
    (K_ENTITY_FROM_HANDLE_RVA, [0x48, 0x83, 0xEC, 0x28, 0xE8, 0x17, 0x00, 0x00, 0x00, 0x48, 0x85, 0xC0]),
];

const PAY_SIGS: &[(usize, [u8; 12])] = &[
    (K_PED_ENTITY_RVA, [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x86, 0x8F, 0x1C, 0xFB, 0x48, 0x85]),
    (K_INVENTORY_CASH_RVA, [0x48, 0x85, 0xC9, 0x74, 0x10, 0xBA, 0x83, 0x70, 0x40, 0x7C, 0x41, 0xB8]),
    (K_PAY_RVA, [0x4D, 0x85, 0xC9, 0x0F, 0x8F, 0xA7, 0x7E, 0xCC, 0x01, 0x8B, 0x05, 0x41]),
];

const BANK_PAY_SIGS: &[(usize, [u8; 12])] = &[
    (K_NEW_TRANSACTION_RVA, [0x48, 0x83, 0xEC, 0x28, 0x89, 0xD0, 0x48, 0x8D, 0x54, 0x24, 0x27, 0x44]),
    (K_FIND_SLOTS_RVA, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81]),
    (K_MAKE_CHANGE_RVA, [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x48]),
    (K_ADD_CHANGE_RVA, [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x18, 0x02, 0x00, 0x00]),
    (K_FREE_CHANGE_RVA, [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48]),
    (K_COMMIT_RVA, [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xD6, 0x49, 0x8B]),
    (K_FREE_RVA, [0xE9, 0x1B, 0x00, 0x00, 0x00, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC]),
];

type BalanceFn = unsafe extern "C" fn() -> i64;
type InventoryCashFn = unsafe extern "C" fn(u64) -> i64;
type ReadyFn = unsafe extern "C" fn(u32, u64) -> u32;
type CurrencyDefFn = unsafe extern "C" fn(u32) -> *mut c_void;
type HudFn = unsafe extern "C" fn(i64, i64, i64, i64);
type EntityFromHandleFn = unsafe extern "C" fn(u32) -> u64;
type PedEntityFn = unsafe extern "C" fn(*const PedRef) -> u64;
type PayFn = unsafe extern "C" fn(u64, *mut u32, u32, i64, u32, *const u8);

type NewTransactionFn = unsafe extern "C" fn(u64, u32, u8, u32) -> u64;
type FindSlotsFn = unsafe extern "C" fn(u64, u32, i64, *mut SlotList, *mut c_void, *mut c_void) -> u8;
type MakeChangeFn = unsafe extern "C" fn(
    *mut u8,
    u32,
    i64,
    *const u8,
    u32,
    u8,
    u32,
    *const u8,
    u64,
    u8,
);
type AddChangeFn = unsafe extern "C" fn(u64, *mut u8, u8);
type FreeChangeFn = unsafe extern "C" fn(*mut u8);
type CommitFn = unsafe extern "C" fn(u64, *mut u32, *mut u64);
type FreeFn = unsafe extern "C" fn(*mut c_void);
type DeleteTransactionFn = unsafe extern "C" fn(u64, u32);

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct PedRef {
    a: u64,
    b: u64,
}

#[repr(C, align(16))]
struct SlotList {
    capacity: u32,
    count: u32,
    data: *mut u8,
    own: [u8; 4 * K_SLOT_SIZE],
}

#[repr(C, align(16))]
struct AlignedChange([u8; 0x200]);

#[repr(C, align(16))]
struct AlignedId([u8; 16]);

#[derive(Clone, Copy)]
struct Purse {
    inventory: u64,
    id: u32,
    storage: u64,
    query: u64,
}

enum PendingTx {
    Wallet {
        inv: u64,
        before: i64,
        frames_left: u32,
    },
    Bank {
        before: i64,
        frames_left: u32,
    },
}

static GAME_BASE: AtomicUsize = AtomicUsize::new(0);
static PAY_READY: AtomicBool = AtomicBool::new(false);
static BANK_READY: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<PendingTx>> = Mutex::new(None);
static AUTO_REFILL_COOLDOWN: AtomicUsize = AtomicUsize::new(0);

/// Verifies the mapped title PE timestamp, size, and 12-byte function prologues.
pub fn init(base: usize, _size: usize) {
    GAME_BASE.store(base, Ordering::Release);
    if base < 0x10000 {
        return;
    }
    let mut pe = 0u32;
    let mut stamp = 0u32;
    let mut img_size = 0u32;
    if !read_val(base + 0x3C, &mut pe)
        || pe < 0x40
        || pe > 0x1000
        || !read_val(base + pe as usize + 8, &mut stamp)
        || !read_val(base + pe as usize + 0x18 + 0x38, &mut img_size)
    {
        return;
    }
    if stamp != EXPECTED_TIMESTAMP || img_size != EXPECTED_IMAGE_SIZE {
        return;
    }

    let base_ok = BASE_SIGS.iter().all(|&(rva, want)| {
        let mut got = [0u8; 12];
        read_val(base + rva, &mut got) && got == want
    });
    let pay_ok = base_ok
        && PAY_SIGS.iter().all(|&(rva, want)| {
            let mut got = [0u8; 12];
            read_val(base + rva, &mut got) && got == want
        });
    let bank_ok = pay_ok
        && BANK_PAY_SIGS.iter().all(|&(rva, want)| {
            let mut got = [0u8; 12];
            read_val(base + rva, &mut got) && got == want
        });

    PAY_READY.store(pay_ok, Ordering::Release);
    BANK_READY.store(bank_ok, Ordering::Release);

    if pay_ok {
        tracing::info!(
            wallet_tx = pay_ok,
            bank_tx = bank_ok,
            "[CBT] Director Mode native wallet & BuckMe bank transactions ready"
        );
    }
}

pub fn is_ready() -> bool {
    PAY_READY.load(Ordering::Acquire)
}

pub fn is_bank_ready() -> bool {
    BANK_READY.load(Ordering::Acquire)
}

/// Credits pocket cash to the currently controlled character's wallet via the
/// game's real payment transaction (`K_PAY_RVA`), capped at `$20,000`.
/// Must be called on the game's elected script thread!
pub fn credit_wallet(ped_ref: Entity, amount: i64, fill_to_cap: bool) -> Result<String, String> {
    if !is_ready() {
        return Err("Wallet transactions unavailable on this build".into());
    }
    if amount <= 0 && !fill_to_cap {
        return Err("Invalid cash amount".into());
    }
    let base = GAME_BASE.load(Ordering::Acquire);
    let purse = ped_purse(base, ped_ref).ok_or_else(|| "Player wallet not ready yet".to_owned())?;

    // SAFETY: prologue verified in `init`.
    let ready: ReadyFn = unsafe { std::mem::transmute(base + K_READY_RVA) };
    if unsafe { ready(purse.id, purse.storage) } == 0 {
        return Err("Player inventory not ready yet".into());
    }

    let inv_cash: InventoryCashFn = unsafe { std::mem::transmute(base + K_INVENTORY_CASH_RVA) };
    let before = unsafe { inv_cash(purse.inventory) };
    if before < 0 || before > K_BUCKME_CAP {
        return Err("Could not read current wallet balance".into());
    }
    if before >= K_WALLET_CAP {
        return Ok(format!(
            "Wallet already full (${before} / $20,000 cap — use BuckMe Bank!)"
        ));
    }

    let room = K_WALLET_CAP - before;
    let pay_amt = if fill_to_cap { room } else { amount.min(room) };
    if pay_amt <= 0 {
        return Ok(format!("Wallet already at ${before}"));
    }

    let mut none_tx = 0u32;
    if !read_val(base + K_NO_TRANSACTION_RVA, &mut none_tx) {
        return Err("Could not read transaction sentinel".into());
    }
    let mut tx = none_tx;
    let flags = 0u8;
    let pay: PayFn = unsafe { std::mem::transmute(base + K_PAY_RVA) };
    unsafe { pay(purse.query, &mut tx, K_MONEY_ITEM, pay_amt, K_PAY_REASON, &flags) };
    if tx == none_tx {
        return Err("Game refused wallet payment (try again in free roam)".into());
    }

    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(PendingTx::Wallet {
            inv: purse.inventory,
            before,
            frames_left: 90,
        });
    }
    Ok(format!("Depositing +${pay_amt} into Wallet..."))
}

/// Credits money into the story character's BuckMe Bank account via the game's
/// real deposit transaction (`K_NEW_TRANSACTION_RVA` -> `K_FIND_SLOTS_RVA` ->
/// `K_MAKE_CHANGE_RVA` -> `K_ADD_CHANGE_RVA` -> `K_COMMIT_RVA`).
/// Must be called on the game's elected script thread!
pub fn credit_bank(amount: i64, fill_to_cap: bool) -> Result<String, String> {
    if !is_bank_ready() {
        return Err("BuckMe Bank transactions unavailable on this build".into());
    }
    if amount <= 0 && !fill_to_cap {
        return Err("Invalid bank amount".into());
    }
    let base = GAME_BASE.load(Ordering::Acquire);
    let purse = story_purse(base).ok_or_else(|| "Story bank account not ready yet".to_owned())?;

    // SAFETY: all function prologues verified in `init`.
    let ready: ReadyFn = unsafe { std::mem::transmute(base + K_READY_RVA) };
    if unsafe { ready(purse.id, purse.storage) } == 0 {
        return Err("Inventory not ready yet".into());
    }

    let get_bank: BalanceFn = unsafe { std::mem::transmute(base + K_BANK_RVA) };
    let before = unsafe { get_bank() };
    if before < 0 {
        return Err("Could not read BuckMe Bank balance".into());
    }
    if before >= K_BUCKME_CAP {
        return Ok(format!("BuckMe Bank already maxed (${before})!"));
    }

    let pay_amt = if fill_to_cap {
        K_BUCKME_CAP - before
    } else {
        amount.min(K_BUCKME_CAP - before)
    };
    if pay_amt <= 0 {
        return Ok(format!("BuckMe Bank already at ${before}!"));
    }

    let get_def: CurrencyDefFn = unsafe { std::mem::transmute(base + K_CURRENCY_DEF_RVA) };
    let def = unsafe { get_def(K_BANK_BUCKET) };
    if def.is_null() {
        return Err("Bank currency definition unavailable".into());
    }

    let mut none_tx = 0u32;
    let mut no_item_id = [0u8; 16];
    if !read_val(base + K_NO_TRANSACTION_RVA, &mut none_tx)
        || !read_val(base + K_NO_ITEM_ID_RVA, &mut no_item_id)
    {
        return Err("Could not read bank transaction sentinels".into());
    }

    let new_tx: NewTransactionFn = unsafe { std::mem::transmute(base + K_NEW_TRANSACTION_RVA) };
    let mut tx = unsafe { new_tx(purse.query, K_PAY_REASON, 0, 0) };
    if tx < 0x10000 {
        return Err("Game refused to open bank transaction".into());
    }

    let mut slots = SlotList {
        capacity: 4,
        count: 0,
        data: std::ptr::null_mut(),
        own: [0u8; 4 * K_SLOT_SIZE],
    };
    slots.data = slots.own.as_mut_ptr();

    let find_slots: FindSlotsFn = unsafe { std::mem::transmute(base + K_FIND_SLOTS_RVA) };
    let found = unsafe {
        find_slots(
            purse.query,
            K_MONEY_ITEM,
            pay_amt,
            &mut slots,
            def,
            std::ptr::null_mut(),
        )
    } != 0;

    let make_change: MakeChangeFn = unsafe { std::mem::transmute(base + K_MAKE_CHANGE_RVA) };
    let add_change: AddChangeFn = unsafe { std::mem::transmute(base + K_ADD_CHANGE_RVA) };
    let free_change: FreeChangeFn = unsafe { std::mem::transmute(base + K_FREE_CHANGE_RVA) };

    let mut fits = 0i64;
    if found && !slots.data.is_null() {
        let count = (slots.count as usize).min(64);
        for k in 0..count {
            let slot_ptr = unsafe { slots.data.add(k * K_SLOT_SIZE) };
            let mut f0 = 0u64;
            let mut f8 = 0u64;
            let mut part = 0i64;
            let mut slot_id = 0u32;
            if !read_val(slot_ptr as usize, &mut f0)
                || !read_val(slot_ptr as usize + 0x08, &mut f8)
                || !read_val(slot_ptr as usize + 0x20, &mut part)
                || !read_val(slot_ptr as usize + 0x30, &mut slot_id)
            {
                continue;
            }
            if slot_id == 0 || f0 == 0 || f8 == 0 || part <= 0 {
                continue;
            }
            let mut change = AlignedChange([0u8; 0x200]);
            let id_buf = AlignedId(no_item_id);
            unsafe {
                make_change(
                    change.0.as_mut_ptr(),
                    K_MONEY_ITEM,
                    part,
                    slot_ptr,
                    slot_id,
                    0,
                    K_PAY_REASON,
                    id_buf.0.as_ptr(),
                    0,
                    1,
                );
                add_change(tx, change.0.as_mut_ptr(), 0);
                free_change(change.0.as_mut_ptr());
            }
            fits = fits.saturating_add(part);
        }
    }

    let mut tx_changes = 0u32;
    let _ = read_val(tx as usize + K_TX_CHANGES_OFF, &mut tx_changes);

    let mut transaction = none_tx;
    if tx_changes > 0 {
        let commit: CommitFn = unsafe { std::mem::transmute(base + K_COMMIT_RVA) };
        unsafe { commit(purse.query, &mut transaction, &mut tx) };
    } else {
        // Delete unused transaction via vtable slot 3.
        let mut vtbl = 0usize;
        let mut dtor = 0usize;
        if read_val(tx as usize, &mut vtbl) && read_val(vtbl + 3 * 8, &mut dtor) && dtor >= 0x10000 {
            let del: DeleteTransactionFn = unsafe { std::mem::transmute(dtor) };
            unsafe { del(tx, 1) };
        }
    }

    if !slots.data.is_null() && slots.data != slots.own.as_mut_ptr() {
        let free_fn: FreeFn = unsafe { std::mem::transmute(base + K_FREE_RVA) };
        unsafe { free_fn(slots.data.cast()) };
    }

    if transaction == none_tx {
        if found && slots.count > 0 && fits == 0 {
            return Err("BuckMe Bank is full for your current story progress!".into());
        }
        return Err("Game refused BuckMe Bank deposit (try again in free roam)".into());
    }

    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(PendingTx::Bank {
            before,
            frames_left: 120,
        });
    }
    Ok(format!("Depositing +${fits} into BuckMe Bank..."))
}

/// Polls any in-flight wallet/bank transaction once per frame on the script thread
/// (non-blocking). Refreshes the HUD and returns a confirmation message once booked.
pub fn poll_pending(ped_ref: Entity, auto_refill_wallet: bool) -> Option<String> {
    let base = GAME_BASE.load(Ordering::Acquire);
    if base < 0x10000 || !is_ready() {
        return None;
    }

    let mut guard = PENDING.lock().ok()?;
    if let Some(pending) = guard.as_mut() {
        match pending {
            PendingTx::Wallet {
                inv,
                before,
                frames_left,
            } => {
                let inv_cash: InventoryCashFn =
                    unsafe { std::mem::transmute(base + K_INVENTORY_CASH_RVA) };
                let now = unsafe { inv_cash(*inv) };
                if now > *before && now <= K_BUCKME_CAP {
                    refresh_hud(base);
                    *guard = None;
                    return Some(format!("Wallet Cash: ${now}!"));
                }
                if *frames_left == 0 {
                    let prev = *before;
                    *guard = None;
                    return Some(format!("Wallet stayed at ${prev} (try again in free roam)"));
                }
                *frames_left -= 1;
            }
            PendingTx::Bank {
                before,
                frames_left,
            } => {
                let get_bank: BalanceFn = unsafe { std::mem::transmute(base + K_BANK_RVA) };
                let now = unsafe { get_bank() };
                if now > *before {
                    let delta = now - *before;
                    *guard = None;
                    larp_gpu::overlay::director::show_buckme_toast("choc0", delta);
                    return Some(format!("BuckMe Bank: ${now}!"));
                }
                if *frames_left == 0 {
                    let prev = *before;
                    *guard = None;
                    return Some(format!("BuckMe Bank stayed at ${prev}"));
                }
                *frames_left -= 1;
            }
        }
        return None;
    }
    drop(guard);

    // Optional Auto-Refill Wallet ($20k): checks once every 60 frames (~2s) when idle.
    if auto_refill_wallet && ped_ref.valid() {
        let tick = AUTO_REFILL_COOLDOWN.fetch_add(1, Ordering::Relaxed);
        if tick % 60 == 0 {
            if let Some(purse) = ped_purse(base, ped_ref) {
                let inv_cash: InventoryCashFn =
                    unsafe { std::mem::transmute(base + K_INVENTORY_CASH_RVA) };
                let cur = unsafe { inv_cash(purse.inventory) };
                if (0..K_WALLET_CAP).contains(&cur) {
                    let _ = credit_wallet(ped_ref, K_WALLET_CAP - cur, true);
                }
            }
        }
    }

    None
}

fn ped_purse(base: usize, ped_ref: Entity) -> Option<Purse> {
    if !ped_ref.valid() {
        return None;
    }
    let pref = PedRef {
        a: ped_ref.a,
        b: ped_ref.b,
    };
    // SAFETY: prologues verified in `init`.
    let ped_ent_fn: PedEntityFn = unsafe { std::mem::transmute(base + K_PED_ENTITY_RVA) };
    let entity = unsafe { ped_ent_fn(&pref) };
    if entity < 0x10000 {
        return None;
    }
    let mut handle = 0u32;
    if !read_val(entity as usize + K_PED_HANDLE_OFF, &mut handle) || handle == 0 {
        return None;
    }
    let get_ent: EntityFromHandleFn =
        unsafe { std::mem::transmute(base + K_ENTITY_FROM_HANDLE_RVA) };
    let inv = unsafe { get_ent(handle) };
    purse_from_inventory(inv)
}

fn story_purse(base: usize) -> Option<Purse> {
    let mut info = 0u64;
    if !read_val(base + K_INFO_RVA, &mut info) || info < 0x10000 {
        return None;
    }
    let mut handle = 0u32;
    if !read_val(info as usize + K_PED_HANDLE_OFF, &mut handle) || handle == 0 {
        return None;
    }
    // SAFETY: prologue verified in `init`.
    let get_ent: EntityFromHandleFn =
        unsafe { std::mem::transmute(base + K_ENTITY_FROM_HANDLE_RVA) };
    let inv = unsafe { get_ent(handle) };
    purse_from_inventory(inv)
}

fn purse_from_inventory(inv: u64) -> Option<Purse> {
    if inv < 0x10000 {
        return None;
    }
    let mut id = 0u32;
    let mut storage = 0u64;
    let mut query = 0u64;
    if !read_val(inv as usize + 0x0C, &mut id)
        || !read_val(inv as usize + 0x10, &mut storage)
        || !read_val(inv as usize + K_QUERY_OFF, &mut query)
        || !is_readable_range(query as usize, 8)
    {
        return None;
    }
    Some(Purse {
        inventory: inv,
        id,
        storage,
        query,
    })
}

fn refresh_hud(base: usize) {
    // SAFETY: all balance getters & HUD notifier prologues verified in `init`.
    let get_cash: BalanceFn = unsafe { std::mem::transmute(base + K_CASH_RVA) };
    let get_bank: BalanceFn = unsafe { std::mem::transmute(base + K_BANK_RVA) };
    let get_stash: BalanceFn = unsafe { std::mem::transmute(base + K_STASH_RVA) };
    let get_total: BalanceFn = unsafe { std::mem::transmute(base + K_TOTAL_RVA) };
    let hud: HudFn = unsafe { std::mem::transmute(base + K_HUD_RVA) };
    let cash = unsafe { get_cash() };
    let bank = unsafe { get_bank() };
    let stash = unsafe { get_stash() };
    let total = unsafe { get_total() };
    unsafe { hud(total, cash, stash, bank) };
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
            if got == 0
                || mbi.State != MEM_COMMIT
                || (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0
            {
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

fn read_val<T: Copy>(addr: usize, out: &mut T) -> bool {
    if !is_readable_range(addr, std::mem::size_of::<T>()) {
        return false;
    }
    // SAFETY: range verified committed and readable above.
    unsafe {
        *out = std::ptr::read_unaligned(addr as *const T);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_list_matches_game_abi_layout() {
        assert_eq!(std::mem::offset_of!(SlotList, data), 0x08);
        assert_eq!(std::mem::offset_of!(SlotList, own), 0x10);
        assert_eq!(std::mem::align_of::<SlotList>(), 16);
        assert_eq!(std::mem::align_of::<PedRef>(), 16);
        assert_eq!(std::mem::align_of::<AlignedChange>(), 16);
        assert_eq!(std::mem::align_of::<AlignedId>(), 16);
    }
}
