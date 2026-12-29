//! 1.18.0: fluids in the storage network, as in Refined Storage.
//!
//! - **Discos de fluidos 64k / 256k / 1024k / 4096k** (64, 256, 1.024 and 4.096 buckets) go in
//!   the Drive like item discs, and **Bloques de fluidos** are the same discs placed in the world.
//!   A disc keeps up to [`FLUID_TYPES`] liquids, each in millibuckets.
//! - **Panel de Fluidos** (Fluid Grid): right click with a full bucket stores it; with an empty
//!   bucket takes a bucket of the chosen liquid; empty hand lists what the network holds and,
//!   sneaking, chooses the next liquid.
//! - **Interfaz de Fluidos**: every second takes the liquid of the tank behind it into the discs
//!   and keeps the tank in front topped up with the liquid that tank already holds.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use mod_api::*;

use crate::almacen::{self, with};
use crate::{rsnet, tank};

pub const FLUID_GRID: &str = "refined_storage_horizon:panel_fluidos";
pub const FLUID_INTERFACE: &str = "refined_storage_horizon:interfaz_fluidos";
pub const INTERFACE_ENTITY: &str = "interfaz_fluidos";
const FLUID_KEY: &str = "ayudantes_disk_fluids";
/// Most liquids one fluid disc keeps.
pub const FLUID_TYPES: usize = 32;
/// 1.27.0: the creative fluid disc's capacity in millibuckets.
pub const FLUID_CREATIVE: u64 = 1 << 50;
/// Millibuckets the Fluid Interface moves each second, each way.
pub const INTERFACE_RATE: u32 = 4 * tank::BUCKET;
/// Electricity the network pays per bucket moved.
pub const COST_PER_BUCKET: u32 = 2;

/// A fluid disc's capacity in millibuckets (0: not a fluid disc).
pub fn fluid_capacity(id: &str) -> u64 {
    match id.strip_prefix("refined_storage_horizon:").unwrap_or("") {
        "disco_fluido_64k" => 64_000,
        "disco_fluido_256k" => 256_000,
        "disco_fluido_1024k" => 1_024_000,
        "disco_fluido_4096k" => 4_096_000,
        // 1.27.0: RS 2's Creative Fluid Storage Disk (as good as endless).
        "disco_fluido_creativo" => FLUID_CREATIVE,
        _ => 0,
    }
}

pub fn is_fluid_disk(id: &str) -> bool {
    fluid_capacity(id) > 0
}

/// The liquids on one disc: (fluid id, millibuckets).
pub fn entries(stack: &ItemStack) -> Vec<(String, u64)> {
    let Some(data) = crate::autocraft::custom_data(stack) else { return Vec::new() };
    let Some(Tag::List(list)) = data.get(&FLUID_KEY.into()) else { return Vec::new() };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(e) = t else { return None };
            let k = match e.get(&"k".into()) {
                Some(Tag::String(s)) => s.to_string().ok()?,
                _ => return None,
            };
            let n = match e.get(&"n".into()) {
                Some(Tag::Long(v)) => (*v).max(0) as u64,
                Some(Tag::Int(v)) => (*v).max(0) as u64,
                _ => 0,
            };
            (n > 0).then_some((k, n))
        })
        .collect()
}

/// The disc with its liquids replaced by `list`.
pub(crate) fn with_entries(stack: &ItemStack, list: &[(String, u64)]) -> Option<ItemStack> {
    let mut data = crate::autocraft::custom_data(stack).unwrap_or_default();
    let tags: Vec<Tag> = list
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(k, n)| {
            let mut e = Compound::new();
            e.insert("k".into(), Tag::String(k.as_str().into()));
            e.insert("n".into(), Tag::Long(*n as i64));
            Tag::Compound(e)
        })
        .collect();
    data.insert(FLUID_KEY.into(), Tag::List(tags));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut d = stack.clone();
    d.apply_components(&patch).ok()?;
    Some(d)
}

/// How much of `fluid` a disc of `cap` holding `list` can still take.
pub fn room(cap: u64, list: &[(String, u64)], fluid: &str) -> u64 {
    let used: u64 = list.iter().map(|(_, n)| n).sum();
    let free = cap.saturating_sub(used);
    if list.iter().any(|(k, _)| k == fluid) || list.len() < FLUID_TYPES { free } else { 0 }
}

/// 1.20.0: where liquids are kept: a network's discs, or one storage block's own disc.
#[derive(Clone, Copy)]
pub enum Store<'a> {
    Net(&'a rsnet::Net),
    Own(BlockEntityRef),
}

/// The fluid discs of a store: (block entity, slot, disc, capacity).
fn discs(host: &mut dyn ServerHost, level: LevelRef, store: Store<'_>) -> Vec<(BlockEntityRef, usize, ItemStack, u64)> {
    let mut out = Vec::new();
    let mut scan = |host: &mut dyn ServerHost, entity: BlockEntityRef, slots: usize| {
        for slot in 0..slots {
            let Some(d) = almacen::be_slot(&*host, entity, slot) else { continue };
            let cap = fluid_capacity(&d.item().id(&*host));
            if cap > 0 {
                out.push((entity, slot, d, cap));
            }
        }
    };
    match store {
        Store::Net(net) => {
            for &pos in &net.shape.drives {
                let Some(entity) = host.block_entity(level, pos) else { continue };
                scan(host, entity, almacen::DRIVE_SLOTS);
            }
        }
        Store::Own(entity) => scan(host, entity, 1),
    }
    out
}

