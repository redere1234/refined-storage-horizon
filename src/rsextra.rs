//! 1.17.0: more of Refined Storage.
//!
//! - **Bloques de almacenamiento 1k / 4k / 16k / 64k**: a storage block is a disc that sits in the
//!   world. It joins the network like a Drive (its one hidden slot holds its own disc, made when
//!   it is placed) and stores up to its size. Broken, it drops itself and its disc with
//!   everything on it.
//! - **Almacenamiento externo**: the inventory behind it (or in front) becomes part of the
//!   network's storage, as in Refined Storage. Panels list it, take from it and, once the discs
//!   are full, put into it.
//! - **Relay de red**: carries the network like a cable, but not while it gets a redstone signal.
//! - **Llave inglesa**: right click turns a block of the mod (or any block with a facing) to the
//!   next side.

use mod_api::*;

use crate::almacen::{self, Source};
use crate::{red, rsnet};

pub const RELAY: &str = "refined_storage_horizon:relay_red";
pub const EXTERNAL: &str = "refined_storage_horizon:almacenamiento_externo";
pub const WRENCH: &str = "refined_storage_horizon:llave_inglesa";
pub const STORAGE_ENTITY: &str = "bloque_almacen";
pub const STORAGE_BLOCKS: [&str; 10] = [
    "refined_storage_horizon:bloque_almacen_1k",
    "refined_storage_horizon:bloque_almacen_4k",
    "refined_storage_horizon:bloque_almacen_16k",
    "refined_storage_horizon:bloque_almacen_64k",
    "refined_storage_horizon:bloque_fluido_64k",
    "refined_storage_horizon:bloque_fluido_256k",
    "refined_storage_horizon:bloque_fluido_1024k",
    "refined_storage_horizon:bloque_fluido_4096k",
    // 1.27.0: RS 2's creative storage blocks.
    "refined_storage_horizon:bloque_almacen_creativo",
    "refined_storage_horizon:bloque_fluido_creativo",
];
/// Source kind of an external storage (the inventory next to it).
pub const SRC_EXTERNAL: i32 = 4;

/// The disc a storage block keeps inside.
pub fn storage_disc(block: &str) -> Option<&'static str> {
    Some(match block {
        "refined_storage_horizon:bloque_almacen_1k" => "refined_storage_horizon:disco_1k",
        "refined_storage_horizon:bloque_almacen_4k" => "refined_storage_horizon:disco_4k",
        "refined_storage_horizon:bloque_almacen_16k" => "refined_storage_horizon:disco_16k",
        "refined_storage_horizon:bloque_almacen_64k" => "refined_storage_horizon:disco_64k",
        "refined_storage_horizon:bloque_fluido_64k" => "refined_storage_horizon:disco_fluido_64k",
        "refined_storage_horizon:bloque_fluido_256k" => "refined_storage_horizon:disco_fluido_256k",
        "refined_storage_horizon:bloque_fluido_1024k" => "refined_storage_horizon:disco_fluido_1024k",
        "refined_storage_horizon:bloque_fluido_4096k" => "refined_storage_horizon:disco_fluido_4096k",
        "refined_storage_horizon:bloque_almacen_creativo" => "refined_storage_horizon:disco_creativo",
        "refined_storage_horizon:bloque_fluido_creativo" => "refined_storage_horizon:disco_fluido_creativo",
        _ => return None,
    })
}

pub fn is_storage_block(block: &str) -> bool {
    storage_disc(block).is_some()
}

/// 1.43.0: the storage blocks have RS 2's screen (filter, priority, access, void, redstone);
/// their own disc stays out of sight.
pub const STORAGE_MENU: &str = "refined_storage_horizon:bloque_almacen";

pub fn storage_container() -> ModContainer {
    ModContainer { slots: 1, faces: std::array::from_fn(|_| Vec::new()), inputs: vec![], outputs: vec![], menu: Some(STORAGE_MENU.into()) }
}

/// Nothing goes in a storage block's hidden disc slot by hand.
pub struct StorageMenu;

#[mod_api::horizon_part]
impl MenuPart for StorageMenu {
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if matches!(event.container, MenuContainer::Main) {
            event.may_place = false;
            event.max_stack = 1;
        }
    }
}

/// A storage block: puts its own disc in its slot and shows whether its network works.
pub struct StorageBlock;

