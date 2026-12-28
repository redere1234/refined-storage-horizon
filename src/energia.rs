//! The network's energy, as in Refined Storage 2: the Controlador has its own buffer
//! ([`CONTROLLER_CAPACITY`]) that any other mod's generator or cable fills through the
//! `horizon:energy` capability on every face; the network's blocks spend from it every second
//! (`autocraft::Controller`). The Controlador creativo has infinite energy.
//!
//! Also the network epoch shared by the storage network's caches:
//!
//! a counter bumped whenever a network block or cable is placed or removed
//! (`state_for_placement` / `affect_neighbors_after_removal`), so cached networks look again at
//! once.


use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use mod_api::*;

use crate::almacen::{Key, with};

static EPOCH: AtomicU64 = AtomicU64::new(1);

/// Something joined or left a cable network.
pub fn bump() {
    EPOCH.fetch_add(1, Ordering::Relaxed);
}

pub fn epoch() -> u64 {
    EPOCH.load(Ordering::Relaxed)
}

/// The epoch each block last looked at its network with.
static SEEN: Mutex<Option<HashMap<Key, u64>>> = Mutex::new(None);

/// Whether the networks changed since the block at (`dim`, `pos`) last asked (true the first
/// time, e.g. after a restart).
pub fn changed(dim: &str, pos: [i32; 3]) -> bool {
    let e = epoch();
    with(&SEEN, |m| m.insert((dim.to_string(), pos), e) != Some(e))
}

/// The Controlador's energy buffer (FE), and the most it takes in per tick.
pub const CONTROLLER_CAPACITY: i32 = 32_000;
pub const CONTROLLER_RATE: i32 = 32_000;

/// The Controlador's buffer, registered on every controller block: filled from any face by
/// other mods, never drained by them.
pub fn controller_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: CONTROLLER_CAPACITY,
        max_insert: CONTROLLER_RATE,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6], ..Default::default() }
}

/// Portable Grid battery: 1,000 FE, charged and drained through Horizon's native block
/// capability. Both insertion and extraction are allowed on every face.
pub const PORTABLE_GRID_CAPACITY: i32 = 1_000;
pub const PORTABLE_GRID_OPERATION_COST: u32 = 5;
pub const PORTABLE_GRID_OPEN_COST: u32 = 5;

pub fn portable_grid_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: PORTABLE_GRID_CAPACITY,
        max_insert: PORTABLE_GRID_CAPACITY,
        max_extract: PORTABLE_GRID_CAPACITY,
        insert_faces: [true; 6],
        extract_faces: [true; 6],
        ..Default::default()
    }
}

/// Reads the placed Portable Grid's energy buffer (the Creative Grid has no buffer).
pub fn portable_grid_stored(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> u32 {
    level
        .capability(host, &ENERGY, pos, None)
        .map_or(0, |energy| energy.amount(host))
}

/// Checks one complete Portable Grid operation without changing its charge.
pub fn portable_grid_can_pay(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    amount: u32,
) -> bool {
    level
        .capability(host, &ENERGY, pos, None)
        .is_some_and(|energy| energy.amount(host) >= amount)
}

/// Charges a Portable Grid atomically. No partial debit is left when the buffer is short.
pub fn drain_portable_grid(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    amount: u32,
) -> bool {
    let Some(energy) = level.capability(host, &ENERGY, pos, None) else {
        return false;
    };
    host.transaction(|transaction_host, tx| {
        if energy.amount(transaction_host) < amount {
            return Err(());
        }
        if energy.extract(transaction_host, tx, amount) == amount {
            Ok(())
        } else {
            Err(())
        }
    })
    .is_ok()
}

/// The energy the buffer holds, read from the block entity's saved `energy`.
pub fn stored(nbt: &Compound) -> u64 {
    match nbt.get(&"energy".into()) {
        Some(Tag::Int(n)) => (*n).max(0) as u64,
        Some(Tag::Long(n)) => (*n).max(0) as u64,
        Some(Tag::Short(n)) => (*n).max(0) as u64,
        _ => 0,
    }
}

/// Takes `amount` from the buffer, all or nothing.
pub fn draw(nbt: &mut Compound, amount: u32) -> bool {
    let have = stored(nbt);
    if have < amount as u64 {
        return false;
    }
    let left = (have - amount as u64).min(i32::MAX as u64) as i32;
    nbt.insert("energy".into(), Tag::Int(left));
    true
}

/// Whether the network blocks need energy at all (Options > Mods > Usar energía). Off, every
/// controller works without energy, as when the network has no energy mod to feed it.
pub fn required(host: &dyn Host) -> bool {
    let spec = setting_spec();
    let kept = host.setting("refined_storage_horizon", &spec.key);
    match spec.read(kept.as_deref()) {
        SettingValue::Toggle(v) => v,
        _ => true,
    }
}

pub fn setting_spec() -> SettingSpec {
    SettingSpec::toggle("usar_energia", "refined_storage_horizon.setting.usar_energia", true)
        .tooltip("refined_storage_horizon.setting.usar_energia.tooltip")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_buffer_rules() {
        assert!(changed("overworld", [1, 2, 3]));
        assert!(!changed("overworld", [1, 2, 3]));
        bump();
        assert!(changed("overworld", [1, 2, 3]));
        let mut nbt = Compound::new();
        assert!(!draw(&mut nbt, 1));
        assert!(draw(&mut nbt, 0));
        nbt.insert("energy".into(), Tag::Int(100));
        assert!(draw(&mut nbt, 60));
        assert_eq!(stored(&nbt), 40);
        assert!(!draw(&mut nbt, 41));
        assert_eq!(stored(&nbt), 40);
    }
}