/// What liquids the store holds, in millibuckets.
pub fn totals(host: &mut dyn ServerHost, level: LevelRef, store: Store<'_>) -> BTreeMap<String, u64> {
    let mut map = BTreeMap::new();
    for (_, _, d, _) in discs(host, level, store) {
        for (k, n) in entries(&d) {
            *map.entry(k).or_insert(0) += n;
        }
    }
    // 2.1.2: and the tanks of the network's External Storages.
    for (cap, _) in ext_tanks(host, level, store, |c| c.visible()) {
        for i in 0..cap.size(host) {
            let n = cap.amount(host, i);
            if n == 0 {
                continue;
            }
            let Some(fluid) = cap.resource(host, i).and_then(|r| r.fluid().clone().key().map(|k| k.id(&*host))) else { continue };
            *map.entry(fluid).or_insert(0) += n as u64;
        }
    }
    map
}

type Tanks = Capability<dyn ResourceHandler<FluidResource>>;

/// 2.2.0: the tanks a network's External Storages reach, each once, in priority order, where
/// `ok` lets (their redstone and access modes), with each one's access mode.
fn ext_tanks(host: &mut dyn ServerHost, level: LevelRef, store: Store<'_>, ok: impl Fn(&crate::rscfg::StoreCfg) -> bool) -> Vec<(Tanks, i32)> {
    let Store::Net(net) = store else { return Vec::new() };
    let mut seen: Vec<[i32; 3]> = Vec::new();
    let mut out = Vec::new();
    let mut order: Vec<(i32, [i32; 3], i32)> = Vec::new();
    for &p in &net.shape.externals {
        let cfg = crate::rscfg::StoreCfg::read(&*host, level, p);
        if ok(&cfg) {
            order.push((cfg.prio, p, cfg.access));
        }
    }
    order.sort_by_key(|(prio, _, _)| std::cmp::Reverse(*prio));
    for (_, p, access) in order {
        if let Some((t, cap)) = crate::rsextra::external_tanks(host, level, p)
            && !seen.contains(&t)
        {
            seen.push(t);
            out.push((cap, access));
        }
    }
    out
}

/// 2.2.0: every tank of `tanks` as one handler (the SDK's `CombinedResourceHandler`), each
/// behind its access mode (`InsertionOnly` / `ExtractionOnly`), in priority order.
fn all_tanks(tanks: &[(Tanks, i32)]) -> CombinedResourceHandler<Box<dyn ResourceHandler<FluidResource> + '_>> {
    crate::adaptadores::combined(tanks.iter().map(|(cap, access)| crate::adaptadores::with_access(&**cap, *access)).collect())
}

/// (used, capacity) of the store's fluid discs, in millibuckets.
pub fn usage(host: &mut dyn ServerHost, level: LevelRef, store: Store<'_>) -> (u64, u64) {
    discs(host, level, store)
        .iter()
        .fold((0, 0), |(u, c), (_, _, d, cap)| (u + entries(d).iter().map(|(_, n)| n).sum::<u64>(), c + cap))
}

/// Room in the store for `fluid`.
pub fn network_room(host: &mut dyn ServerHost, level: LevelRef, store: Store<'_>, fluid: &str) -> u64 {
    let mut n: u64 = discs(host, level, store).iter().map(|(_, _, d, cap)| room(*cap, &entries(d), fluid)).sum();
    // 2.1.2: what the External Storages' tanks would take.
    if let Some(res) = fluid_resource(&*host, fluid) {
        for (cap, _) in ext_tanks(host, level, store, |c| c.on && c.access != 2) {
            for i in 0..cap.size(host) {
                let held = cap.resource(host, i).and_then(|r| r.fluid().clone().key().map(|k| k.id(&*host)));
                let amount = cap.amount(host, i);
                if amount == 0 || held.as_deref() == Some(fluid) {
                    n += cap.capacity(host, i, &res).saturating_sub(amount) as u64;
                }
            }
        }
    }
    n
}

