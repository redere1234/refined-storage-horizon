//! 1.17.0: more of Refined Storage.
//!
//! - **Bloques de almacenamiento 1k / 4k / 16k / 64k**: a storage block is a disc that sits in the
//!   world. It joins the network like a Drive (its one hidden slot holds its own disc, made when
//!   it is placed) and stores up to its size. 2.1.3: broken, its item carries the disc with
//!   everything on it (RS 2), and placed again the disc goes back in.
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

// 2.1.3: a storage block and its disc are one thing (RS 2). Broken by a player, the block item
// carries the disc (contents included) and no disc drops; placed again, that disc goes back in.
// A block makes a new disc only once, the first time it ticks without one, so breaking and
// placing it can't mint discs. Broken any other way (an explosion) the game drops the disc from
// the container; then the block item is marked empty and makes no disc when placed: the disc
// goes back in with a right click.

/// The block entity's flag: it has had its disc (made it, got it back, or came empty).
pub(crate) const K_HAS_HAD_DISC: &str = "rsh_disco_hecho";
/// The block item's custom data: the disc it carries (its saved stack).
pub(crate) const K_CARRIED_DISC: &str = "rsh_disco";
/// The block item's custom data: its disc dropped by itself; it makes none.
pub(crate) const K_EMPTY_BLOCK: &str = "rsh_vacio";

/// What a broken storage block's item takes with it.
#[derive(Clone, Debug)]
pub(crate) enum Carry {
    /// The disc's saved stack, and the disc (dropped by itself if the block item went missing).
    Disc(Compound, ItemStack),
    Empty,
}

/// Breaks under way: the block's position → what its item takes (set before the drops are built).
static CARRY: std::sync::Mutex<Option<std::collections::HashMap<[i32; 3], Carry>>> = std::sync::Mutex::new(None);
/// The storage block items (registration), to find the block among a break's drops.
static STORAGE_ITEMS: std::sync::Mutex<Vec<ItemKey>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn register_storage_item(key: ItemKey) {
    if let Ok(mut v) = STORAGE_ITEMS.lock() {
        v.push(key);
    }
}

fn set_carry(pos: [i32; 3], c: Carry) {
    if let Ok(mut m) = CARRY.lock() {
        let m = m.get_or_insert_with(Default::default);
        if m.len() > 256 {
            m.clear();
        }
        m.insert(pos, c);
    }
}

fn has_carry(pos: [i32; 3]) -> bool {
    CARRY.lock().ok().and_then(|m| m.as_ref().map(|m| m.contains_key(&pos))).unwrap_or(false)
}

fn take_carry(pos: [i32; 3]) -> Option<Carry> {
    CARRY.lock().ok()?.as_mut()?.remove(&pos)
}

/// Whether a storage block's tick makes its disc: never when it has one, nor once it has had one.
pub(crate) fn should_make_disc(nbt: &Compound, has_disc: bool) -> bool {
    !has_disc && nbt.get(&K_HAS_HAD_DISC.into()).is_none()
}

/// What the block item of a block being removed takes, when nothing carries its disc: the
/// container drops a disc that is still inside, so the item is empty; a block that never had a
/// disc drops plain (it makes its disc when placed).
pub(crate) fn removal_carry(disc_inside: bool, has_had_disc: bool) -> Option<Carry> {
    (disc_inside || has_had_disc).then_some(Carry::Empty)
}

/// The block item with what it carries written on it.
pub(crate) fn mark_block_item(stack: &ItemStack, carry: &Carry) -> Option<ItemStack> {
    let mut data = crate::autocraft::custom_data(stack).unwrap_or_default();
    data.remove(&K_CARRIED_DISC.into());
    data.remove(&K_EMPTY_BLOCK.into());
    match carry {
        Carry::Disc(c, _) => data.insert(K_CARRIED_DISC.into(), Tag::Compound(c.clone())),
        Carry::Empty => data.insert(K_EMPTY_BLOCK.into(), Tag::Byte(1)),
    };
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut s = stack.clone();
    s.apply_components(&patch).ok()?;
    Some(s)
}