#[mod_api::horizon_part]
impl BlockPart for StorageBlock {
    /// 1.43.0: a right click opens RS 2's storage block screen (the iron block template opens
    /// none by itself).
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.side != LogicalSide::Server {
            return Some(InteractionResult::Success);
        }
        crate::rscfg::remember_open(click.player, click.dimension.key().id().to_string(), click.pos);
        let level = host.level(click.dimension.key().id())?;
        let entity = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let _ = player.open_menu(host, entity);
        Some(InteractionResult::SuccessServer)
    }

    fn state_for_placement(&self, _level: &dyn LevelHost, _event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        None
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }

    /// 1.20.0: a bucket on a fluid storage block fills or empties it, network or not.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let stack_id = click.stack.map(|s| s.item().id(&*host)).unwrap_or_default();
        if !crate::fluidos::is_container_id(&stack_id) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let id = level.block(&*host, click.pos).map(|b| b.id(&*host)).unwrap_or_default();
        if !is_fluid_block(&id) {
            return None;
        }
        if click.side != LogicalSide::Server {
            return Some(InteractionResult::Success);
        }
        let player = host.player(click.player)?;
        let entity = host.block_entity(level, click.pos)?;
        crate::fluidos::bucket_use(host, player, click.hand, level, click.pos, crate::fluidos::Store::Own(entity), None);
        Some(InteractionResult::SuccessServer)
    }
}

/// 1.20.0: the fluid storage blocks.
pub fn is_fluid_block(block: &str) -> bool {
    storage_disc(block).is_some_and(crate::fluidos::is_fluid_disk)
}