/// Stores up to `mb` of `fluid` in the discs (those that hold it first): what went in.
pub fn insert(host: &mut dyn ServerHost, level: LevelRef, store: Store<'_>, fluid: &str, mb: u64) -> u64 {
    let mut left = mb;
    let mut list = discs(host, level, store);
    list.sort_by_key(|(_, _, d, _)| !entries(d).iter().any(|(k, _)| k == fluid));
    for (entity, slot, d, cap) in list {
        if left == 0 {
            break;
        }
        let mut e = entries(&d);
        let put = left.min(room(cap, &e, fluid));
        if put == 0 {
            continue;
        }
        match e.iter_mut().find(|(k, _)| k == fluid) {
            Some(x) => x.1 += put,
            None => e.push((fluid.to_string(), put)),
        }
        if let Some(nd) = with_entries(&d, &e)
            && almacen::be_set(host, entity, slot, Some(nd))
        {
            left -= put;
        }
    }
    // 2.1.2: what the discs can't take goes to the External Storages' tanks.
    if left > 0
        && let Some(res) = fluid_resource(&*host, fluid)
    {
        let tanks = ext_tanks(host, level, store, |c| c.on && c.access != 2);
        let all = all_tanks(&tanks);
        let amount = left.min(u32::MAX as u64) as u32;
        let put = host.transaction(|h, tx| Ok::<u32, ()>(all.insert_any(h, tx, &res, amount))).unwrap_or(0).min(amount);
        left -= put as u64;
    }
    mb - left
}

/// Takes up to `mb` of `fluid` out of the discs: what came out.
pub fn extract(host: &mut dyn ServerHost, level: LevelRef, store: Store<'_>, fluid: &str, mb: u64) -> u64 {
    let mut need = mb;
    for (entity, slot, d, _) in discs(host, level, store) {
        if need == 0 {
            break;
        }
        let mut e = entries(&d);
        let Some(x) = e.iter_mut().find(|(k, _)| k == fluid) else { continue };
        let take = need.min(x.1);
        x.1 -= take;
        if let Some(nd) = with_entries(&d, &e)
            && almacen::be_set(host, entity, slot, Some(nd))
        {
            need -= take;
        }
    }
    // 2.1.2: then from the External Storages' tanks.
    if need > 0
        && let Some(res) = fluid_resource(&*host, fluid)
    {
        let tanks = ext_tanks(host, level, store, |c| c.on && c.access != 1);
        let all = all_tanks(&tanks);
        let amount = need.min(u32::MAX as u64) as u32;
        let got = host.transaction(|h, tx| Ok::<u32, ()>(all.extract_any(h, tx, &res, amount))).unwrap_or(0).min(amount);
        need -= got as u64;
    }
    mb - need
}

/// 1.20.0: the small tank of the Fluid Grid, the Fluid Interface and the fluid storage blocks
/// (buckets, pipes and other mods' machines reach it through `FLUIDS`): everything in it goes
/// to `store`. What moved.
pub fn flush(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], store: Store<'_>) -> u64 {
    let Some(cap) = level.capability(host, &FLUIDS, pos, None) else { return 0 };
    let mut moved = 0;
    for i in 0..cap.size(host) {
        let n = cap.amount(host, i);
        if n == 0 {
            continue;
        }
        let Some(res) = cap.resource(host, i) else { continue };
        let Some(fluid) = res.fluid().clone().key().map(|k| k.id(&*host)) else { continue };
        let fit = network_room(host, level, store, &fluid).min(n as u64) as u32;
        if fit == 0 {
            continue;
        }
        let got = host.transaction(|h, tx| Ok::<u32, ()>(cap.extract(h, tx, i, &res, fit))).unwrap_or(0).min(fit);
        if got > 0 {
            let went = insert(host, level, store, &fluid, got as u64).min(got as u64);
            moved += went;
            // 2.2.0: what the network did not take after all goes back to the tank (before,
            // it was lost).
            let back = got - went as u32;
            if back > 0 {
                let _ = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, i, &res, back)));
            }
        }
    }
    moved
}

/// 1.20.0: puts up to `mb` of `fluid` from `store` in the small tank at `pos`: what moved.
fn load(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], store: Store<'_>, fluid: &str, mb: u32) -> u64 {
    let have = totals(host, level, store).get(fluid).copied().unwrap_or(0).min(mb as u64) as u32;
    if have == 0 {
        return 0;
    }
    let Some(cap) = level.capability(host, &FLUIDS, pos, None) else { return 0 };
    let Some(res) = fluid_resource(&*host, fluid) else { return 0 };
    let put = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, 0, &res, have))).unwrap_or(0).min(have);
    if put == 0 {
        return 0;
    }
    let took = extract(host, level, store, fluid, put as u64).min(put as u64);
    // 2.2.0: what the network could not give after all comes out of the tank again (before,
    // it was made from nothing).
    let extra = put - took as u32;
    if extra > 0 {
        let _ = host.transaction(|h, tx| Ok::<u32, ()>(cap.extract(h, tx, 0, &res, extra)));
    }
    took
}

/// 1.20.0: the small tank every fluid block of the network has (4 buckets).
pub const BUFFER: u32 = 4 * tank::BUCKET;

pub fn buffer_tanks() -> ModFluidTanks {
    let mut fluids = ModFluidTanks::default();
    fluids.tanks = vec![BUFFER as i32];
    fluids.faces = std::array::from_fn(|_| vec![0]);
    fluids.inputs = vec![0];
    fluids.outputs = vec![0];
    fluids
}

/// Whether the item looks like a fluid container (the client goes by its id).
/// 2.1.7: the liquid a full vanilla bucket holds, by its item id.
pub fn bucket_fluid(id: &str) -> Option<&'static str> {
    match id {
        "minecraft:water_bucket" => Some(tank::WATER),
        "minecraft:lava_bucket" => Some(tank::LAVA),
        _ => None,
    }
}

