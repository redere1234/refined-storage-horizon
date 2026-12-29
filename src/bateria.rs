//! 2.6.0: RS 2's battery on the wireless items (Wireless Grid, Wireless Autocrafting Monitor,
//! Wireless Network Monitor), as `DefaultEnergyUsage` sets it: 1,000 FE, 5 to open, 5 for each
//! insert or extract through the Wireless Grid. The creative items have none.
//!
//! The energy lives in the item's `minecraft:custom_data` (`rs_energia`, as the Controller item
//! keeps its own) and is answered as `horizon:item_energy`, so any energy mod's charger fills it.
//! Spending it is optional (Options > Mods > «Wireless items use their battery», off by
//! default) so the wireless items of an existing world keep working without a charger.

use mod_api::*;

use crate::almacen::with;

pub const CAPACITY: u32 = 1000;
/// What one charger call may move in (RS 2 sets no limit; vanilla-like chargers move 100s).
pub const MAX_INSERT: u32 = 1000;
pub const COST_OPEN: u32 = 5;
pub const COST_INSERT: u32 = 5;
pub const COST_EXTRACT: u32 = 5;
const K_ENERGY: &str = "rs_energia";

/// The items with a battery (the creative ones have none).
pub const ITEMS: [&str; 3] = [crate::red::TERMINAL, crate::rs2::WIRELESS_MONITOR, crate::nmonitor::WIRELESS];

pub fn has_battery(id: &str) -> bool {
    ITEMS.contains(&crate::rsnet::canon(id))
}

/// The energy an item holds.
pub fn energy(stack: &ItemStack) -> u32 {
    match crate::autocraft::custom_data(stack).and_then(|d| d.get(&K_ENERGY.into()).cloned()) {
        Some(Tag::Int(v)) => (v.max(0) as u32).min(CAPACITY),
        Some(Tag::Long(v)) => (v.max(0) as u32).min(CAPACITY),
        _ => 0,
    }
}

/// The item holding `value` (0 removes the key).
pub fn with_energy(stack: &ItemStack, value: u32) -> Option<ItemStack> {
    let mut data = crate::autocraft::custom_data(stack).unwrap_or_default();
    if value == 0 {
        data.remove(&K_ENERGY.into());
    } else {
        data.insert(K_ENERGY.into(), Tag::Int(value.min(CAPACITY) as i32));
    }
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut s = stack.clone();
    s.apply_components(&patch).ok()?;
    Some(s)
}

/// `horizon:item_energy` for a wireless item at one place.
pub struct ItemBattery(pub ItemPlace);

impl ItemBattery {
    fn rewrite(&self, host: &mut dyn ServerHost, tx: &Transaction, value: u32, moved: u32) -> u32 {
        let Some(held) = self.0.stack(host) else { return 0 };
        let Some(one) = crate::almacen::keep_count(held, 1) else { return 0 };
        let Some(changed) = with_energy(&one, value) else { return 0 };
        if self.0.exchange(host, tx, &ItemResource::of(&changed), 1) == 1 { moved } else { 0 }
    }
}

impl EnergyHandler for ItemBattery {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.0.stack(host).map_or(0, |s| energy(&s))
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        CAPACITY
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        let held = self.amount(host);
        match amount.min(MAX_INSERT).min(CAPACITY.saturating_sub(held)) {
            0 => 0,
            went => self.rewrite(host, tx, held + went, went),
        }
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &Transaction, _amount: u32) -> u32 {
        // RS 2's wireless items only take energy in.
        0
    }
}

/// Whether the wireless items spend their battery (Options > Mods).
pub fn required(host: &dyn Host) -> bool {
    let spec = setting_spec();
    let kept = host.setting("refined_storage_horizon", &spec.key);
    match spec.read(kept.as_deref()) {
        SettingValue::Toggle(v) => v,
        _ => false,
    }
}

pub fn setting_spec() -> SettingSpec {
    SettingSpec::toggle("bateria_inalambrica", "refined_storage_horizon.setting.bateria_inalambrica", false)
        .tooltip("refined_storage_horizon.setting.bateria_inalambrica.tooltip")
}

/// Takes `amount` from the battery of the `ids` item `player` holds (the selected slot, the
/// off hand, then the rest of the inventory; the fullest first among equals). True when the
/// option is off or a creative item is held; false, with RS 2's message, when none has enough.
pub fn spend(host: &mut dyn ServerHost, who: u128, ids: &[&str], creative: &[&str], amount: u32) -> bool {
    if !required(&*host) {
        return true;
    }
    let Some(player) = host.player(who) else { return true };
    let slots = player.inventory_slots(&*host).unwrap_or_default();
    let sel = player.selected_slot(&*host).unwrap_or(0) as u32;
    let is = |st: &ItemStack, list: &[&str]| list.contains(&crate::rsnet::canon(&st.item().id(&*host)));
    if slots.iter().any(|(_, st)| is(st, creative)) {
        return true;
    }
    let mut best: Option<(u32, ItemStack, u32)> = None;
    for (slot, st) in slots.iter().filter(|(_, st)| is(st, ids)) {
        let e = energy(st);
        if e < amount {
            continue;
        }
        let rank = if *slot == sel { 2 } else if *slot == 40 { 1 } else { 0 };
        let better = match &best {
            None => true,
            Some((s, b, _)) => {
                let brank = if *s == sel { 2 } else if *s == 40 { 1 } else { 0 };
                rank > brank || (rank == brank && e > energy(b))
            }
        };
        if better {
            best = Some((*slot, st.clone(), e));
        }
    }
    let Some((slot, st, e)) = best else {
        let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.battery_empty")));
        return false;
    };
    let Some(one) = with_energy(&st, e - amount) else { return true };
    let _ = player.set_inventory_slot(host, slot, Some(one));
    true
}