#[mod_api::horizon_part]
impl BlockEntityPart for StorageBlock {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let time = level.game_time(&*host).unwrap_or(0);
        let phase = (pos[0] * 5 + pos[2] * 3 + pos[1]).rem_euclid(20) as i64;
        if (time + phase).rem_euclid(5) == 0 {
            crate::rscfg::publish_filter(&(dim.clone(), pos), &event.entity.nbt, true, time);
        }
        if (time + phase).rem_euclid(20) != 0 {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let net = rsnet::network(&*host, level, &dim, pos, time);
        let on = rsnet::active(&net, time) && crate::rscfg::redstone_ok(&*host, level, pos, &event.entity.nbt);
            rsnet::show_active(host, level, pos, on);
        // 1.43.0: the screen's numbers (as the Drive's).
        let data = storage_data(&*host, level, pos, event.entity.items.first().cloned().flatten(), &event.entity.nbt);
        let data_changed = event.entity.data != data;
        if data_changed {
            event.entity.data = data;
        }
        let has_disc = event.entity.items.first().is_some_and(|s| s.is_some());
        if has_disc {
            if !data_changed {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            // 1.20.0: what pipes put in a fluid block's small tank goes to its disc.
            let id = level.block(&*host, pos).map(|b| b.id(&*host)).unwrap_or_default();
            if is_fluid_block(&id)
                && let Some(entity) = host.block_entity(level, pos)
            {
                crate::fluidos::flush(host, level, pos, crate::fluidos::Store::Own(entity));
            }
            return;
        }
        let id = level.block(&*host, pos).map(|b| b.id(&*host)).unwrap_or_default();
        let disc = storage_disc(&id)
            .and_then(|d| Identifier::parse(d).ok())
            .and_then(|i| host.item_key(&i))
            .and_then(|k| ItemStack::new(k, 1));
        match (disc, event.entity.items.first_mut()) {
            (Some(d), Some(slot)) => *slot = Some(d),
            _ => {
                if !data_changed {
                    *event.reply = BlockEntityTickReply::Unchanged;
                }
            }
        }
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: almacen::DRIVE_W,
            height: almacen::DRIVE_H,
            slots: vec![None],
            inventory_y: 141.0,
            inventory_x: 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let title = storage_title(host, event.block);
        almacen::storage_screen_draw(host, &mut *event.draw, event.origin, event.data, &title, false);
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        crate::rscfg::store_click(event.data, almacen::DD_RS, event.at, event.right)
    }

    fn screen_tooltip(&self, _host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let tip = crate::rscfg::store_tooltip(event.data, almacen::DD_RS, event.at);
        event.lines.extend(tip);
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if !crate::rscfg::handle(event.context.id, &mut event.entity.nbt) {
            crate::rscfg::handle_filter(&*host, event.context.id, &mut event.entity.nbt, event.carried.as_ref());
        }
    }
}

/// The storage block's own translated name ("Creative Fluid Storage Block", "64B Fluid Storage
/// Block"), built from its id only if the game has no name for it.
fn storage_title(host: &dyn ClientHost, block: &str) -> String {
    if let Some(name) = crate::lang::block_name(host, block) {
        return name;
    }
    let size = block.rsplit('_').next().unwrap_or("");
    if block.contains("fluido") {
        tr!("rsh.fluid_storage_block", size)
    } else {
        tr!("rsh.storage_block", size)
    }
}

/// The storage block's screen numbers: the Drive's layout (one disc).
fn storage_data(host: &dyn Host, level: LevelRef, pos: [i32; 3], disc: Option<ItemStack>, nbt: &Compound) -> Vec<i32> {
    let (mut used, mut cap, mut types) = (0u64, 0u64, 0u64);
    if let Some(d) = disc {
        let id = d.item().id(host);
        let c = almacen::disk_capacity(&id);
        if c > 0 {
            let (t, n) = almacen::disk_usage(&d);
            used = n;
            cap = c;
            types = t;
        } else {
            let e = crate::fluidos::entries(&d);
            cap = crate::fluidos::fluid_capacity(&id);
            used = e.iter().map(|(_, n)| n).sum();
            types = e.len() as u64;
        }
    }
    let s = |v: u64| {
        let v = v.min((1u64 << 30) - 1);
        ((v >> 15) as i32, (v & 0x7FFF) as i32)
    };
    let (uh, ul) = s(used);
    let (ch, cl) = s(cap);
    let mut data = vec![1, uh, ul, ch, cl, types.min(32767) as i32];
    data.extend(crate::rscfg::store_data(host, level, pos, nbt));
    data
}

/// The inventory an external storage at `pos` works on: behind it first (its head, where the
/// player looked when placing it), then in front; never a block of a network, a cable or a
/// helper.
pub fn external_target(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    #[cfg(test)]
    if let Some(t) = TEST_TARGETS.with(|m| m.borrow().get(&pos).copied()) {
        return Some(t);
    }
    let facing = facing_of(&*host, level, pos);
    pick_target(red::port_targets(pos, &facing), |t| {
        let Some(tid) = level.block(&*host, t).map(|b| b.id(&*host)) else { return false };
        !almacen::is_network_block(&tid) && ext_cap(host, level, pos, t).is_some()
    })
}

/// 2.1.2: the first of `candidates` that `usable` accepts (the order is the port's).
pub fn pick_target(candidates: Vec<[i32; 3]>, mut usable: impl FnMut([i32; 3]) -> bool) -> Option<[i32; 3]> {
    candidates.into_iter().find(|t| usable(*t))
}

#[cfg(test)]
thread_local! {
    /// Tests: the inventory each external storage reaches (the fake host keeps neither block
    /// properties nor block ids).
    pub static TEST_TARGETS: std::cell::RefCell<std::collections::HashMap<[i32; 3], [i32; 3]>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

fn facing_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    level.block_property(host, pos, "facing").unwrap_or_default()
}

/// 2.1.2: the inventory at `t` as the external storage at `pos` touches it. As in RS 2 (and as
/// the Importador since 1.35.1) through the face that looks at the external storage first, so
/// blocks that only answer for a side (many mods' machines and storages) are found too; the
/// whole inventory when that side reaches no slot.
pub(crate) fn ext_cap(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], t: [i32; 3]) -> Option<Capability<dyn ResourceHandler<ItemResource>>> {
    if let Some(side) = red::face_toward(t, pos)
        && let Some(cap) = level.capability(host, &ITEMS, t, Some(side))
        && cap.size(host) > 0
    {
        return Some(cap);
    }
    level.capability(host, &ITEMS, t, None)
}