pub fn is_container_id(id: &str) -> bool {
    let path = id.rsplit(':').next().unwrap_or("");
    path.contains("bucket") || path.contains("cubo")
}

/// The liquid in the container in the player's hand: None no container, Some(None) empty.
fn held_fluid(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> Option<Option<String>> {
    let place = ItemPlace::PlayerHand { player: player.uuid(), hand };
    let cap = place.capability(host, &ITEM_FLUIDS)?;
    if cap.size(host) == 0 || cap.amount(host, 0) == 0 {
        return Some(None);
    }
    let res = cap.resource(host, 0)?;
    let id = res.fluid().clone().key().map(|k| k.id(&*host))?;
    Some(Some(id))
}

/// 1.20.0: a bucket (or any fluid container) on a block with the small tank, against `store`:
/// a full one empties into the store, an empty one is filled with `want` (or the liquid the
/// store holds most of). Works through the game's own bucket rules, as the tanks do.
pub fn bucket_use(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, level: LevelRef, pos: [i32; 3], store: Store<'_>, want: Option<String>) -> u64 {
    flush(host, level, pos, store);
    let held = held_fluid(host, player, hand);
    let mut moved = 0;
    if matches!(held, Some(None)) {
        let all = totals(host, level, store);
        let fluid = want
            .filter(|f| all.get(f).copied().unwrap_or(0) >= tank::BUCKET as u64)
            .or_else(|| all.iter().filter(|(_, n)| **n >= tank::BUCKET as u64).max_by_key(|(_, n)| **n).map(|(k, _)| k.clone()));
        if let Some(fluid) = fluid {
            moved += load(host, level, pos, store, &fluid, tank::BUCKET);
        }
    }
    let _ = fluid_util::interact_with_fluid_handler(host, player, hand, level, pos, None);
    moved += flush(host, level, pos, store);
    moved
}

fn fluid_resource(host: &dyn Host, id: &str) -> Option<FluidResource> {
    let key = host.fluid_key(id)?;
    Some(FluidResource::of(&FluidStack::new(key, 1)))
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, crate::lang::text_of(&line));
}



/// The liquid each Fluid Grid gives to an empty bucket (chosen in its screen).
static CHOSEN: Mutex<Option<HashMap<(String, [i32; 3]), String>>> = Mutex::new(None);

pub const GRID_ENTITY: &str = "panel_fluidos";
pub const GRID_MENU: &str = "refined_storage_horizon:panel_fluidos";
const CHOSEN_KEY: &str = "fluido_elegido";
/// Rows of liquids the screen lists.
pub const ROWS: usize = 6;
/// Data slots (menu/panel_fluidos.json): 0 network works, 1 chosen row (-1 none), 2 buckets
/// used, 3 buckets of capacity, then per row its liquid's code and buckets.
pub const FD_OK: usize = 0;
pub const FD_CHOSEN: usize = 1;
pub const FD_USED: usize = 2;
pub const FD_CAP: usize = 3;
pub const FD_ROWS: usize = 4;
pub const FD_SLOTS: usize = FD_ROWS + 2 * ROWS;
/// Buttons: choose row i.
pub const FB_ROW: i32 = 10;

fn fluid_code(id: &str) -> i32 {
    match id {
        tank::WATER => 1,
        tank::LAVA => 2,
        _ => 4,
    }
}

fn code_name(code: i32) -> &'static str {
    match code {
        1 => tr!("rsh.water"),
        2 => tr!("rsh.lava"),
        3 => tr!("rsh.experience"),
        _ => tr!("rsh.other_liquid"),
    }
}

fn code_color(code: i32) -> u32 {
    match code {
        1 => 0xFF3F_76E4,
        2 => 0xFFE0_6A1B,
        3 => 0xFF7C_D33A,
        _ => 0xFF9A_9A9A,
    }
}

/// The liquids a grid lists, in the screen's order (most first).
fn rows(all: &BTreeMap<String, u64>) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = all.iter().map(|(k, n)| (k.clone(), *n)).filter(|(_, n)| *n > 0).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(ROWS);
    v
}

pub fn grid_container() -> ModContainer {
    ModContainer { slots: 1, faces: std::array::from_fn(|_| Vec::new()), inputs: vec![], outputs: vec![], menu: Some(GRID_MENU.into()), ..Default::default() }
}

const FG_W: f32 = 176.0;
const FG_LIST: [f32; 4] = [7.0, 30.0, 162.0, 6.0 * 16.0];
const FG_INV: f32 = 140.0;
const FG_H: f32 = FG_INV + 83.0;

fn row_rect(i: usize) -> [f32; 4] {
    [FG_LIST[0], FG_LIST[1] + i as f32 * 16.0, FG_LIST[2], 15.0]
}

pub struct FluidGrid;