/// The Wireless Grid's insert / extract cost, for a player using a grid through it.
pub fn spend_grid(host: &mut dyn ServerHost, who: u128, pos: [i32; 3], amount: u32) -> bool {
    let wireless = with(&crate::almacen::WIRELESS, |m| m.get(&who).copied()) == Some(pos);
    if !wireless {
        return true;
    }
    spend(host, who, &[crate::red::TERMINAL], &[crate::rs2::CREATIVE_TERMINAL], amount)
}

/// RS 2's energy bar under a wireless item, and its tooltip line.
pub struct BatteryBar;

#[mod_api::horizon_part]
impl ItemPart for BatteryBar {
    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let frac = energy(event.stack) as f64 / CAPACITY as f64;
        let width = (frac * 13.0).round() as i32;
        *event.bar = Some((width, crate::autocraft::bar_colour(frac)));
    }
}

pub fn tooltip(stack: &ItemStack, id: &str) -> Vec<String> {
    if !has_battery(id) && crate::rsnet::canon(id) != crate::rs2::PORTABLE_GRID {
        return Vec::new();
    }
    vec![format!("§7{}", tr!("rsh.battery_stored", crate::almacen::thousands(energy(stack) as u64), crate::almacen::thousands(CAPACITY as u64)))]
}

// ------------------------------------------------------------------ 2.6.0: Portable Grid

/// RS 2's Portable Grid battery: 1,000 FE in the block (filled from any face by an energy mod),
/// kept by its item when broken. The Creative Portable Grid has none.
pub fn portable_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer { capacity: CAPACITY as i32, max_insert: MAX_INSERT as i32, max_extract: 0, insert_faces: [true; 6], extract_faces: [false; 6], ..Default::default() }
}

/// Whether the Portable Grid at hand spends its battery (the option on, not the creative one).
pub fn portable_spends(host: &dyn Host, block: &str) -> bool {
    crate::rsnet::canon(block) == crate::rs2::PORTABLE_GRID && required(host)
}

/// Portable Grids being broken → the energy their item takes.
static CARRY: std::sync::Mutex<Option<std::collections::HashMap<[i32; 3], u64>>> = std::sync::Mutex::new(None);

/// Called when a player breaks a Portable Grid: remembers its energy for the drop.
pub fn carry_portable(host: &mut dyn ServerHost, player: u128, pos: [i32; 3]) {
    let Some(p) = host.player(player) else { return };
    let dim = p.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
    let Some(level) = host.level(&dim) else { return };
    if !level.block(&*host, pos).is_some_and(|b| crate::rsnet::canon(&b.id(&*host)) == crate::rs2::PORTABLE_GRID) {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let nbt = entity.data(&*host).unwrap_or_default();
    with(&CARRY, |m| {
        if m.len() > 64 {
            m.clear();
        }
        m.insert(pos, crate::energia::stored(&nbt));
    });
}

/// A Portable Grid's drop carries its energy (`block_drops`).
pub fn portable_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    let Some(block) = level.state_block(event.state) else { return };
    if crate::rsnet::canon(block) != crate::rs2::PORTABLE_GRID {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let Some(e) = with(&CARRY, |m| m.remove(&pos)) else { return };
    let want = PORTABLE_ITEM.lock().ok().and_then(|k| *k);
    for d in event.drops.iter_mut() {
        if Some(d.stack.item()) != want {
            continue;
        }
        if let Some(st) = with_energy(&d.stack, e.min(CAPACITY as u64) as u32) {
            d.stack = st;
        }
        break;
    }
}

/// The Portable Grid's item key (registration).
pub static PORTABLE_ITEM: std::sync::Mutex<Option<ItemKey>> = std::sync::Mutex::new(None);

/// The Portable Grid item: its energy bar and its energy back in the block when placed.
pub struct PortableItem;

#[mod_api::horizon_part]
impl ItemPart for PortableItem {
    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let frac = energy(event.stack) as f64 / CAPACITY as f64;
        *event.bar = Some(((frac * 13.0).round() as i32, crate::autocraft::bar_colour(frac)));
    }
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let e = energy(event.stack);
        if e == 0 {
            return;
        }
        let dim = event.placer.and_then(|p| p.dimension(&*host)).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let Some(level) = host.level(&dim) else { return };
        let Some(entity) = host.block_entity(level, event.pos) else { return };
        let mut c = Compound::new();
        c.insert("energy".into(), Tag::Int(e as i32));
        let _ = entity.merge_data(host, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_rules() {
        assert!(has_battery(crate::red::TERMINAL));
        assert!(has_battery(crate::nmonitor::WIRELESS));
        assert!(!has_battery(crate::rs2::CREATIVE_TERMINAL));
        assert_eq!(CAPACITY, 1000);
        assert_eq!((COST_OPEN, COST_INSERT, COST_EXTRACT), (5, 5, 5));
    }
}