/// 1.38.5: the filter of an external storage (its port screen): what the network sees and
/// stores there. Empty: everything.
fn ext_filter(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> almacen::Filter {
    host.block_entity(level, pos).and_then(|e| e.data(host)).map(|d| almacen::Filter::read(&d)).unwrap_or_default()
}

pub(crate) fn ext_allows(f: &almacen::Filter, id: &str) -> bool {
    f.ids.is_empty() || f.ids.iter().any(|x| x == id) != f.except
}

/// Everything an external storage reaches: (key, one-item prototype, count).
pub fn external_contents(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<(String, ItemStack, u64)> {
    let Some(t) = external_target(host, level, pos) else { return Vec::new() };
    let filter = ext_filter(&*host, level, pos);
    contents_at(host, level, pos, t, &filter)
}

/// 2.1.2: what the inventory at `t` holds, as the external storage at `pos` sees it through
/// `filter`; the same item in several slots is one entry.
pub(crate) fn contents_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], t: [i32; 3], filter: &almacen::Filter) -> Vec<(String, ItemStack, u64)> {
    let Some(cap) = ext_cap(host, level, pos, t) else { return Vec::new() };
    let mut out: Vec<(String, ItemStack, u64)> = Vec::new();
    for i in 0..cap.size(host) {
        let Some(r) = cap.resource(host, i) else { continue };
        let n = cap.amount(host, i);
        if n == 0 {
            continue;
        }
        let Some(proto) = r.to_stack(1) else { continue };
        if !ext_allows(filter, &proto.item().id(&*host)) {
            continue;
        }
        let Some(key) = almacen::stack_key(&*host, &proto) else { continue };
        match out.iter_mut().find(|e| e.0 == key) {
            Some(e) => e.2 += n as u64,
            None => out.push((key, proto, n as u64)),
        }
    }
    out
}

/// Takes up to `amount` of `proto` from the inventory an external storage reaches.
pub fn external_extract(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], proto: &ItemStack, amount: u32) -> u32 {
    let Some(t) = external_target(host, level, pos) else { return 0 };
    let filter = ext_filter(&*host, level, pos);
    extract_at(host, level, pos, t, &filter, proto, amount)
}

/// 2.1.2: [`external_extract`] on a known inventory.
pub(crate) fn extract_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], t: [i32; 3], filter: &almacen::Filter, proto: &ItemStack, amount: u32) -> u32 {
    if amount == 0 || !ext_allows(filter, &proto.item().id(&*host)) {
        return 0;
    }
    let Some(cap) = ext_cap(host, level, pos, t) else { return 0 };
    let Some(want) = almacen::stack_key(&*host, proto) else { return 0 };
    let mut got = 0u32;
    for i in 0..cap.size(host) {
        if got >= amount {
            break;
        }
        let Some(r) = cap.resource(host, i) else { continue };
        let Some(one) = r.to_stack(1) else { continue };
        if almacen::stack_key(&*host, &one).as_deref() != Some(want.as_str()) {
            continue;
        }
        let n = cap.amount(host, i).min(amount - got);
        if n == 0 {
            continue;
        }
        got += host.transaction(|h, tx| Ok::<u32, ()>(cap.extract(h, tx, i, &r, n))).unwrap_or(0).min(n);
    }
    got
}

/// Puts up to `left` of `stack` into the inventory an external storage reaches; what is left.
pub fn external_insert(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: &ItemStack, left: u32) -> u32 {
    let Some(t) = external_target(host, level, pos) else { return left };
    let filter = ext_filter(&*host, level, pos);
    insert_at(host, level, pos, t, &filter, stack, left)
}

/// 2.1.2: [`external_insert`] on a known inventory.
pub(crate) fn insert_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], t: [i32; 3], filter: &almacen::Filter, stack: &ItemStack, left: u32) -> u32 {
    if left == 0 || !ext_allows(filter, &stack.item().id(&*host)) {
        return left;
    }
    let Some(cap) = ext_cap(host, level, pos, t) else { return left };
    let res = ItemResource::of(stack);
    let put = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert_any(h, tx, &res, left))).unwrap_or(0).min(left);
    left - put
}