impl FluidGrid {
    fn network(host: &mut dyn ServerHost, dim: &str, pos: [i32; 3]) -> Option<(LevelRef, std::sync::Arc<rsnet::Net>, i64, bool)> {
        let level = host.level(dim)?;
        let time = level.game_time(&*host).unwrap_or(0);
        let net = rsnet::network(&*host, level, dim, pos, time);
        let ok = rsnet::active(&net, time) && rsnet::problem(&net, time).is_none();
        rsnet::show_active(host, level, pos, ok);
        Some((level, net, time, ok))
    }
}

#[mod_api::horizon_part]
impl BlockPart for FluidGrid {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        crate::rs2::guard_open(host, event.click)
    }
    fn state_for_placement(&self, _level: &dyn LevelHost, _event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        None
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }

    /// A bucket (or any fluid container): a full one is stored in the network, an empty one
    /// takes a bucket of the liquid chosen in the screen. Empty hand opens the screen.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let id = click.stack.map(|s| s.item().id(&*host)).unwrap_or_default();
        if !is_container_id(&id) {
            return None;
        }
        if click.side != LogicalSide::Server {
            return Some(InteractionResult::Success);
        }
        let player = host.player(click.player)?;
        let dim = click.dimension.key().id().to_string();
        let pos = click.pos;
        // 2.1.3: RS 2's permissions: a full container inserts, an empty one extracts.
        let perm = if matches!(held_fluid(host, player, click.hand), Some(Some(_))) { crate::rs2::PERM_INSERT } else { crate::rs2::PERM_EXTRACT };
        if !crate::rs2::check_at(host, click.player, &dim, pos, crate::rs2::PERM_OPEN) || !crate::rs2::check_at(host, click.player, &dim, pos, perm) {
            return Some(InteractionResult::Consume);
        }
        let Some((level, net, time, ok)) = Self::network(host, &dim, pos) else { return Some(InteractionResult::Consume) };
        if !ok {
            say(host, player, trs!("rsh.the_network_is_not_working_check_the_con"));
            return Some(InteractionResult::Consume);
        }
        let want = with(&CHOSEN, |m| m.get(&(dim.clone(), pos)).cloned());
        let moved = bucket_use(host, player, click.hand, level, pos, Store::Net(&net), want);
        if moved > 0 {
            let _ = rsnet::draw(host, level, &net, time, COST_PER_BUCKET);
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for FluidGrid {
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
        let phase = (pos[0] * 3 + pos[2] * 7 + pos[1]).rem_euclid(2) as i64;
        if (time + phase).rem_euclid(2) != 0 {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        // The choice survives a restart in the saved compound.
        let saved = match event.entity.nbt.get(&CHOSEN_KEY.into()) {
            Some(Tag::String(s)) => s.to_string().ok(),
            _ => None,
        };
        let key = (dim.clone(), pos);
        let chosen = with(&CHOSEN, |m| {
            if !m.contains_key(&key)
                && let Some(s) = &saved
            {
                m.insert(key.clone(), s.clone());
            }
            m.get(&key).cloned()
        });
        let Some((level, net, time, ok)) = Self::network(host, &dim, pos) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let mut data = vec![0i32; FD_SLOTS];
        data[FD_CHOSEN] = -1;
        if ok {
            let moved = flush(host, level, pos, Store::Net(&net));
            if moved > 0 {
                let cost = ((moved / tank::BUCKET as u64).max(1) as u32).saturating_mul(COST_PER_BUCKET);
                let _ = rsnet::draw(host, level, &net, time, cost);
            }
            let all = totals(host, level, Store::Net(&net));
            let (used, cap) = usage(host, level, Store::Net(&net));
            data[FD_OK] = 1;
            data[FD_USED] = (used / tank::BUCKET as u64).min(32767) as i32;
            data[FD_CAP] = (cap / tank::BUCKET as u64).min(32767) as i32;
            for (i, (k, n)) in rows(&all).iter().enumerate() {
                data[FD_ROWS + 2 * i] = fluid_code(k);
                data[FD_ROWS + 2 * i + 1] = (n / tank::BUCKET as u64).min(32767) as i32;
                if chosen.as_deref() == Some(k.as_str()) {
                    data[FD_CHOSEN] = i as i32;
                }
            }
        }
        if event.entity.data != data {
            event.entity.data = data;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    /// 2.1.7: Shift + click on a full water or lava bucket in the player's inventory stores
    /// it in the network and leaves the empty bucket, as a full bucket on the block does. The
    /// screen hides its only slot, so before the shift-click did nothing; anything else still
    /// stays where it is.
    fn menu_quick_move(&self, host: &mut dyn ServerHost, event: &mut MenuQuickMoveEvent<'_>) -> Flow {
        if almacen::quick_move_inventory_index(event.container_slots, event.slot).is_none() {
            return Flow::Continue;
        }
        let Some(fluid) = bucket_fluid(&event.stack.item().id(&*host)) else { return Flow::Cancel };
        if event.stack.count() != 1 {
            return Flow::Cancel;
        }
        let Some(player) = host.players().acting_player() else { return Flow::Cancel };
        let pos = event.pos;
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        if !crate::rs2::check_at(host, player.uuid(), &dim, pos, crate::rs2::PERM_INSERT) {
            return Flow::Cancel;
        }
        let Some((level, net, time, ok)) = Self::network(host, &dim, pos) else { return Flow::Cancel };
        if !ok || network_room(host, level, Store::Net(&net), fluid) < tank::BUCKET as u64 {
            return Flow::Cancel;
        }
        let Some(empty) = Identifier::parse("minecraft:bucket").ok().and_then(|i| host.item_key(&i)).and_then(|k| ItemStack::new(k, 1)) else {
            return Flow::Cancel;
        };
        let put = insert(host, level, Store::Net(&net), fluid, tank::BUCKET as u64);
        if put < tank::BUCKET as u64 {
            // Not a whole bucket: give back what went in, the bucket stays full.
            let _ = extract(host, level, Store::Net(&net), fluid, put);
            return Flow::Cancel;
        }
        let _ = rsnet::draw(host, level, &net, time, COST_PER_BUCKET);
        *event.stack = empty;
        Flow::Cancel
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let id = event.context.id;
        let row = id - FB_ROW;
        if !(0..ROWS as i32).contains(&row) {
            return;
        }
        let pos = event.context.pos;
        let dim = host.dimension().to_string();
        let Some((level, net, _, ok)) = Self::network(host, &dim, pos) else { return };
        if !ok {
            return;
        }
        let all = totals(host, level, Store::Net(&net));
        let Some((fluid, _)) = rows(&all).get(row as usize).cloned() else { return };
        with(&CHOSEN, |m| m.insert((dim.clone(), pos), fluid.clone()));
        event.entity.nbt.insert(CHOSEN_KEY.into(), Tag::String(fluid.as_str().into()));
        if event.entity.data.len() > FD_CHOSEN {
            event.entity.data[FD_CHOSEN] = row;
        }
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: FG_W,
            height: FG_H,
            slots: vec![None],
            inventory_y: FG_INV,
            inventory_x: 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None, ..Default::default() })
    }

    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = event.origin;
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        let tex = "refined_storage_horizon:gui/rs/importer";
        let t = 0xFF40_4040;
        let has_tex = draw.sprite(tex, [0.0, 0.0, FG_W, 18.0], [o[0], o[1], FG_W, 18.0], None);
        if has_tex {
            draw.sprite(tex, [0.0, 39.0, FG_W, 1.0], [o[0], o[1] + 18.0, FG_W, FG_INV - 35.0], None);
            draw.sprite(tex, [0.0, 38.0, FG_W, 99.0], [o[0], o[1] + FG_INV - 17.0, FG_W, 99.0], None);
        } else {
            almacen::machine_frame(draw, o, FG_W, FG_H, "");
        }
        almacen::text_fit(draw, tr!("rsh.fluid_grid"), [o[0] + 7.0, o[1] + 6.0], FG_W - 14.0, t, false);
        if g(FD_OK) == 1 {
            draw.text(&tr!("rsh.buckets_2", g(FD_USED), g(FD_CAP)), [o[0] + 7.0, o[1] + 18.0], 0xFF2E_7D32, false);
        } else {
            draw.text(tr!("rsh.the_network_is_not_working"), [o[0] + 7.0, o[1] + 18.0], 0xFFB0_2020, false);
        }
        // 1.26.0: RS 2's light list look instead of the dark one.
        almacen::draw_inset(draw, [o[0] + FG_LIST[0] - 1.0, o[1] + FG_LIST[1] - 1.0, FG_LIST[2] + 2.0, FG_LIST[3] + 2.0], 0xFFDB_DBDB);
        let mut any = false;
        for i in 0..ROWS {
            let code = g(FD_ROWS + 2 * i);
            if code == 0 {
                continue;
            }
            any = true;
            let r = row_rect(i);
            let (x, y) = (o[0] + r[0], o[1] + r[1]);
            if g(FD_CHOSEN) == i as i32 {
                draw.fill([x, y, r[2], r[3]], 0xFFB8_C8E8);
            }
            draw.fill([x, y + r[3] - 1.0, r[2], 1.0], 0xFF8B_8B8B);
            draw.fill([x + 2.0, y + 2.0, 11.0, 11.0], code_color(code));
            draw.text(code_name(code), [x + 17.0, y + 4.0], 0xFF40_4040, false);
            let n = tr!("rsh.buckets", g(FD_ROWS + 2 * i + 1));
            let w = draw.text_width(&n);
            draw.text(&n, [x + r[2] - 3.0 - w, y + 4.0], 0xFF40_4040, false);
        }
        if !any {
            draw.text(tr!("rsh.no_liquids_put_fluid_storage"), [o[0] + 10.0, o[1] + FG_LIST[1] + 4.0], 0xFF60_6060, false);
            draw.text(tr!("rsh.disks_in_the_disk_drive"), [o[0] + 10.0, o[1] + FG_LIST[1] + 15.0], 0xFF60_6060, false);
            draw.text(tr!("rsh.or_fluid_storage_blocks"), [o[0] + 10.0, o[1] + FG_LIST[1] + 26.0], 0xFF60_6060, false);
        }
        draw.text(tr!("rsh.inventory"), [o[0] + 8.0, o[1] + FG_INV - 12.0], t, false);
        if !has_tex {
            almacen::player_slots(draw, [o[0], o[1] + FG_INV - 84.0]);
        }
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        for i in 0..ROWS {
            if event.data.get(FD_ROWS + 2 * i).copied().unwrap_or(0) != 0 && almacen::inside_rect(row_rect(i), event.at) {
                return Some(FB_ROW + i as i32);
            }
        }
        None
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let start = event.lines.len();
        if almacen::inside_rect(FG_LIST, event.at) {
            event.lines.push(tr!("rsh.fluid_grid").into());
            event.lines.push(tr!("rsh.click_a_liquid_empty_buckets_will_take_i").into());
            event.lines.push(tr!("rsh.full_bucket_on_the_block_stores_it_in_th").into());
            event.lines.push(tr!("rsh.pipes_can_also_put_liquid_in").into());
        }
        almacen::compact_tip(host, &mut event.lines, start);
    }
}