/// What a placed block item brings: Some(Some(disc)) a disc, Some(None) an empty block, None a
/// new block (it makes its disc).
pub(crate) fn placed_carry(host: &dyn Host, stack: &ItemStack) -> Option<Option<ItemStack>> {
    let data = crate::autocraft::custom_data(stack)?;
    if let Some(Tag::Compound(c)) = data.get(&K_CARRIED_DISC.into()) {
        return Some(ItemStack::from_nbt(host, c));
    }
    data.get(&K_EMPTY_BLOCK.into()).map(|_| None)
}

/// A break's drops (`block_drops`): the storage block's item takes what `carry` says. When the
/// block item isn't among them, the carried disc drops by itself, so nothing is lost.
pub(crate) fn apply_carry(drops: &mut Vec<ItemDrop>, carry: Carry, is_block_item: impl Fn(&ItemStack) -> bool, at: [f64; 3]) {
    if let Some(d) = drops.iter_mut().find(|d| is_block_item(&d.stack)) {
        if let Some(s) = mark_block_item(&d.stack, &carry) {
            d.stack = s;
            return;
        }
    }
    if let Carry::Disc(_, disc) = carry {
        drops.push(ItemDrop::new(disc, at, [0.0, 0.1, 0.0], 10));
    }
}

/// `block_drops` for the storage blocks.
pub fn storage_block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    let Some(block) = level.state_block(event.state) else { return };
    if !is_storage_block(block) {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let Some(carry) = take_carry(pos) else { return };
    let keys = STORAGE_ITEMS.lock().map(|v| v.clone()).unwrap_or_default();
    let at = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
    apply_carry(event.drops, carry, |s| keys.contains(&s.item()), at);
}

/// 1.43.0: the storage blocks have RS 2's screen (filter, priority, access, void, redstone);
/// their own disc stays out of sight.
pub const STORAGE_MENU: &str = "refined_storage_horizon:bloque_almacen";

pub fn storage_container() -> ModContainer {
    ModContainer { slots: 1, faces: std::array::from_fn(|_| Vec::new()), inputs: vec![], outputs: vec![], menu: Some(STORAGE_MENU.into()), ..Default::default() }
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
        if let Some(no) = crate::rs2::guard_open(host, click) {
            return Some(no);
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

    /// 2.1.3: a player's break takes the disc out first, so the block item carries it (the
    /// container drops nothing then). Only when the break drops the block (`will_harvest`).
    /// 2.1.3: RS 2's «Construir» when a player breaks it, too.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        if let Some(keep) = crate::rs2::guard_break(host, event.player, event.pos) {
            return Some(keep);
        }
        if !event.will_harvest {
            return None;
        }
        let player = host.player(event.player)?;
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let level = host.level(&dim)?;
        let entity = host.block_entity(level, event.pos)?;
        let disc = almacen::be_slot(&*host, entity, 0)?;
        let nbt = disc.to_nbt(&*host)?;
        if almacen::be_set(host, entity, 0, None) {
            set_carry(event.pos, Carry::Disc(nbt, disc));
        }
        None
    }

    /// 1.20.0: a bucket on a fluid storage block fills or empties it, network or not.
    /// 2.1.3: its own kind of disc on an empty storage block goes in.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let stack_id = click.stack.map(|s| s.item().id(&*host)).unwrap_or_default();
        if !stack_id.is_empty() {
            let level = host.level(click.dimension.key().id())?;
            let id = level.block(&*host, click.pos).map(|b| b.id(&*host)).unwrap_or_default();
            if storage_disc(&id) == Some(stack_id.as_str()) {
                let entity = host.block_entity(level, click.pos)?;
                if almacen::be_slot(&*host, entity, 0).is_some() {
                    return None;
                }
                if click.side != LogicalSide::Server {
                    return Some(InteractionResult::Success);
                }
                if let Some(no) = crate::rs2::guard_open(host, click) {
                    return Some(no);
                }
                let player = host.player(click.player)?;
                let disc = click.stack?.clone();
                let slot = match click.hand {
                    Hand::Off => 40,
                    _ => player.selected_slot(&*host)? as u32,
                };
                if almacen::be_set(host, entity, 0, almacen::keep_count(disc.clone(), 1)) {
                    let mut flag = Compound::new();
                    flag.insert(K_HAS_HAD_DISC.into(), Tag::Byte(1));
                    let _ = entity.merge_data(host, flag);
                    let _ = player.set_inventory_slot(host, slot, almacen::keep_count(disc.clone(), disc.count().saturating_sub(1)));
                }
                return Some(InteractionResult::SuccessServer);
            }
        }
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
        // 2.1.3: RS 2's permissions when it is on a guarded network.
        let dim = click.dimension.key().id().to_string();
        if !crate::rs2::check_at(host, click.player, &dim, click.pos, crate::rs2::PERM_INSERT | crate::rs2::PERM_EXTRACT) {
            return Some(InteractionResult::Consume);
        }
        let player = host.player(click.player)?;
        let entity = host.block_entity(level, click.pos)?;
        crate::fluidos::bucket_use(host, player, click.hand, level, click.pos, crate::fluidos::Store::Own(entity), None);
        Some(InteractionResult::SuccessServer)
    }
}