/// 2.1.2: the tanks an external storage at `pos` reaches (RS 2's external storage keeps
/// liquids too): behind it first, then in front, through the face that looks at it.
pub fn external_tanks(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<([i32; 3], Capability<dyn ResourceHandler<FluidResource>>)> {
    #[cfg(test)]
    let cands: Vec<[i32; 3]> = TEST_TARGETS.with(|m| m.borrow().get(&pos).copied()).into_iter().collect();
    #[cfg(not(test))]
    let cands = red::port_targets(pos, &facing_of(&*host, level, pos));
    for t in cands {
        #[cfg(not(test))]
        {
            let Some(tid) = level.block(&*host, t).map(|b| b.id(&*host)) else { continue };
            if almacen::is_network_block(&tid) {
                continue;
            }
        }
        if let Some(side) = red::face_toward(t, pos)
            && let Some(cap) = level.capability(host, &FLUIDS, t, Some(side))
            && cap.size(host) > 0
        {
            return Some((t, cap));
        }
        if let Some(cap) = level.capability(host, &FLUIDS, t, None)
            && cap.size(host) > 0
        {
            return Some((t, cap));
        }
    }
    None
}

pub fn is_external(s: &Source) -> bool {
    s.kind == SRC_EXTERNAL
}

// ------------------------------------------------------------------ 1.46.0: Relay options

pub const RELAY_MENU: &str = "refined_storage_horizon:relay_red";
pub const RELAY_ENTITY: &str = "relay_red";
const K_RELAY_RS: &str = "relay_rs";
const K_RELAY_PASS: &str = "relay_pasar";
/// Bit of «Pasar todo» (pass-through); the others are `rsnet::PASS_*`.
pub const PASS_THROUGH: i32 = 16;
pub const RELAY_DEFAULT_PASS: i32 = PASS_THROUGH | rsnet::PASS_ALL as i32;
/// Redstone modes: 0 ignore, 1 only with a signal, 2 only without one (the relay before 1.46.0).
pub const RELAY_DEFAULT_RS: i32 = 2;
pub const RB_RS: i32 = 1;
pub const RB_PASS: [i32; 5] = [2, 3, 4, 5, 6];
const RB_BITS: [i32; 5] = [PASS_THROUGH, rsnet::PASS_ENERGY as i32, rsnet::PASS_SECURITY as i32, rsnet::PASS_STORAGE as i32, rsnet::PASS_AUTOCRAFTING as i32];

static RELAYS: std::sync::Mutex<Option<std::collections::HashMap<(String, [i32; 3]), (i32, i32)>>> = std::sync::Mutex::new(None);

pub fn relay_container() -> ModContainer {
    ModContainer { slots: 1, faces: std::array::from_fn(|_| Vec::new()), inputs: vec![], outputs: vec![], menu: Some(RELAY_MENU.into()) }
}

/// A relay's (redstone mode, pass bits); a relay without settings acts as before 1.46.0.
pub fn relay_cfg(dk: &str, pos: [i32; 3]) -> (i32, i32) {
    almacen::with(&RELAYS, |m| m.get(&(dk.to_string(), pos)).copied()).unwrap_or((RELAY_DEFAULT_RS, RELAY_DEFAULT_PASS))
}

fn read_relay(nbt: &Compound) -> (i32, i32) {
    let rs = match nbt.get(&K_RELAY_RS.into()) {
        Some(_) => almacen::read_int(nbt, K_RELAY_RS).clamp(0, 2),
        None => RELAY_DEFAULT_RS,
    };
    let pass = match nbt.get(&K_RELAY_PASS.into()) {
        Some(_) => almacen::read_int(nbt, K_RELAY_PASS) & RELAY_DEFAULT_PASS,
        None => RELAY_DEFAULT_PASS,
    };
    (rs, pass)
}

/// Whether the relay carries the network with this redstone mode and signal.
pub fn relay_active(mode: i32, powered: bool) -> bool {
    match mode {
        0 => true,
        1 => powered,
        _ => !powered,
    }
}

/// What the relay lets through: everything in pass-through mode, else the chosen parts.
pub fn relay_mask(pass: i32) -> u8 {
    if pass & PASS_THROUGH != 0 { rsnet::PASS_ALL } else { (pass & rsnet::PASS_ALL as i32) as u8 }
}

fn publish_relay(dim: &str, pos: [i32; 3], cfg: (i32, i32)) {
    let dk = dim.trim_start_matches("minecraft:").to_string();
    let old = almacen::with(&RELAYS, |m| m.insert((dk, pos), cfg));
    if old != Some(cfg) && !(old.is_none() && cfg == (RELAY_DEFAULT_RS, RELAY_DEFAULT_PASS)) {
        crate::energia::bump();
    }
}

fn relay_button_rect(i: usize) -> [f32; 4] {
    [8.0 + 20.0 * i as f32, 46.0, 18.0, 18.0]
}

/// The relay's screen: RS 2's side buttons (redstone, pass-through, energy, security,
/// storage, autocrafting) and what they mean.
pub struct RelayEntity;

#[mod_api::horizon_part]
impl BlockPart for RelayEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for RelayEntity {
    fn block_entity_ticks(&self, _h: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else { return };
        let time = level.game_time(&*host).unwrap_or(0);
        if (time + (pos[0] * 7 + pos[2] * 3 + pos[1]) as i64).rem_euclid(20) != 0 {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let cfg = read_relay(&event.entity.nbt);
        publish_relay(&dim, pos, cfg);
        let powered = level.block_property(&*host, pos, "powered").is_some_and(|v| v == "true");
        let data = vec![cfg.0, cfg.1, relay_active(cfg.0, powered) as i32];
        if event.entity.data != data {
            event.entity.data = data;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let id = event.context.id;
        let pos = event.context.pos;
        let dim = host.dimension().to_string();
        let (mut rs, mut pass) = read_relay(&event.entity.nbt);
        if id == RB_RS || id == RB_RS + 100 {
            rs = if id == RB_RS { (rs + 1) % 3 } else { (rs + 2) % 3 };
        } else if let Some(i) = RB_PASS.iter().position(|b| *b == id) {
            pass ^= RB_BITS[i];
        } else {
            return;
        }
        event.entity.nbt.insert(K_RELAY_RS.into(), Tag::Int(rs));
        event.entity.nbt.insert(K_RELAY_PASS.into(), Tag::Int(pass));
        publish_relay(&dim, pos, (rs, pass));
        if event.entity.data.len() >= 2 {
            event.entity.data[0] = rs;
            event.entity.data[1] = pass;
        }
        crate::energia::bump();
    }
    fn screen(&self, _h: &dyn Host, _e: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen { width: 176.0, height: 167.0, slots: vec![None], inventory_y: 84.0, inventory_x: 8.0, own_labels: true, own_background: true, recipe_book: None, recipe_book_toggle: None })
    }
    fn screen_draw(&self, _h: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = event.origin;
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let (rs, pass, on) = (if d.is_empty() { RELAY_DEFAULT_RS } else { g(0) }, if d.is_empty() { RELAY_DEFAULT_PASS } else { g(1) }, g(2) != 0);
        let draw = &mut *event.draw;
        almacen::machine_frame(draw, o, 176.0, 167.0, "");
        let dark = 0xFF40_4040;
        almacen::text_fit(draw, tr!("rsh.relay"), [o[0] + 7.0, o[1] + 6.0], 162.0, dark, false);
        draw.text(tr!("rsh.inventory"), [o[0] + 8.0, o[1] + 73.0], dark, false);
        almacen::player_slots(draw, [o[0], o[1]]);
        crate::rscfg::button(draw, o, relay_button_rect(0), crate::rscfg::IC_RS[rs.clamp(0, 2) as usize]);
        let through = pass & PASS_THROUGH != 0;
        for i in 0..5 {
            if i > 0 && through {
                continue;
            }
            let yes = pass & RB_BITS[i] != 0;
            almacen::draw_side_button(draw, o, relay_button_rect(i + 1), 108 + 2 * i as u8 + (!yes) as u8, yes);
        }
        let state = if on { (tr!("rsh.active_joins_the_two_networks"), 0xFF2E_7D32) } else { (tr!("rsh.inactive_by_redstone_splits_the_network"), 0xFFB0_2020) };
        almacen::text_fit(draw, state.0, [o[0] + 8.0, o[1] + 20.0], 160.0, state.1, false);
        let line = if through {
            tr!("rsh.pass_all_the_network_passes_as_is").to_string()
        } else {
            let names = [tr!("rsh.energy"), tr!("rsh.security_2"), tr!("rsh.storage_2"), tr!("rsh.autocrafting_2")];
            let on: Vec<&str> = (0..4).filter(|&i| pass & RB_BITS[i + 1] != 0).map(|i| names[i]).collect();
            if on.is_empty() { tr!("rsh.only_joins_the_network_nothing_else_pass").into() } else { tr!("rsh.passes", on.join(", ")) }
        };
        almacen::text_fit(draw, &line, [o[0] + 8.0, o[1] + 34.0], 160.0, dark, false);
    }
    fn screen_click(&self, _h: &dyn ClientHost, e: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = e.at;
        let through = e.data.get(1).copied().unwrap_or(RELAY_DEFAULT_PASS) & PASS_THROUGH != 0;
        if almacen::inside_rect(relay_button_rect(0), at) {
            return Some(if e.right { RB_RS + 100 } else { RB_RS });
        }
        for i in 0..5 {
            if (i == 0 || !through) && almacen::inside_rect(relay_button_rect(i + 1), at) {
                return Some(RB_PASS[i]);
            }
        }
        None
    }
    fn screen_tooltip(&self, _h: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let at = event.at;
        let d = event.data;
        let rs = d.first().copied().unwrap_or(RELAY_DEFAULT_RS);
        let pass = d.get(1).copied().unwrap_or(RELAY_DEFAULT_PASS);
        let lines: Vec<String> = if almacen::inside_rect(relay_button_rect(0), at) {
            crate::rscfg::redstone_tip(rs)
        } else {
            let t = [
                (tr!("rsh.pass_all"), tr!("rsh.passes_the_input_network_to_the_output_a")),
                (tr!("rsh.pass_energy"), tr!("rsh.passes_energy_from_the_input_network_to")),
                (tr!("rsh.pass_security"), tr!("rsh.passes_security_from_the_input_network_t")),
                (tr!("rsh.pass_storage"), tr!("rsh.passes_storage_from_the_input_network_to")),
                (tr!("rsh.pass_autocrafting"), tr!("rsh.passes_autocrafting_patterns_from_the_in")),
            ];
            match (0..5).find(|&i| almacen::inside_rect(relay_button_rect(i + 1), at)) {
                Some(i) => vec![format!("{}: {}", t[i].0, if pass & RB_BITS[i] != 0 { tr!("rsh.yes") } else { tr!("rsh.no") }), format!("§7{}", t[i].1)],
                None => return,
            }
        };
        event.lines.extend(lines);
    }
}

/// The relay: a redstone signal (read when a neighbour changes, set on its next tick as `lit`)
/// stops it carrying the network. 1.46.0: as its redstone mode says.
pub struct Relay(pub BlockKey);

#[mod_api::horizon_part]
impl BlockPart for Relay {
    /// 1.46.0: its screen (RS 2's options), with the «Abrir» permission.
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.side != LogicalSide::Server {
            return None;
        }
        let dim = click.dimension.key().id().to_string();
        if !crate::rs2::check_at(host, click.player, &dim, click.pos, crate::rs2::PERM_OPEN) {
            return Some(InteractionResult::Consume);
        }
        None
    }

    fn state_for_placement(&self, _level: &dyn LevelHost, _event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        None
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }

    fn neighbor_changed(&self, level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let _ = level.schedule_block_tick(pos, self.0, 1);
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let powered = level.has_neighbor_signal(pos);
        let want = if powered { "true" } else { "false" };
        if level.set_block_property(pos, "powered", want, 3) {
            crate::energia::bump();
        }
        Flow::Continue
    }
}



/// The next side a wrench turns a block to.
pub fn next_facing(facing: &str) -> Option<&'static str> {
    Some(match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        "west" => "up",
        "up" => "down",
        "down" => "north",
        _ => return None,
    })
}

pub struct Wrench;

#[mod_api::horizon_part]
impl ItemPart for Wrench {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let pos = event.pos;
        let id = level.block(&*host, pos)?.id(&*host);
        if !id.starts_with("refined_storage_horizon:") {
            return None;
        }
        let facing = level.block_property(&*host, pos, "facing")?;
        let next = next_facing(&facing)?;
        // 1.24.0: blocks that only turn sideways skip up/down.
        if host.set_block_property(pos, "facing", next) || host.set_block_property(pos, "facing", "north") {
            crate::energia::bump();
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discs_and_turns() {
        assert_eq!(storage_disc("refined_storage_horizon:bloque_almacen_16k"), Some("refined_storage_horizon:disco_16k"));
        assert!(storage_disc("refined_storage_horizon:drive_almacen").is_none());
        assert_eq!(next_facing("west"), Some("up"));
        assert_eq!(next_facing("foo"), None);
    }
}