pub fn interface_container() -> ModContainer {
    ModContainer { slots: 1, faces: std::array::from_fn(|_| Vec::new()), inputs: vec![], outputs: vec![], menu: Some(IF_MENU.into()), ..Default::default() }
}

/// 1.20.1: the Fluid Interface's screen (menu/interfaz_fluidos.json, 5 data slots): network
/// works, litres moved in the last second, the liquid behind and in front (codes), buckets
/// the network holds.
pub const IF_MENU: &str = "refined_storage_horizon:interfaz_fluidos";
const ID_OK: usize = 0;
const ID_MOVED: usize = 1;
const ID_BEHIND: usize = 2;
const ID_FRONT: usize = 3;
const ID_STORED: usize = 4;
const IF_W: f32 = 176.0;
const IF_INV: f32 = 84.0;
const IF_H: f32 = IF_INV + 83.0;

fn set_data(event: &mut BlockEntityTickEvent<'_>, data: Vec<i32>) {
    if event.entity.data != data {
        event.entity.data = data;
        *event.reply = BlockEntityTickReply::Changed;
    }
}

fn liquid_at(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) -> i32 {
    let Some(cap) = level.capability(host, &FLUIDS, at, None) else { return -1 };
    for i in 0..cap.size(host) {
        if cap.amount(host, i) > 0
            && let Some(res) = cap.resource(host, i)
            && let Some(f) = res.fluid().clone().key().map(|k| k.id(&*host))
        {
            return fluid_code(&f);
        }
    }
    0
}