/// 2.1.3: a storage block item put down: its carried disc goes back in, or it stays empty.
pub struct StorageBlockItem;

#[mod_api::horizon_part]
impl ItemPart for StorageBlockItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(carry) = placed_carry(&*host, event.stack) else { return };
        let dim = event.placer.and_then(|p| p.dimension(&*host)).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let Some(level) = host.level(&dim) else { return };
        let Some(entity) = host.block_entity(level, event.pos) else { return };
        if let Some(disc) = carry {
            let _ = almacen::be_set(host, entity, 0, Some(disc));
        }
        let mut flag = Compound::new();
        flag.insert(K_HAS_HAD_DISC.into(), Tag::Byte(1));
        let _ = entity.merge_data(host, flag);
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
        // 2.6.6: what RS 3.5's Priority screen set for this block.
        let applied = crate::rsui::apply_settings(&dim, pos, &mut event.entity.nbt);
        if (time + phase).rem_euclid(20) != 0 && !applied {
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
            if !data_changed && !applied {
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
        // 2.1.3: the disc is made once (a block that had one, or came empty, makes none).
        if !should_make_disc(&event.entity.nbt, has_disc) {
            if !data_changed && !applied {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            return;
        }
        event.entity.nbt.insert(K_HAS_HAD_DISC.into(), Tag::Byte(1));
        let id = level.block(&*host, pos).map(|b| b.id(&*host)).unwrap_or_default();
        let disc = storage_disc(&id)
            .and_then(|d| Identifier::parse(d).ok())
            .and_then(|i| host.item_key(&i))
            .and_then(|k| ItemStack::new(k, 1));
        match (disc, event.entity.items.first_mut()) {
            (Some(d), Some(slot)) => *slot = Some(d),
            _ => {
                event.entity.nbt.remove(&K_HAS_HAD_DISC.into());
                if !data_changed && !applied {
                    *event.reply = BlockEntityTickReply::Unchanged;
                }
            }
        }
    }

    /// 2.1.3: removed by anything but a player's harvest, the container drops the disc still
    /// inside: the block item goes empty.
    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if has_carry(pos) {
            return;
        }
        let inside = event.entity.items.first().is_some_and(|s| s.is_some());
        let had = event.entity.nbt.get(&K_HAS_HAD_DISC.into()).is_some();
        if let Some(c) = removal_carry(inside, had) {
            set_carry(pos, c);
        }
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: almacen::STORE_X + almacen::DRIVE_W,
            height: almacen::DRIVE_H,
            slots: vec![None],
            inventory_y: 141.0,
            inventory_x: almacen::STORE_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None, ..Default::default() })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let title = storage_title(host, event.block);
        almacen::storage_screen_draw(host, &mut *event.draw, event.origin, event.data, &title, false);
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [event.at[0] - almacen::STORE_X, event.at[1]];
        crate::rscfg::store_click(event.data, almacen::DD_RS, at, event.right, crate::rscfg::prio_target(_host), STORAGE_MENU)
    }

    fn screen_tooltip(&self, _host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let at = [event.at[0] - almacen::STORE_X, event.at[1]];
        let tip = crate::rscfg::store_tooltip(event.data, almacen::DD_RS, at, crate::rscfg::prio_target(_host));
        if !tip.is_empty() {
            event.lines.extend(tip);
        } else if almacen::inside_rect(almacen::store_bar(false), at) {
            event.lines.push(almacen::store_bar_tip(event.data));
        }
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

/// 2.3.1: with an exact filter, `stack`'s components count too.
pub(crate) fn ext_allows(host: &dyn Host, f: &almacen::Filter, stack: &ItemStack) -> bool {
    let key = almacen::key_for(host, f, Some(stack));
    f.passes(&stack.item().id(host), key.as_deref())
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
    // 2.2.0: the SDK's live views of the slots that hold something (`non_empty_views`).
    for view in non_empty_views(host, &*cap) {
        let Some(r) = view.resource(host) else { continue };
        let n = view.amount(host);
        if n == 0 {
            continue;
        }
        let Some(proto) = r.to_stack(1) else { continue };
        if !ext_allows(&*host, filter, &proto) {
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

/// 2.2.0: the access mode (RS 2: insert and extract, insert only, extract only) of the
/// external storage at `pos`.
fn ext_access(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> i32 {
    crate::rscfg::StoreCfg::read(host, level, pos).access
}

/// Takes up to `amount` of `proto` from the inventory an external storage reaches.
pub fn external_extract(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], proto: &ItemStack, amount: u32) -> u32 {
    let Some(t) = external_target(host, level, pos) else { return 0 };
    let filter = ext_filter(&*host, level, pos);
    extract_at(host, level, pos, t, &filter, proto, amount)
}

/// 2.1.2: [`external_extract`] on a known inventory.
pub(crate) fn extract_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], t: [i32; 3], filter: &almacen::Filter, proto: &ItemStack, amount: u32) -> u32 {
    if amount == 0 || !ext_allows(&*host, filter, proto) {
        return 0;
    }
    let Some(cap) = ext_cap(host, level, pos, t) else { return 0 };
    let Some(want) = almacen::stack_key(&*host, proto) else { return 0 };
    // 2.2.0: the access mode is the handler itself (`ExtractionOnly` / `InsertionOnly`), so an
    // insert-only external storage never gives anything back, whoever asks.
    let access = ext_access(&*host, level, pos);
    let handler = crate::adaptadores::with_access(&*cap, access);
    let mut got = 0u32;
    for view in non_empty_views(host, &*handler) {
        if got >= amount {
            break;
        }
        let Some(r) = view.resource(host) else { continue };
        let Some(one) = r.to_stack(1) else { continue };
        if almacen::stack_key(&*host, &one).as_deref() != Some(want.as_str()) {
            continue;
        }
        let n = view.amount(host).min(amount - got);
        if n == 0 {
            continue;
        }
        got += host.transaction(|h, tx| Ok::<u32, ()>(view.extract(h, tx, n))).unwrap_or(0).min(n);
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
    if left == 0 || !ext_allows(&*host, filter, stack) {
        return left;
    }
    let Some(cap) = ext_cap(host, level, pos, t) else { return left };
    let access = ext_access(&*host, level, pos);
    let handler = crate::adaptadores::with_access(&*cap, access);
    let res = ItemResource::of(stack);
    let put = host.transaction(|h, tx| Ok::<u32, ()>(handler.insert_any(h, tx, &res, left))).unwrap_or(0).min(left);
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
    ModContainer { slots: 1, faces: std::array::from_fn(|_| Vec::new()), inputs: vec![], outputs: vec![], menu: Some(RELAY_MENU.into()), ..Default::default() }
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

/// 2.6.6: RS 3.5's `RelayScreen` (`AbstractFilterScreen` without upgrades, `generic_filter.png`,
/// 176 × 137, «Inventory» at 42, the inventory at 55) with its side buttons at the left
/// (`addSideButton`: x = −20, y = 6 + 20i): redstone mode, pass-through, then energy, security,
/// autocrafting and storage (kept in their places, hidden while passing everything).
const RELAY_X: f32 = crate::rscfg::SIDE_X;
const RELAY_W: f32 = 176.0;
const RELAY_H: f32 = 137.0;
const RELAY_INV_Y: f32 = 55.0;
/// The pass buttons in RS 3.5's order, as indexes of `RB_PASS` / `RB_BITS`.
const RELAY_ORDER: [usize; 5] = [0, 1, 2, 4, 3];

/// Side button `i` (0 redstone, 1.. the pass buttons in [`RELAY_ORDER`]), from the panel.
fn relay_button_rect(i: usize) -> [f32; 4] {
    crate::rscfg::side(i)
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
        let mut powered = level.block_property(&*host, pos, "powered").is_some_and(|v| v == "true");
        // 2.1.6: also read redstone here, so a signal that changed while no neighbour update
        // reached the relay (chunk load, signal set before placement) still switches it.
        let signal = level.has_neighbor_signal(&*host, pos);
        if signal != powered {
            host.set_block_property(pos, "powered", if signal { "true" } else { "false" });
            powered = signal;
            crate::energia::bump();
        }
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
        Some(Screen {
            width: RELAY_X + RELAY_W,
            height: RELAY_H,
            slots: vec![None],
            inventory_y: RELAY_INV_Y,
            inventory_x: RELAY_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
            ..Default::default()
        })
    }
    fn screen_draw(&self, _h: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = [event.origin[0] + RELAY_X, event.origin[1]];
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let (rs, pass, on) = (if d.is_empty() { RELAY_DEFAULT_RS } else { g(0) }, if d.is_empty() { RELAY_DEFAULT_PASS } else { g(1) }, g(2) != 0);
        let draw = &mut *event.draw;
        let tex = "refined_storage_horizon:gui/rs/generic_filter";
        let dark = crate::rscfg::TEXT_DARK;
        if draw.sprite(tex, [0.0, 0.0, RELAY_W, RELAY_H], [o[0], o[1], RELAY_W, RELAY_H], None) {
            // The port's relay has no filter: its row shows the relay's state instead.
            draw.fill([o[0] + 7.0, o[1] + 19.0, 162.0, 18.0], 0xFFC6_C6C6);
        } else {
            almacen::draw_panel_bg(draw, o[0], o[1], RELAY_W, RELAY_H);
            almacen::player_slots(draw, [o[0], o[1] + RELAY_INV_Y - 84.0]);
        }
        crate::rscfg::title(draw, o, tr!("rsh.relay"));
        crate::rscfg::inventory_label(draw, o, RELAY_INV_Y - 13.0);
        crate::rscfg::button(draw, o, relay_button_rect(0), crate::rscfg::IC_RS[rs.clamp(0, 2) as usize]);
        let through = pass & PASS_THROUGH != 0;
        for (slot, &i) in RELAY_ORDER.iter().enumerate() {
            if i > 0 && through {
                continue;
            }
            let yes = pass & RB_BITS[i] != 0;
            almacen::draw_side_button(draw, o, relay_button_rect(slot + 1), 108 + 2 * i as u8 + (!yes) as u8, yes);
        }
        let state = if on { (tr!("rsh.active_joins_the_two_networks"), 0xFF2E_7D32) } else { (tr!("rsh.inactive_by_redstone_splits_the_network"), 0xFFB0_2020) };
        almacen::text_fit(draw, state.0, [o[0] + 8.0, o[1] + 19.0], 160.0, state.1, false);
        let line = if through {
            tr!("rsh.pass_all_the_network_passes_as_is").to_string()
        } else {
            let names = [tr!("rsh.energy"), tr!("rsh.security_2"), tr!("rsh.storage_2"), tr!("rsh.autocrafting_2")];
            let on: Vec<&str> = (0..4).filter(|&i| pass & RB_BITS[i + 1] != 0).map(|i| names[i]).collect();
            if on.is_empty() { tr!("rsh.only_joins_the_network_nothing_else_pass").into() } else { tr!("rsh.passes", on.join(", ")) }
        };
        almacen::text_fit(draw, &line, [o[0] + 8.0, o[1] + 29.0], 160.0, dark, false);
    }
    fn screen_click(&self, _h: &dyn ClientHost, e: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [e.at[0] - RELAY_X, e.at[1]];
        let through = e.data.get(1).copied().unwrap_or(RELAY_DEFAULT_PASS) & PASS_THROUGH != 0;
        if almacen::inside_rect(relay_button_rect(0), at) {
            return Some(if e.right { RB_RS + 100 } else { RB_RS });
        }
        for (slot, &i) in RELAY_ORDER.iter().enumerate() {
            if (i == 0 || !through) && almacen::inside_rect(relay_button_rect(slot + 1), at) {
                return Some(RB_PASS[i]);
            }
        }
        None
    }
    fn screen_tooltip(&self, _h: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let at = [event.at[0] - RELAY_X, event.at[1]];
        let d = event.data;
        let rs = d.first().copied().unwrap_or(RELAY_DEFAULT_RS);
        let pass = d.get(1).copied().unwrap_or(RELAY_DEFAULT_PASS);
        let through = pass & PASS_THROUGH != 0;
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
            let hit = RELAY_ORDER
                .iter()
                .enumerate()
                .find(|&(slot, &i)| (i == 0 || !through) && almacen::inside_rect(relay_button_rect(slot + 1), at))
                .map(|(_, &i)| i);
            match hit {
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
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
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

    /// SDK ee172b7: the writing host is `neighbor_changed_v2` again (`neighbor_changed` reads only).
    fn neighbor_changed_v2(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedV2Event) {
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

// ----------------------------------------------------------------- Desmontar discos (RS 2)

/// 2.4.0: the storage part an empty disc is made from (None for the creative ones).
pub fn disc_part(id: &str) -> Option<String> {
    let name = id.strip_prefix("refined_storage_horizon:")?;
    if let Some(size) = name.strip_prefix("disco_fluido_") {
        return (size != "creativo").then(|| format!("refined_storage_horizon:pieza_fluido_{size}"));
    }
    let size = name.strip_prefix("disco_")?;
    (size != "creativo").then(|| format!("refined_storage_horizon:pieza_almacen_{size}"))
}

/// 2.4.0: as in RS 2, Shift + right click in the air with an empty disc takes it apart: the
/// storage part stays in the hand and the Disk Housing goes to the inventory.
pub struct DiscTakeApart;

#[mod_api::horizon_part]
impl ItemPart for DiscTakeApart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let player = host.player(event.player)?;
        if !red::sneaking(&*host, player) || event.stack.count() != 1 {
            return None;
        }
        let id = event.stack.item().id(&*host);
        let part = disc_part(&id)?;
        let empty = if crate::fluidos::is_fluid_disk(&id) {
            crate::fluidos::entries(event.stack).is_empty()
        } else {
            almacen::disk_usage(event.stack).1 == 0
        };
        if !empty {
            return None;
        }
        let part = almacen::stack_of_id(&*host, &part)?;
        let housing = almacen::stack_of_id(&*host, "refined_storage_horizon:carcasa_disco")?;
        let slot = match event.hand {
            Hand::Off => 40,
            _ => player.selected_slot(&*host)? as u32,
        };
        player.set_inventory_slot(host, slot, Some(part)).ok()?;
        let _ = player.give_stack(host, housing);
        Some(InteractionResult::SuccessServer)
    }
}