pub struct FluidInterface;

#[mod_api::horizon_part]
impl BlockPart for FluidInterface {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        crate::rs2::guard_open(host, event.click)
    }
    fn state_for_placement(&self, _level: &dyn LevelHost, _event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        None
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for FluidInterface {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else { return };
        let time = level.game_time(&*host).unwrap_or(0);
        let phase = (pos[0] * 7 + pos[2] * 5 + pos[1]).rem_euclid(20) as i64;
        if (time + phase).rem_euclid(20) != 0 {
            return;
        }
        let net = rsnet::network(&*host, level, &dim, pos, time);
        let ok = rsnet::active(&net, time) && rsnet::problem(&net, time).is_none();
        rsnet::show_active(host, level, pos, ok);
        if !ok {
            set_data(event, vec![0; 5]);
            return;
        }
        let facing = level.block_property(&*host, pos, "facing").unwrap_or_default();
        let targets = crate::red::port_targets(pos, &facing);
        let (Some(&behind), Some(&front)) = (targets.first(), targets.get(1)) else { return };
        // 1.20.0: what pipes put in its own small tank goes to the discs.
        let mut moved = flush(host, level, pos, Store::Net(&net));
        // Behind: into the discs.
        if let Some(cap) = level.capability(host, &FLUIDS, behind, None) {
            for i in 0..cap.size(host) {
                let n = cap.amount(host, i).min(INTERFACE_RATE);
                if n == 0 {
                    continue;
                }
                let Some(res) = cap.resource(host, i) else { continue };
                let Some(fluid) = res.fluid().clone().key().map(|k| k.id(&*host)) else { continue };
                let fit = network_room(host, level, Store::Net(&net), &fluid).min(n as u64) as u32;
                if fit == 0 {
                    continue;
                }
                let got = host.transaction(|h, tx| Ok::<u32, ()>(cap.extract(h, tx, i, &res, fit))).unwrap_or(0);
                if got > 0 {
                    moved += insert(host, level, Store::Net(&net), &fluid, got as u64);
                }
                break;
            }
        }
        // Front: top up the liquid that tank already holds.
        if let Some(cap) = level.capability(host, &FLUIDS, front, None)
            && cap.size(host) > 0
            && cap.amount(host, 0) > 0
            && let Some(res) = cap.resource(host, 0)
            && let Some(fluid) = res.fluid().clone().key().map(|k| k.id(&*host))
        {
            let have = totals(host, level, Store::Net(&net)).get(&fluid).copied().unwrap_or(0);
            let want = have.min(INTERFACE_RATE as u64) as u32;
            if want > 0 {
                let put = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, 0, &res, want))).unwrap_or(0);
                if put > 0 {
                    moved += extract(host, level, Store::Net(&net), &fluid, put as u64);
                }
            }
        }
        if moved > 0 {
            let cost = ((moved / tank::BUCKET as u64).max(1) as u32).saturating_mul(COST_PER_BUCKET);
            let _ = rsnet::draw(host, level, &net, time, cost);
        }
        let stored: u64 = totals(host, level, Store::Net(&net)).values().sum();
        let data = vec![
            1,
            moved.min(32767) as i32,
            liquid_at(host, level, behind),
            liquid_at(host, level, front),
            (stored / tank::BUCKET as u64).min(32767) as i32,
        ];
        set_data(event, data);
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: IF_W,
            height: IF_H,
            slots: vec![None],
            inventory_y: IF_INV,
            inventory_x: 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None, ..Default::default() })
    }

    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = event.origin;
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        let tex = "refined_storage_horizon:gui/rs/importer";
        let t = 0xFF40_4040;
        let has_tex = draw.sprite(tex, [0.0, 0.0, IF_W, 18.0], [o[0], o[1], IF_W, 18.0], None);
        if has_tex {
            draw.sprite(tex, [0.0, 39.0, IF_W, 1.0], [o[0], o[1] + 18.0, IF_W, IF_INV - 35.0], None);
            draw.sprite(tex, [0.0, 38.0, IF_W, 99.0], [o[0], o[1] + IF_INV - 17.0, IF_W, 99.0], None);
        } else {
            almacen::machine_frame(draw, o, IF_W, IF_H, "");
        }
        almacen::text_fit(draw, tr!("rsh.fluid_interface"), [o[0] + 7.0, o[1] + 6.0], IF_W - 14.0, t, false);
        almacen::draw_inset(draw, [o[0] + 7.0, o[1] + 18.0, 162.0, 52.0], 0xFF8B_8B8B);
        let w = 0xFFFF_FFFF;
        if g(ID_OK) != 1 {
            draw.text(tr!("rsh.the_network_is_not_working"), [o[0] + 11.0, o[1] + 22.0], 0xFFFF_8080, false);
        } else {
            almacen::text_fit(draw, &tr!("rsh.network_buckets_stored", g(ID_STORED)), [o[0] + 11.0, o[1] + 22.0], 154.0, w, false);
            draw.text(&tr!("rsh.moved_l_s", g(ID_MOVED)), [o[0] + 11.0, o[1] + 33.0], w, false);
            let side = |c: i32| match c {
                -1 => tr!("rsh.nothing_place_a_tank").to_string(),
                0 => tr!("rsh.empty_tank").to_string(),
                c => code_name(c).to_string(),
            };
            draw.text(&tr!("rsh.behind", side(g(ID_BEHIND))), [o[0] + 11.0, o[1] + 44.0], w, false);
            draw.text(&tr!("rsh.in_front", side(g(ID_FRONT))), [o[0] + 11.0, o[1] + 55.0], w, false);
        }
        draw.text(tr!("rsh.inventory"), [o[0] + 8.0, o[1] + IF_INV - 12.0], t, false);
        if !has_tex {
            almacen::player_slots(draw, [o[0], o[1] + IF_INV - 84.0]);
        }
    }

    fn screen_click(&self, _host: &dyn ClientHost, _event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        None
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let start = event.lines.len();
        if almacen::inside_rect([7.0, 18.0, 162.0, 52.0], event.at) {
            event.lines.push(tr!("rsh.fluid_interface").into());
            event.lines.push(tr!("rsh.empties_the_tank_behind_into_the_network").into());
            event.lines.push(tr!("rsh.and_fills_the_one_in_front_with_its_liqu").into());
        }
        almacen::compact_tip(host, &mut event.lines, start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2.1.7: a shift-clicked full bucket names its liquid; anything else moves nothing.
    #[test]
    fn quick_move_buckets() {
        assert_eq!(bucket_fluid("minecraft:water_bucket"), Some(tank::WATER));
        assert_eq!(bucket_fluid("minecraft:lava_bucket"), Some(tank::LAVA));
        assert_eq!(bucket_fluid("minecraft:bucket"), None);
        assert_eq!(bucket_fluid("minecraft:cobblestone"), None);
    }

    #[test]
    fn capacity_and_room() {
        assert_eq!(fluid_capacity("refined_storage_horizon:disco_fluido_256k"), 256_000);
        assert_eq!(fluid_capacity("refined_storage_horizon:disco_1k"), 0);
        let list = vec![("minecraft:water".to_string(), 60_000)];
        assert_eq!(room(64_000, &list, "minecraft:water"), 4_000);
        assert_eq!(room(64_000, &list, "minecraft:lava"), 4_000);
        let full: Vec<(String, u64)> = (0..FLUID_TYPES).map(|i| (format!("x:{i}"), 1)).collect();
        assert_eq!(room(64_000, &full, "minecraft:lava"), 0);
    }
}
