//! 1.13.0 / 1.16.0: the storage network's port blocks and the wireless terminal.
//!
//! 1.16.0: every port is a block of the **cable network** (`rsnet`): it works with the discs
//! of the Unidades de Disco its Cable reaches, and takes its electricity through the network's
//! Controlador. They are the only blocks of the network that touch the world:
//!
//! - **Importador**: takes from the inventory behind it (else the one in front) into the
//!   discs (filter of up to 4 items, white or black list).
//! - **Exportador**: keeps pushing the filter's items from the discs into that inventory.
//! - **Interfaz** (new): both at once on that inventory: keeps one stack of each filter
//!   item in it and takes everything else into the discs.
//! - **Constructor** (new): places, in front of its face, the first filter item that is a
//!   block, taken from the discs.
//! - **Destructor** (new): breaks the block in front of its face (as a netherite pickaxe) and
//!   stores the drops in the discs (filter: only / all but those blocks).
//! - **Detector** (new): gives a redstone signal when the network holds at least (or less
//!   than) a chosen amount of the filter's items (empty filter: of all items).
//! - **Panel inalámbrico**: Shift + right click on any block of a network links it; right
//!   click opens a panel of that network from within the reach of any of its Transmisores
//!   inalámbricos (16 blocks, +8 for each Mejora de alcance in the transmitter; the Creative
//!   Range Upgrade makes it unlimited).

use mod_api::*;

use crate::almacen::{self, Filter, Key, Source, with};
use crate::{logic, rsnet};

pub const MENU_PORT: &str = "refined_storage_horizon:puerto_almacen";
/// 1.42.1: the Interfaz has 13 slots (4 upgrades + 9 export); its menu type must have as many.
pub const MENU_INTERFACE: &str = "refined_storage_horizon:interfaz_red";
pub const PORT_ENTITY: &str = "puerto_almacen";
pub const IMPORTER: &str = "refined_storage_horizon:importador";
pub const EXPORTER: &str = "refined_storage_horizon:exportador";
pub const INTERFACE: &str = "refined_storage_horizon:interfaz_red";
pub const CONSTRUCTOR: &str = "refined_storage_horizon:constructor_red";
pub const DESTRUCTOR: &str = "refined_storage_horizon:destructor_red";
pub const DETECTOR: &str = "refined_storage_horizon:detector_red";
pub const TERMINAL: &str = "refined_storage_horizon:terminal_inalambrico";

pub const K_IMPORT: u8 = 1;
pub const K_EXPORT: u8 = 2;
pub const K_INTERFACE: u8 = 3;
pub const K_CONSTRUCTOR: u8 = 4;
pub const K_DESTRUCTOR: u8 = 5;
pub const K_DETECTOR: u8 = 6;
/// 1.38.5: the Almacenamiento externo opens the port screen (filter and white/black list).
pub const K_EXTERNAL: u8 = 7;

/// The kind of a port block.
pub fn port_kind(block: &str) -> Option<u8> {
    // 1.27.0: the coloured copies too.
    match crate::rsnet::canon(block) {
        IMPORTER => Some(K_IMPORT),
        EXPORTER => Some(K_EXPORT),
        INTERFACE => Some(K_INTERFACE),
        CONSTRUCTOR => Some(K_CONSTRUCTOR),
        DESTRUCTOR => Some(K_DESTRUCTOR),
        DETECTOR => Some(K_DETECTOR),
        crate::rsextra::EXTERNAL => Some(K_EXTERNAL),
        _ => None,
    }
}

pub fn port_names() -> [&'static str; 7] {
    ["importador", "exportador", "interfaz_red", "constructor_red", "destructor_red", "detector_red", "almacenamiento_externo"]
}


pub const CAPACITY: i32 = 5_000;
pub const IDLE_COST: i32 = 2;
pub const COST_PER_16: i32 = 6;
/// 1.16.0: electricity for one block placed or broken.
pub const COST_BLOCK: u32 = 12;

/// 1.19.0: what a Stack Upgrade multiplies the items moved by.
pub const STACK_MULT: u32 = 4;
pub const UP_SPEED: &str = "refined_storage_horizon:mejora_velocidad";
pub const UP_STACK: &str = "refined_storage_horizon:mejora_pila";
pub const UP_SILK: &str = "refined_storage_horizon:mejora_toque_seda";
pub const UP_FORTUNE: [&str; 3] = ["refined_storage_horizon:mejora_fortuna_1", "refined_storage_horizon:mejora_fortuna_2", "refined_storage_horizon:mejora_fortuna_3"];

/// 1.19.0: the upgrades in a port's four slots (Refined Storage's set).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortUps {
    pub speed: u8,
    pub stack: bool,
    pub fortune: u8,
    pub silk: bool,
    /// 1.29.0: Mejora reguladora (RS 2): the Exporter only tops the target up to one stack.
    pub regulator: bool,
    /// 2.1.2: Mejora de autocrafteo (RS 2): the Exporter and the Constructor ask the network's
    /// autocrafters for a filtered item the network has none of.
    pub autocraft: bool,
}

impl PortUps {
    pub fn read(host: &dyn Host, items: &[Option<ItemStack>]) -> Self {
        let mut u = PortUps::default();
        for s in items.iter().flatten().filter(|s| s.count() > 0) {
            let id = s.item().id(host);
            u.add(&id, s.count());
        }
        u
    }

    pub fn add(&mut self, id: &str, count: u32) {
        match id {
            UP_SPEED => self.speed = (self.speed as u32 + count).min(4) as u8,
            UP_STACK => self.stack = true,
            UP_SILK => self.silk = true,
            crate::rs2::REGULATOR_UPGRADE => self.regulator = true,
            crate::rs2::AUTOCRAFTING_UPGRADE => self.autocraft = true,
            _ => {
                if let Some(i) = UP_FORTUNE.iter().position(|f| *f == id) {
                    self.fortune = self.fortune.max(i as u8 + 1);
                }
            }
        }
    }

    /// Into one data slot: bits 0-2 speed, 3 stack, 4-5 fortune, 6 silk, 7 regulator, 8
    /// autocrafting.
    pub fn pack(&self) -> i32 {
        (self.speed.min(7) as i32) | ((self.stack as i32) << 3) | ((self.fortune.min(3) as i32) << 4) | ((self.silk as i32) << 6) | ((self.regulator as i32) << 7) | ((self.autocraft as i32) << 8)
    }

    pub fn unpack(v: i32) -> Self {
        PortUps { speed: (v & 7) as u8, stack: v & 8 != 0, fortune: ((v >> 4) & 3) as u8, silk: v & 64 != 0, regulator: v & 128 != 0, autocraft: v & 256 != 0 }
    }
}

/// 2.1.3: how many of the upgrade `id` one of a port's upgrade slots takes (0: refused), as
/// RS 2's upgrade containers: only upgrades, at most 4 Speed Upgrades and one of each other
/// kind in all the slots. `others` are the upgrades in the other slots. The Interface takes
/// only what it reads (speed and stack).
pub fn upgrade_slot_limit(menu: &str, id: &str, others: &[(String, u32)]) -> u32 {
    let allowed: &[&str] = if menu == MENU_INTERFACE {
        &[UP_SPEED, UP_STACK]
    } else {
        &[UP_SPEED, UP_STACK, UP_SILK, UP_FORTUNE[0], UP_FORTUNE[1], UP_FORTUNE[2], crate::rs2::REGULATOR_UPGRADE, crate::rs2::AUTOCRAFTING_UPGRADE]
    };
    if !allowed.contains(&id) {
        return 0;
    }
    let max = if id == UP_SPEED { 4 } else { 1 };
    let have: u32 = others.iter().filter(|(o, _)| o == id).map(|(_, n)| *n).sum();
    max - have.min(max)
}

/// The upgrade slots of the ports and the Interface take only upgrades.
pub struct PortMenu;

#[mod_api::horizon_part]
impl MenuPart for PortMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if !matches!(event.container, MenuContainer::Main) || event.slot >= PORT_UPGRADE_SLOTS {
            return;
        }
        let others: Vec<(String, u32)> = event
            .context
            .slots
            .first()
            .map(|main| {
                main.iter()
                    .take(PORT_UPGRADE_SLOTS)
                    .enumerate()
                    .filter(|(i, _)| *i != event.slot)
                    .filter_map(|(_, s)| s.as_ref().map(|s| (s.item().id(host), s.count())))
                    .collect()
            })
            .unwrap_or_default();
        let n = upgrade_slot_limit(event.menu, &event.stack.item().id(host), &others);
        if n == 0 {
            event.may_place = false;
        } else {
            event.max_stack = event.max_stack.min(n);
        }
    }
}

/// 1.19.0: puts Fortune `fortune` or Silk Touch on the Destructor's tool (silk wins, as in RS).
fn enchant_tool(tool: &mut ItemStack, fortune: u8, silk: bool) {
    let (ench, level) = if silk { ("minecraft:silk_touch", 1) } else if fortune > 0 { ("minecraft:fortune", fortune as i32) } else { return };
    let mut levels = Compound::new();
    levels.insert(ench.into(), Tag::Int(level));
    // The component's newer form is the map itself; the older one wraps it in «levels».
    let mut patch = Compound::new();
    patch.insert("minecraft:enchantments".into(), Tag::Compound(levels.clone()));
    if tool.apply_components(&patch).is_ok() {
        return;
    }
    let mut wrapped = Compound::new();
    wrapped.insert("levels".into(), Tag::Compound(levels));
    let mut patch = Compound::new();
    patch.insert("minecraft:enchantments".into(), Tag::Compound(wrapped));
    let _ = tool.apply_components(&patch);
}

/// Items moved each quarter second with `speed` speed upgrades (1.23.0: 32 base, was 16
/// every half second, so 8× faster without upgrades).
pub fn items_per_move(speed: u8) -> u32 {
    32 * (1 + speed.min(4) as u32)
}

/// Electricity for moving `n` items: 6 per 16 started.
pub fn cost_of(n: u32) -> i32 {
    COST_PER_16 * n.div_ceil(16) as i32
}

/// 1.16.0: the Detector's amounts (its «−» / «+» buttons step through them).
pub const DETECTOR_STEPS: [u32; 15] = [1, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536];

pub fn detector_amount(step: i32) -> u32 {
    DETECTOR_STEPS[step.clamp(0, DETECTOR_STEPS.len() as i32 - 1) as usize]
}


/// 1.19.0: four upgrade slots, as Refined Storage.
pub const PORT_UPGRADE_SLOTS: usize = 4;

/// 1.33.0: RS 2's Interface: 9 export-configuration slots (item and amount, kept in
/// «if_cfg») and 9 real slots it keeps stocked from the network; anything else in them
/// (put by hand, a hopper or a pipe) goes into the network.
pub const IF_N: usize = 9;
pub const IF_FIRST: usize = PORT_UPGRADE_SLOTS;
pub const B_IF_CFG: i32 = 700;
const IF_W: f32 = 210.0;
const IF_H: f32 = 182.0;
const IF_CFG_Y: f32 = 20.0;
const IF_OUT_Y: f32 = 66.0;
const IF_TEX: &str = "refined_storage_horizon:gui/rs/interface";

/// The container of a port block (the Interface has its 9 export slots too).
pub fn port_container_for(block: &str) -> ModContainer {
    if port_kind(block) == Some(K_INTERFACE) {
        interface_container()
    } else {
        port_container()
    }
}

pub fn interface_container() -> ModContainer {
    let all: Vec<usize> = (IF_FIRST..IF_FIRST + IF_N).collect();
    ModContainer {
        slots: PORT_UPGRADE_SLOTS + IF_N,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        menu: Some(MENU_INTERFACE.into()), ..Default::default() }
}

/// The export configuration: (item id, amount) per slot.
pub fn if_cfg(nbt: &Compound) -> Vec<Option<(String, u32)>> {
    let raw = match nbt.get(&"if_cfg".into()) {
        Some(Tag::String(s)) => s.to_string_lossy().to_string(),
        _ => String::new(),
    };
    let mut v: Vec<Option<(String, u32)>> = raw
        .split('|')
        .map(|e| {
            let (id, n) = e.split_once('*')?;
            Some((id.to_string(), n.parse().ok()?))
        })
        .collect();
    v.resize(IF_N, None);
    v.truncate(IF_N);
    v
}

/// 2.6.6: the largest amount an Interface slot keeps (RS 3.5's Resource amount screen caps it).
pub const IF_MAX: u32 = 64;

/// 2.6.6: sets the amount of export slot `k` (what RS 3.5's Resource amount screen set); a slot
/// with nothing configured stays empty. Whether it changed.
pub fn set_if_amount(nbt: &mut Compound, k: i32, n: i32) -> bool {
    if k < 0 || k as usize >= IF_N {
        return false;
    }
    let mut cfg = if_cfg(nbt);
    let Some((id, old)) = cfg[k as usize].clone() else { return false };
    let n = (n.max(1) as u32).min(IF_MAX);
    if n == old {
        return false;
    }
    cfg[k as usize] = Some((id, n));
    if_cfg_write(nbt, &cfg);
    true
}

fn if_cfg_write(nbt: &mut Compound, cfg: &[Option<(String, u32)>]) {
    let s: Vec<String> = cfg.iter().map(|c| c.as_ref().map(|(i, n)| format!("{i}*{n}")).unwrap_or_default()).collect();
    nbt.insert("if_cfg".into(), Tag::String(s.join("|").as_str().into()));
}

/// One pass of the Interface over its own slots; how many items moved.
fn interface_own(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], items: &mut [Option<ItemStack>], cfg: &[Option<(String, u32)>], budget: u32) -> u32 {
    let mut left = budget;
    for k in 0..IF_N {
        if left == 0 {
            break;
        }
        let Some(slot) = items.get_mut(IF_FIRST + k) else { break };
        let want = cfg.get(k).cloned().flatten();
        // What is there and should not be: into the network.
        if let Some(stack) = slot.clone() {
            let id = stack.item().id(&*host);
            let keep = match &want {
                Some((wid, n)) if *wid == id => *n,
                _ => 0,
            };
            let c = stack.count();
            if c > keep {
                let extra = (c - keep).min(left);
                if let Some(out) = almacen::keep_count(stack.clone(), extra) {
                    let rest = almacen::insert(host, level, sources, out).map(|r| r.count()).unwrap_or(0);
                    let moved = extra - rest.min(extra);
                    left -= moved.min(left);
                    *slot = almacen::keep_count(stack, c - moved);
                }
                continue;
            }
        }
        // Short of the configured amount: from the network.
        let Some((wid, n)) = want else { continue };
        let Some(item) = Identifier::parse(&wid).ok().and_then(|i| host.item_key(&i)) else { continue };
        let max = host.max_stack_size(item).unwrap_or(64);
        let n = n.min(max);
        let have = slot.as_ref().map(|s| s.count()).unwrap_or(0);
        if have >= n {
            continue;
        }
        let Some(proto) = almacen::find_proto(host, level, sources, item) else { continue };
        let got = almacen::extract(host, level, sources, &proto, (n - have).min(left));
        if got == 0 {
            continue;
        }
        left -= got.min(left);
        let base = slot.clone().unwrap_or(proto);
        *slot = almacen::keep_count(base, have + got);
    }
    budget - left
}

pub fn port_container() -> ModContainer {
    ModContainer {
        slots: PORT_UPGRADE_SLOTS,
        faces: [vec![], vec![], vec![], vec![], vec![], vec![]],
        inputs: vec![],
        outputs: vec![],
        menu: Some(MENU_PORT.into()), ..Default::default() }
}

/// Kept for the importer and exporter of saved worlds (1.13–1.15 filled it by energy cable);
/// since 1.16.0 the ports use the network's controller instead.
pub fn port_energy() -> ModEnergyBuffer {
    ModEnergyBuffer { capacity: CAPACITY, max_insert: CAPACITY, max_extract: 0, insert_faces: [true; 6], extract_faces: [false; 6], ..Default::default() }
}

// Data slots (menu/puerto_almacen.json, 12).
pub const P_ENERGY: usize = 0;
pub const P_ENERGY_MAX: usize = 1;
#[allow(dead_code)]
pub const P_KIND: usize = 2;
/// 1.16.0: 1 network working, 0 no network, 2 no controller, 3 controller without power,
/// 4 two controllers.
pub const P_LINK: usize = 3;
pub const P_DX: usize = 4;
pub const P_DY: usize = 5;
pub const P_DZ: usize = 6;
pub const P_SPEED: usize = 7;
/// bit 0 blacklist, 1 power, 2 something to work on, 3 detector signal on.
pub const P_FLAGS: usize = 8;
pub const P_MOVED: usize = 9;
pub const P_COUNT: usize = 11;
/// 1.43.0: RS 2's settings, for the side buttons.
pub const P_RS: usize = 12;
/// The kind's own mode: Exporter reparto, Constructor soltar, Destructor recoger, Detector modo.
pub const P_MODE2: usize = 13;
pub const P_PRIO: usize = 14;
pub const P_ACCESS: usize = 15;
pub const P_VOID: usize = 16;
pub const P_DET_HI: usize = 17;
pub const P_DET_LO: usize = 18;
/// 2.5.0: the External Storage's extract priority (RS 2 keeps it apart from the insert one).
pub const P_PRIO_EXT: usize = 19;

/// Menu buttons of the Detector.
pub const B_DET_MINUS: i32 = 20;
pub const B_DET_PLUS: i32 = 21;

fn dir_of(facing: &str) -> Option<[i32; 3]> {
    Some(match facing {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        "up" => [0, 1, 0],
        "down" => [0, -1, 0],
        _ => return None,
    })
}

/// Where a port works: the block behind it first (its front faces the player who placed it,
/// so it was placed against that inventory), then the one in front.
pub fn port_targets(pos: [i32; 3], facing: &str) -> Vec<[i32; 3]> {
    match dir_of(facing) {
        // Their models draw the head opposite `facing`: that side first.
        Some(d) => vec![logic::add(pos, [-d[0], -d[1], -d[2]]), logic::add(pos, d)],
        None => Vec::new(),
    }
}

/// 1.16.0: the block the Constructor / Destructor act on: the one in front of its face.
pub fn front_of(pos: [i32; 3], facing: &str) -> Option<[i32; 3]> {
    // The head: the model draws it on the `facing` side.
    dir_of(facing).map(|d| logic::add(pos, d))
}

fn is_air_id(id: &str) -> bool {
    matches!(id, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// Blocks the Destructor never breaks.
pub fn unbreakable(id: &str) -> bool {
    is_air_id(id)
        || almacen::is_network_block(id)
        || matches!(
            id,
            "minecraft:bedrock"
                | "minecraft:barrier"
                | "minecraft:light"
                | "minecraft:command_block"
                | "minecraft:chain_command_block"
                | "minecraft:repeating_command_block"
                | "minecraft:structure_block"
                | "minecraft:structure_void"
                | "minecraft:jigsaw"
                | "minecraft:end_portal"
                | "minecraft:end_portal_frame"
                | "minecraft:end_gateway"
                | "minecraft:nether_portal"
                | "minecraft:reinforced_deepslate"
                | "minecraft:moving_piston"
                | "minecraft:piston_head"
                | "minecraft:water"
                | "minecraft:lava"
                | "minecraft:bubble_column"
                | "minecraft:fire"
                | "minecraft:soul_fire"
        )
}

pub struct Port;

#[mod_api::horizon_part]
impl BlockPart for Port {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
    /// Remembers which port the player opens (for the filter list); the furnace template opens it.
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.side != LogicalSide::Server {
            return None;
        }
        if let Some(no) = crate::rs2::guard_open(host, click) {
            return Some(no);
        }
        let dim = click.dimension.key().id().to_string();
        with(&almacen::OPEN, |m| {
            m.insert(click.player, (dim, click.pos));
        });
        None
    }

    /// Placing or removing a port changes the networks.
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        crate::rsnet::orient(level, event).map(Some)
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }

    /// 1.16.0: the Detector gives 15 while lit (its tick sets `lit`).
    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        if level.state_block(event.state).map(crate::rsnet::canon) != Some(DETECTOR) {
            return;
        }
        if level.state_string(event.state).is_some_and(|s| s.contains("active=true")) {
            event.signal = 15;
        } else {
            event.signal = 0;
        }
    }

    fn is_signal_source(&self, level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        if level.state_block(event.state).map(crate::rsnet::canon) == Some(DETECTOR) {
            event.source = true;
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Port {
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
        let Some(id) = level.block(&*host, pos).map(|b| b.id(&*host)) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let kind = port_kind(&id).unwrap_or(K_IMPORT);
        let time = level.game_time(&*host).unwrap_or(0);
        // 1.38.0: as in RS 2, the Importador and Exportador are a cable with a head: an arm
        // toward every network block beside them except on the head's side.
        if matches!(rsnet::canon(&id), "refined_storage_horizon:importador" | "refined_storage_horizon:exportador" | CONSTRUCTOR | DESTRUCTOR | crate::rsextra::EXTERNAL)
            && time.rem_euclid(4) == 0
        {
            update_arms(host, level, pos, matches!(rsnet::canon(&id), CONSTRUCTOR | DESTRUCTOR));
        }
        let key: Key = (dim.clone(), pos);
        if event.entity.items.is_empty() {
            event.entity.items.resize(PORT_UPGRADE_SLOTS, None);
        }
        let mut nbt = std::mem::take(&mut event.entity.nbt);
        let mut changed = false;
        // 2.6.5: what RS 3.5's Priority screen (External Storage) or the Detector's amount field
        // set for this block.
        if crate::rsui::apply_settings(&dim, pos, &mut nbt) {
            changed = true;
        }
        // 2.6.5: RS 3.5's Detector and External Storage have no upgrade slots: what an older
        // version left in them drops in front of the block instead of staying trapped.
        if matches!(kind, K_DETECTOR | K_EXTERNAL) {
            for i in 0..PORT_UPGRADE_SLOTS.min(event.entity.items.len()) {
                if let Some(stack) = event.entity.items[i].take() {
                    let _ = level.pop_resource(host, pos, stack);
                    changed = true;
                }
            }
        }
        let phase = (pos[0] * 7 + pos[2] * 13 + pos[1]).rem_euclid(10) as i64;
        // 1.16.0: the panel link of 1.13–1.15 is no longer used.
        if nbt.remove(&"panel".into()).is_some() {
            changed = true;
        }
        let want_len = if kind == K_INTERFACE { PORT_UPGRADE_SLOTS + IF_N } else { PORT_UPGRADE_SLOTS };
        if event.entity.items.len() < want_len {
            event.entity.items.resize(want_len, None);
        }
        // 2.1.2: only the upgrade slots (the Interfaz keeps what it exports after them).
        let ups = PortUps::read(&*host, &event.entity.items[..PORT_UPGRADE_SLOTS.min(event.entity.items.len())]);
        let speed = ups.speed;
        let filter = Filter::read(&nbt);

        // 1.23.0: every 5 ticks (was 10).
        if (time + phase).rem_euclid(5) == 0 {
            let net = rsnet::network(&*host, level, &dim, pos, time);
            let mut active = rsnet::active(&net, time);
            // 1.43.0: RS 2's redstone mode (not on the Detector nor the Interfaz, as in RS 2).
            let redstone_on = !matches!(kind, K_DETECTOR | K_INTERFACE) && !crate::rscfg::redstone_ok(&*host, level, pos, &nbt);
            if redstone_on {
                active = false;
            }
            // Idle cost once a second.
            if active && (time + phase).rem_euclid(20) == 0 {
                active = rsnet::draw(host, level, &net, time, IDLE_COST as u32);
            }
            let facing = level.block_property(&*host, pos, "facing").unwrap_or_default();
            let sources = net.sources();
            let mut moved = 0u32;
            let target_ok;
            let mut signal = false;
            let mut count = 0u64;
            match kind {
                K_CONSTRUCTOR | K_DESTRUCTOR => {
                    let front = front_of(pos, &facing);
                    let fid = front.and_then(|f| level.block(&*host, f).map(|b| b.id(&*host))).unwrap_or_default();
                    // 1.43.0: dropping items or picking them up needs only room in front.
                    target_ok = if kind == K_CONSTRUCTOR {
                        is_air_id(&fid)
                    } else {
                        !unbreakable(&fid) || (almacen::read_int(&nbt, crate::rscfg::K_PICKUP) != 0 && is_air_id(&fid))
                    };
                    // Once a second; every half second with a speed upgrade.
                    let due = speed > 0 || (time + phase).rem_euclid(10) == 0;
                    if active && target_ok && due && let Some(f) = front {
                        let done = if kind == K_CONSTRUCTOR {
                            if almacen::read_int(&nbt, crate::rscfg::K_DROP) != 0 {
                                construct_drop(host, level, &sources, f, &filter, ups.stack)
                            } else {
                                construct(host, level, &sources, f, &filter)
                            }
                        } else {
                            let broke = destruct(host, level, &sources, f, &filter, ups.fortune, ups.silk);
                            let picked = almacen::read_int(&nbt, crate::rscfg::K_PICKUP) != 0 && destruct_pickup(host, level, &sources, f, &filter);
                            broke || picked
                        };
                        if done {
                            moved = 1;
                            let _ = rsnet::draw(host, level, &net, time, COST_BLOCK);
                            changed = true;
                        }
                    }
                }
                K_EXTERNAL => {
                    // 1.38.5: the network reads and fills the inventory itself (rsextra); here
                    // only whether there is one.
                    // 2.1.2: a tank counts too (liquids).
                    target_ok = crate::rsextra::external_target(host, level, pos).is_some() || crate::rsextra::external_tanks(host, level, pos).is_some();
                }
                K_DETECTOR => {
                    target_ok = true;
                    // 1.43.0: RS 2's exact amount and modes (debajo / igual / encima).
                    let amount = crate::rscfg::det_amount(&nbt);
                    let mode = crate::rscfg::det_mode(&nbt);
                    if active {
                        let all = Filter { except: false, ..filter.clone() };
                        count = network_count(host, level, &sources, &all);
                        signal = crate::rscfg::det_on(count, amount, mode);
                    }
                    rsnet::show_active(host, level, pos, signal);
                }
                K_INTERFACE => {
                    target_ok = true;
                    if active {
                        let budget = items_per_move(speed) * if ups.stack { STACK_MULT } else { 1 };
                        let cfg = if_cfg(&nbt);
                        moved = interface_own(host, level, &sources, &mut event.entity.items, &cfg, budget);
                        if moved > 0 {
                            let _ = rsnet::draw(host, level, &net, time, cost_of(moved) as u32);
                            changed = true;
                        }
                    }
                }
                _ => {
                    // The inventory it works on (never a network block or a cable).
                    let target = port_targets(pos, &facing).into_iter().find(|t| {
                        let Some(tid) = level.block(&*host, *t).map(|b| b.id(&*host)) else { return false };
                        // 2.2.0: a block that only answers for the face touching the port counts
                        // too (as the External Storage), not only one with a whole inventory.
                        !almacen::is_network_block(&tid)
                            && (level.capability(host, &ITEMS, *t, face_toward(*t, pos)).is_some_and(|c| c.size(host) > 0)
                                || level.capability(host, &ITEMS, *t, None).is_some())
                    });
                    target_ok = target.is_some();
                    if active && let Some(t) = target {
                        let budget = items_per_move(speed) * if ups.stack { STACK_MULT } else { 1 };
                        // 1.35.1: as in RS 2, it works on the face of the block that touches it (a
                        // furnace takes fuel by the sides, what burns by the top and gives the result
                        // by the bottom).
                        PORT_SIDE.with(|c| c.set(face_toward(t, pos)));
                        moved = match kind {
                            K_EXPORT if ups.regulator => export_regulated(host, level, &sources, t, &filter, budget),
                            K_EXPORT => {
                                // 1.43.0: RS 2's scheduling: by default the first filter item it can
                                // export, by turns one after another, or a random one.
                                let mode = almacen::read_int(&nbt, crate::rscfg::K_SCHED).rem_euclid(3);
                                let turn = almacen::read_int(&nbt, crate::rscfg::K_TURN).max(0) as usize;
                                let (n, next) = export_scheduled(host, level, &sources, t, &filter, budget, mode, turn, time);
                                if next != turn {
                                    nbt.insert(crate::rscfg::K_TURN.into(), Tag::Int(next as i32));
                                }
                                n
                            }
                            K_INTERFACE => interface(host, level, &sources, t, &filter, budget),
                            _ => import(host, level, &sources, t, &filter, budget),
                        };
                        // 2.2.0: the face is only for this port's move.
                        PORT_SIDE.with(|c| c.set(None));
                        if moved > 0 {
                            let _ = rsnet::draw(host, level, &net, time, cost_of(moved) as u32);
                            changed = true;
                        }
                    }
                }
            }
            // 2.1.2: RS 2's Autocrafting Upgrade: an Exporter or Constructor asks for what it
            // can't find; its own requests run here, as a grid runs its own.
            if matches!(kind, K_EXPORT | K_CONSTRUCTOR) {
                if ups.autocraft && active && moved == 0 && (time + phase).rem_euclid(40) == 0 && !crate::autocraft::has_jobs(&key) {
                    request_missing(host, level, &key, &net, &sources, &filter, time);
                }
                if crate::autocraft::has_jobs(&key) {
                    if !ups.autocraft {
                        let _ = crate::autocraft::cancel_all(&key);
                    } else if active {
                        let _ = crate::autocraft::run_jobs(host, level, &key, &sources, 4, time);
                    }
                }
            }
            if kind != K_DETECTOR {
                rsnet::show_active(host, level, pos, active);
            }
            let window = (almacen::read_int(&nbt, "movidos") as i64 * 9 / 10) as i32 + moved as i32;
            nbt.insert("movidos".into(), Tag::Int(window.min(30_000)));
            let link = match (net.shape.members.is_empty(), net.shape.controllers.len(), active) {
                (true, _, _) => 0,
                (_, 0, _) => 2,
                // 1.27.0: several controllers may share a network, as in RS 2.
                (_, _, true) => 1,
                (_, _, false) => 3,
            };
            let off = net.shape.controllers.first().map_or([0; 3], |c| [c[0] - pos[0], c[1] - pos[1], c[2] - pos[2]]);
            let mut flags = 0;
            if filter.except {
                flags |= 1;
            }
            // 2.3.1: exact (components) filter.
            if filter.exact {
                flags |= 32;
            }
            if redstone_on {
                flags |= 16;
            }
            if active {
                flags |= 2;
            }
            if target_ok {
                flags |= 4;
            }
            if signal {
                flags |= 8;
            }
            let k_stored = if active { (rsnet::stored(host, level, &net, time) / 10).min(CAPACITY as u64 * 100) as i32 } else { 0 };
            let data = vec![
                k_stored.min(32767),
                CAPACITY / 10,
                kind as i32,
                link,
                off[0].clamp(-999, 999),
                off[1].clamp(-999, 999),
                off[2].clamp(-999, 999),
                ups.pack(),
                flags,
                window.min(30_000),
                almacen::read_int(&nbt, "det_paso").clamp(0, DETECTOR_STEPS.len() as i32 - 1),
                count.min(32767) as i32,
                almacen::read_int(&nbt, crate::rscfg::K_RS).clamp(0, 2),
                match kind {
                    K_EXPORT => almacen::read_int(&nbt, crate::rscfg::K_SCHED).clamp(0, 2),
                    K_CONSTRUCTOR => almacen::read_int(&nbt, crate::rscfg::K_DROP).clamp(0, 1),
                    K_DESTRUCTOR => almacen::read_int(&nbt, crate::rscfg::K_PICKUP).clamp(0, 1),
                    K_DETECTOR => crate::rscfg::det_mode(&nbt),
                    _ => 0,
                },
                crate::rscfg::prio_insert(&nbt),
                almacen::read_int(&nbt, crate::rscfg::K_ACCESS).clamp(0, 2),
                almacen::read_int(&nbt, crate::rscfg::K_VOID).clamp(0, 1),
                (crate::rscfg::det_amount(&nbt) >> 15) as i32,
                (crate::rscfg::det_amount(&nbt) & 0x7FFF) as i32,
                crate::rscfg::prio_extract(&nbt),
            ];
            if event.entity.data != data {
                event.entity.data = data;
                changed = true;
            }
        }
        // The filter list for the open menu.
        let watched = with(&almacen::VIEWERS, |v| v.get(&key).is_some_and(|&t| time - t <= 40 && time >= t));
        if watched && (time + phase).rem_euclid(5) == 0 {
            let power = event.entity.data.get(P_FLAGS).is_some_and(|f| f & 2 != 0);
            with(&almacen::LISTINGS, |l| {
                let shown = if kind == K_INTERFACE {
                    if_cfg(&nbt).into_iter().map(|c| c.map(|(i, n)| format!("{i}*{n}")).unwrap_or_default()).collect()
                } else {
                    filter.ids.clone()
                };
                l.insert(key.clone(), almacen::Listing { power, filter: shown, ..Default::default() });
            });
        }
        event.entity.nbt = nbt;
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn screen(&self, _host: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        if port_kind(event.block) == Some(K_INTERFACE) {
            let mut slots: Vec<Option<[f32; 2]>> = (0..PORT_UPGRADE_SLOTS).map(|i| Some([P_UP[0], P_UP[1] + 18.0 * i as f32])).collect();
            slots.extend((0..IF_N).map(|k| Some([8.0 + 18.0 * k as f32, IF_OUT_Y])));
            return Some(Screen {
                width: IF_W,
                height: IF_H,
                slots: crate::slots_of(slots),
                inventory_y: 100.0,
                inventory_x: 8.0,
                own_labels: true,
                own_background: true,
                recipe_book: None,
                recipe_book_toggle: None, ..Default::default() });
        }
        Some(port_screen(port_kind(event.block)))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        port_draw(host, event.block, event.data, &mut *event.draw, event.origin);
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        port_click(event.block, event.data, event.at, event.right, crate::rscfg::prio_target(_host))
    }

    fn screen_tooltip(&self, _host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let start = event.lines.len();
        // 2.6.5: the priority CTRL / ALT would change, for the priority button's tooltip.
        PRIO_HELD.store(crate::rscfg::prio_target(_host), std::sync::atomic::Ordering::Relaxed);
        #[allow(clippy::redundant_closure_call)]
        (|| {
        event.lines.extend(port_tooltip(event.block, event.data, event.at));
    })();
        crate::almacen::compact_tip(_host, &mut event.lines, start);
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if crate::rscfg::handle(event.context.id, &mut event.entity.nbt) {
            return;
        }
        match event.context.id {
            almacen::B_FILTER => {
                let mut f = Filter::read(&event.entity.nbt);
                match event.carried.as_ref().filter(|s| s.count() > 0) {
                    Some(stack) => f.toggle(&*host, stack),
                    None => f.clear(),
                }
                f.write(&mut event.entity.nbt);
            }
            almacen::B_FILTER_EXACT => almacen::toggle_exact(&mut event.entity.nbt),
            almacen::B_FILTER_MODE => {
                let now = almacen::read_int(&event.entity.nbt, "filtro_gen_modo");
                event.entity.nbt.insert("filtro_gen_modo".into(), Tag::Int(if now != 0 { 0 } else { 1 }));
            }
            b if (B_IF_CFG..B_IF_CFG + IF_N as i32).contains(&b) => {
                let k = (b - B_IF_CFG) as usize;
                let mut cfg = if_cfg(&event.entity.nbt);
                cfg[k] = match event.carried.as_ref().filter(|s| s.count() > 0) {
                    Some(stack) => {
                        let id = stack.item().id(&*host);
                        // The same item again adds the carried amount.
                        let n = match &cfg[k] {
                            Some((old, n)) if *old == id => n + stack.count(),
                            _ => stack.count(),
                        };
                        Some((id, n.min(IF_MAX)))
                    }
                    None => None,
                };
                if_cfg_write(&mut event.entity.nbt, &cfg);
            }
            B_DET_MINUS | B_DET_PLUS => {
                let now = almacen::read_int(&event.entity.nbt, "det_paso");
                let step = if event.context.id == B_DET_PLUS { now + 1 } else { now - 1 };
                event.entity.nbt.insert("det_paso".into(), Tag::Int(step.clamp(0, DETECTOR_STEPS.len() as i32 - 1)));
            }
            _ => {}
        }
    }
}

/// Importer: up to `budget` items from `target` into the discs (what passes the filter; a
/// helper only gives its outputs). What was moved.
fn import(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], target: [i32; 3], filter: &Filter, budget: u32) -> u32 {
    import_where(host, level, sources, target, budget, filter.needs_key(), |id, key| filter.imports_key(id, key, false))
}

/// `take` gets each item's id and, when `keys` (an exact filter), its stack's key.
fn import_where(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], target: [i32; 3], budget: u32, keys: bool, take: impl Fn(&str, Option<&str>) -> bool) -> u32 {
    let Some(cap) = target_cap(host, level, target) else { return 0 };
    // 2.2.0: the Importer only takes out of its target (`ExtractionOnly`), walking the slots that
    // hold something as the SDK's live views (`non_empty_views`).
    let from = ExtractionOnly::new(crate::adaptadores::Borrowed(&*cap));
    let mut left = budget;
    for view in non_empty_views(host, &from) {
        if left == 0 {
            break;
        }
        let i = view.index();
        let Some(r) = view.resource(host) else { continue };
        let n = view.amount(host).min(left);
        if n == 0 {
            continue;
        }
        let key = if keys { r.to_stack(1).and_then(|st| almacen::stack_key(&*host, &st)) } else { None };
        if !take(&r.item().id(&*host), key.as_deref()) {
            continue;
        }
        let Some(proto) = r.to_stack(1) else { continue };
        let got = host.transaction(|h, tx| Ok::<u32, ()>(view.extract(h, tx, n))).unwrap_or(0).min(n);
        let Some(stack) = almacen::keep_count(proto, got) else { continue };
        let mut put = got;
        if let Some(rest) = almacen::insert(host, level, sources, stack) {
            let res = ItemResource::of(&rest);
            let c = rest.count();
            // What the discs can't take goes back where it was (or anywhere in the target).
            let mut back = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, i, &res, c))).unwrap_or(0).min(c);
            if back < c {
                back += host.transaction(|h, tx| Ok::<u32, ()>(cap.insert_any(h, tx, &res, c - back))).unwrap_or(0).min(c - back);
            }
            if back < c
                && let Some(lost) = almacen::keep_count(rest, c - back)
            {
                // 2.2.0: never destroyed: dropped by the port if the target refuses it back.
                let _ = level.pop_resource(host, target, lost);
            }
            put -= c.min(put);
        }
        left -= put.min(left);
        if put == 0 {
            // The discs are full.
            break;
        }
    }
    budget - left
}

/// Exporter: up to `budget` items of the filter's list from the discs into `target`.
fn export(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], target: [i32; 3], filter: &Filter, budget: u32) -> u32 {
    let Some(cap) = target_cap(host, level, target) else { return 0 };
    // 2.2.0: the port only puts into its target (`InsertionOnly`).
    let to = InsertionOnly::new(crate::adaptadores::Borrowed(&*cap));
    let mut left = budget;
    for (fi, fid) in filter.ids.iter().enumerate() {
        if left == 0 {
            break;
        }
        let Some(item) = Identifier::parse(fid).ok().and_then(|i| host.item_key(&i)) else { continue };
        // 2.3.1: an exact filter takes out that very stack.
        let proto = filter.exact_proto(&*host, fi).or_else(|| almacen::find_proto(host, level, sources, item));
        let Some(proto) = proto else { continue };
        let max = host.max_stack_size(item).unwrap_or(64);
        let want = left.min(max);
        let got = almacen::extract(host, level, sources, &proto, want);
        if got == 0 {
            continue;
        }
        let res = ItemResource::of(&proto);
        let put = host.transaction(|h, tx| Ok::<u32, ()>(to.insert_any(h, tx, &res, got))).unwrap_or(0).min(got);
        give_back(host, level, sources, target, &proto, got - put);
        left -= put.min(left);
    }
    budget - left
}

/// 2.2.0: how many of `item` `handler` holds, through the SDK's live views.
fn held_in<H: ResourceHandler<ItemResource> + ?Sized>(host: &mut dyn ServerHost, handler: &H, item: ItemKey) -> u32 {
    let mut have = 0u32;
    for view in non_empty_views(host, handler) {
        if view.resource(host).is_some_and(|r| r.item() == item) {
            have = have.saturating_add(view.amount(host));
        }
    }
    have
}

/// 2.3.1: how many stacks with key `key` (of `item`) `handler` holds.
fn held_exact<H: ResourceHandler<ItemResource> + ?Sized>(host: &mut dyn ServerHost, handler: &H, item: ItemKey, key: &str) -> u32 {
    let mut have = 0u32;
    for view in non_empty_views(host, handler) {
        let Some(r) = view.resource(host) else { continue };
        if r.item() == item && r.to_stack(1).and_then(|st| almacen::stack_key(&*host, &st)).as_deref() == Some(key) {
            have = have.saturating_add(view.amount(host));
        }
    }
    have
}

/// 2.2.0: `n` of `proto` that came out of the network and the target did not take go back to
/// the network; what it can't take either is dropped at `target` instead of being destroyed.
fn give_back(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], target: [i32; 3], proto: &ItemStack, n: u32) {
    let Some(back) = almacen::keep_count(proto.clone(), n) else { return };
    if let Some(rest) = almacen::insert(host, level, sources, back) {
        let _ = level.pop_resource(host, target, rest);
    }
}

/// 1.29.0 (Mejora reguladora): exports each filter item only until the target holds one stack.
fn export_regulated(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], target: [i32; 3], filter: &Filter, budget: u32) -> u32 {
    let Some(cap) = target_cap(host, level, target) else { return 0 };
    // 2.2.0: the port only puts into its target (`InsertionOnly`).
    let to = InsertionOnly::new(crate::adaptadores::Borrowed(&*cap));
    let mut left = budget;
    for (fi, fid) in filter.ids.iter().enumerate() {
        if left == 0 {
            break;
        }
        let Some(item) = Identifier::parse(fid).ok().and_then(|i| host.item_key(&i)) else { continue };
        let max = host.max_stack_size(item).unwrap_or(64);
        // 2.3.1: an exact filter keeps (and counts) that very stack.
        let exact = filter.exact_proto(&*host, fi);
        let have = match exact.as_ref().and_then(|p| almacen::stack_key(&*host, p)) {
            Some(k) => held_exact(host, &to, item, &k),
            None => held_in(host, &to, item),
        };
        if have >= max {
            continue;
        }
        let Some(proto) = exact.or_else(|| almacen::find_proto(host, level, sources, item)) else { continue };
        let got = almacen::extract(host, level, sources, &proto, (max - have).min(left));
        if got == 0 {
            continue;
        }
        let res = ItemResource::of(&proto);
        let put = host.transaction(|h, tx| Ok::<u32, ()>(to.insert_any(h, tx, &res, got))).unwrap_or(0).min(got);
        give_back(host, level, sources, target, &proto, got - put);
        left -= put.min(left);
    }
    budget - left
}

/// 1.16.0 Interfaz: keeps one stack of each filter item in `target` (from the discs)
/// and takes everything else from it into the discs.
fn interface(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], target: [i32; 3], filter: &Filter, budget: u32) -> u32 {
    let Some(cap) = target_cap(host, level, target) else { return 0 };
    // 2.2.0: the port only puts into its target (`InsertionOnly`).
    let to = InsertionOnly::new(crate::adaptadores::Borrowed(&*cap));
    let mut left = budget;
    for (fi, fid) in filter.ids.iter().enumerate() {
        if left == 0 {
            break;
        }
        let Some(item) = Identifier::parse(fid).ok().and_then(|i| host.item_key(&i)) else { continue };
        let max = host.max_stack_size(item).unwrap_or(64);
        // 2.3.1: an exact filter keeps (and counts) that very stack.
        let exact = filter.exact_proto(&*host, fi);
        let have = match exact.as_ref().and_then(|p| almacen::stack_key(&*host, p)) {
            Some(k) => held_exact(host, &to, item, &k),
            None => held_in(host, &to, item),
        };
        if have >= max {
            continue;
        }
        let Some(proto) = exact.or_else(|| almacen::find_proto(host, level, sources, item)) else { continue };
        let want = (max - have).min(left);
        let got = almacen::extract(host, level, sources, &proto, want);
        if got == 0 {
            continue;
        }
        let res = ItemResource::of(&proto);
        let put = host.transaction(|h, tx| Ok::<u32, ()>(to.insert_any(h, tx, &res, got))).unwrap_or(0).min(got);
        give_back(host, level, sources, target, &proto, got - put);
        left -= put.min(left);
    }
    let moved_in = import_where(host, level, sources, target, left, filter.needs_key(), |id, key| !filter.listed(id, key));
    budget - left + moved_in
}

/// 1.16.0 Constructor: places at `at` the first filter item that is a block and the discs
/// hold. Whether it placed one.
fn construct(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], at: [i32; 3], filter: &Filter) -> bool {
    for (fi, fid) in filter.ids.iter().enumerate() {
        let Some(item) = Identifier::parse(fid).ok().and_then(|i| host.item_key(&i)) else { continue };
        let Some(block) = host.item_block(item) else { continue };
        let Some(state) = host.block_state_default(block) else { continue };
        let Some(proto) = filter.exact_proto(&*host, fi).or_else(|| almacen::find_proto(host, level, sources, item)) else { continue };
        if almacen::extract(host, level, sources, &proto, 1) != 1 {
            continue;
        }
        if matches!(level.set_block(host, at, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS), Ok(true)) {
            return true;
        }
        // Refused: back into the discs.
        let _ = almacen::insert(host, level, sources, proto);
    }
    false
}

/// 1.43.0 Constructor with «soltar ítems» (RS 2): drops in front the first filter item the
/// discs hold, block or not (one; a stack with the stack upgrade). Whether it dropped one.
fn construct_drop(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], at: [i32; 3], filter: &Filter, stack: bool) -> bool {
    for (fi, fid) in filter.ids.iter().enumerate() {
        let Some(item) = Identifier::parse(fid).ok().and_then(|i| host.item_key(&i)) else { continue };
        let Some(proto) = filter.exact_proto(&*host, fi).or_else(|| almacen::find_proto(host, level, sources, item)) else { continue };
        let want = if stack { host.max_stack_size(item).unwrap_or(64) } else { 1 };
        let got = almacen::extract(host, level, sources, &proto, want);
        if got == 0 {
            continue;
        }
        let Some(out) = almacen::keep_count(proto.clone(), got) else { continue };
        let (x, y, z) = (at[0] as f64 + 0.5, at[1] as f64 + 0.3, at[2] as f64 + 0.5);
        match level.spawn_item(host, x, y, z, out, 10) {
            Ok(Some(_)) => return true,
            _ => {
                if let Some(back) = almacen::keep_count(proto, got) {
                    let _ = almacen::insert(host, level, sources, back);
                }
            }
        }
    }
    false
}

/// 1.43.0 Destructor with «recoger ítems» (RS 2): the dropped items in the block in front go
/// into the discs (what the filter lets). Whether it took any.
fn destruct_pickup(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], at: [i32; 3], filter: &Filter) -> bool {
    let min = [at[0] as f64, at[1] as f64, at[2] as f64];
    let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
    let Some(entities) = level.entities_in(&*host, min, max) else { return false };
    let mut took = false;
    for entity in entities {
        let Some(item) = host.item_entity(entity) else { continue };
        let Some(stack) = item.stack(&*host) else { continue };
        let key = almacen::key_for(&*host, filter, Some(&stack));
        if stack.count() == 0 || !filter.imports_key(&stack.item().id(&*host), key.as_deref(), false) {
            continue;
        }
        let before = stack.count();
        match almacen::insert(host, level, sources, stack) {
            None => {
                entity.discard(host);
                took = true;
            }
            Some(left) => {
                if left.count() < before {
                    let _ = item.set_stack(host, left);
                    took = true;
                }
            }
        }
    }
    took
}

/// 1.43.0 Exporter with RS 2's scheduling: 0 the first filter item it can export, 1 by turns
/// (each time the next one), 2 a random one. What it moved, and the next turn.
#[allow(clippy::too_many_arguments)]
fn export_scheduled(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], target: [i32; 3], filter: &Filter, budget: u32, mode: i32, turn: usize, time: i64) -> (u32, usize) {
    let n = filter.ids.len();
    if n == 0 {
        return (0, turn);
    }
    let start = match mode {
        1 => turn % n,
        2 => (time.unsigned_abs().wrapping_mul(2_654_435_761) >> 7) as usize % n,
        _ => 0,
    };
    for k in 0..n {
        let i = (start + k) % n;
        let one = filter.only(i);
        let moved = export(host, level, sources, target, &one, budget);
        if moved > 0 {
            return (moved, if mode == 1 { (i + 1) % n } else { turn });
        }
        if mode == 2 {
            // Random: only the one drawn this time.
            break;
        }
    }
    (0, turn)
}

/// 1.16.0 Destructor: breaks the block at `at` (as a netherite pickaxe) when the filter lets
/// it, its drops into the discs (what doesn't fit drops in the world). Whether it broke one.
fn destruct(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], at: [i32; 3], filter: &Filter, fortune: u8, silk: bool) -> bool {
    let Some(block) = level.block(&*host, at) else { return false };
    let id = block.id(&*host);
    if unbreakable(&id) {
        return false;
    }
    let item_id = host.block_item(block).map(|i| i.id(&*host)).unwrap_or_else(|| id.clone());
    let passes = if filter.except {
        filter.imports(&item_id, false) && filter.imports(&id, false)
    } else {
        filter.imports(&item_id, false) || filter.imports(&id, false)
    };
    if !passes {
        return false;
    }
    let mut tool = Identifier::parse("minecraft:netherite_pickaxe").ok().and_then(|i| host.item_key(&i)).and_then(|k| ItemStack::new(k, 1));
    // 1.19.0: RS's Fortune and Silk Touch upgrades enchant the Destructor's pickaxe.
    if let Some(t) = tool.as_mut() {
        enchant_tool(t, fortune, silk);
    }
    let drops = match level.destroy_block(host, at, true, tool.as_ref(), true) {
        Ok(Some(d)) => d,
        _ => return false,
    };
    for d in drops.into_iter().filter(|d| d.count() > 0) {
        if let Some(rest) = almacen::insert(host, level, sources, d) {
            let _ = level.pop_resource(host, at, rest);
        }
    }
    true
}

/// 1.16.0 Detector: how many of the filter's items the discs hold (all items with no filter).
/// 2.1.2: the filtered item an Exporter or Constructor with the Autocrafting Upgrade asks
/// for: the first of its white list the network has none of and a pattern makes. A black
/// list or an empty filter asks for nothing (as RS 2).
pub fn missing_to_craft(filter: &Filter, stocked: impl Fn(&str) -> bool, craftable: impl Fn(&str) -> bool) -> Option<String> {
    if filter.except {
        return None;
    }
    filter.ids.iter().find(|id| !stocked(id) && craftable(id)).cloned()
}

/// 2.1.2: queues one craft of the item [`missing_to_craft`] picks, as a request of the port
/// itself (it runs in the port's tick).
fn request_missing(host: &mut dyn ServerHost, level: LevelRef, key: &Key, net: &rsnet::Net, sources: &[Source], filter: &Filter, time: i64) {
    if filter.except || filter.ids.is_empty() {
        return;
    }
    let pats = crate::autocraft::net_patterns(net, time);
    if pats.is_empty() {
        return;
    }
    let all = almacen::aggregate(host, level, sources);
    let stocked: Vec<String> = all.values().filter(|(_, n)| *n > 0).map(|(p, _)| p.item().id(&*host)).collect();
    let makes: Vec<String> = pats.iter().map(|(_, p)| p.output.item().id(&*host)).collect();
    let Some(id) = missing_to_craft(filter, |i| stocked.iter().any(|s| s == i), |i| makes.iter().any(|m| m == i)) else { return };
    let Some((_, p)) = pats.iter().find(|(_, p)| p.output.item().id(&*host) == id) else { return };
    let (target, qty) = (p.out_key.clone(), p.output.count().max(1) as u64);
    let stock: std::collections::HashMap<String, u64> = all.into_iter().map(|(k, (_, n))| (k, n)).collect();
    let _ = crate::autocraft::start_job(&*host, key, 0, &target, qty, &stock, pats, crate::autocraft::MAX_DEPTH, false, false, time);
}

fn network_count(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], filter: &Filter) -> u64 {
    let all = almacen::aggregate(host, level, sources);
    if filter.ids.is_empty() {
        return all.values().map(|(_, n)| *n).sum();
    }
    // 2.3.1: an exact filter counts only its own stacks (the map is keyed by stack).
    let keys = filter.needs_key();
    all.iter().filter(|(k, (p, _))| filter.listed(&p.item().id(&*host), if keys { Some(k.as_str()) } else { None })).map(|(_, (_, n))| *n).sum()
}

// ------------------------------------------------------------------------ port screen

/// 2.6.5: RS 3.5's port screens, each with its own texture and Java coordinates:
/// - Importer, Exporter, Constructor, Destructor (`AbstractFilterScreen`, `generic_filter.png`,
///   210 × 137): the nine filter slots at (8, 20), the four upgrade slots at (187, 6), the
///   inventory at 55 («Inventory» at 42), the side buttons at the left;
/// - External Storage (`ExternalStorageScreen`): the same texture 176 wide (no upgrades);
/// - Detector (`DetectorScreen`, `amount_with_inventory.png`, 176 × 188): +1 / +10 / +64 at (40, 20),
///   −1 / −10 / −64 at (40, 70), the amount field at (45, 51), its filter slot at (116, 47), the
///   inventory at 106 («Inventory» at 94).
const SX: f32 = crate::rscfg::SIDE_X;
const P_FILTER: [f32; 2] = [8.0, 20.0];
const P_FILTER_N: usize = 9;
const P_UP: [f32; 2] = [187.0, 6.0];
const P_TEX: &str = "refined_storage_horizon:gui/rs/generic_filter";
const DET_TEX: &str = "refined_storage_horizon:gui/rs/amount_with_inventory";
const DET_SLOT: [f32; 2] = [116.0, 47.0];
const DET_FIELD: [f32; 4] = [45.0, 51.0, 53.0, 9.0];
const DET_INC_TOP: [f32; 2] = [40.0, 20.0];
const DET_INC_BOTTOM: [f32; 2] = [40.0, 70.0];
const DET_STEPS: [i64; 3] = [1, 10, 64];
/// The side button that opens RS's Priority screen (no menu button of its own).
const SIDE_PRIO: i32 = -1;

/// The panel's width and height, and where its inventory is, for each kind.
fn port_dims(kind: Option<u8>) -> (f32, f32, f32) {
    match kind {
        Some(K_DETECTOR) => (176.0, 188.0, 106.0),
        Some(K_EXTERNAL) => (176.0, 137.0, 55.0),
        _ => (210.0, 137.0, 55.0),
    }
}

fn has_upgrades(kind: Option<u8>) -> bool {
    !matches!(kind, Some(K_DETECTOR) | Some(K_EXTERNAL))
}

pub fn port_screen(kind: Option<u8>) -> Screen {
    let (w, h, inv) = port_dims(kind);
    let ups = has_upgrades(kind);
    Screen {
        width: SX + w,
        height: h,
        slots: crate::slots_of((0..PORT_UPGRADE_SLOTS).map(|i| ups.then(|| [SX + P_UP[0], P_UP[1] + 18.0 * i as f32])).collect()),
        inventory_y: inv,
        inventory_x: SX + 8.0,
        own_labels: true,
        own_background: true,
        recipe_book: None,
        recipe_book_toggle: None, ..Default::default() }
}

fn get(data: &[i32], i: usize) -> i32 {
    data.get(i).copied().unwrap_or(0)
}

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn filter_rect(kind: Option<u8>) -> [f32; 4] {
    if kind == Some(K_DETECTOR) {
        return [DET_SLOT[0] - 1.0, DET_SLOT[1] - 1.0, 18.0, 18.0];
    }
    [P_FILTER[0] - 1.0, P_FILTER[1] - 1.0, 18.0 * P_FILTER_N as f32, 18.0]
}

fn port_title(block: &str) -> &'static str {
    match port_kind(block) {
        Some(K_EXPORT) => tr!("rsh.exporter"),
        Some(K_INTERFACE) => tr!("rsh.interface"),
        Some(K_CONSTRUCTOR) => tr!("rsh.constructor"),
        Some(K_DESTRUCTOR) => tr!("rsh.destructor"),
        Some(K_DETECTOR) => tr!("rsh.detector"),
        Some(K_EXTERNAL) => tr!("rsh.external_storage"),
        _ => tr!("rsh.importer"),
    }
}

/// RS 3.5's side buttons of each port, top to bottom (button id, icon).
fn side_list(kind: Option<u8>, data: &[i32]) -> Vec<(i32, u8)> {
    use crate::rscfg::*;
    let rs = (B_RS, IC_RS[get(data, P_RS).clamp(0, 2) as usize]);
    let m2 = get(data, P_MODE2).max(0) as usize;
    let flags = get(data, P_FLAGS);
    let mode = (almacen::B_FILTER_MODE, IC_FILTER[(flags & 1 != 0) as usize]);
    let ex = (almacen::B_FILTER_EXACT, if flags & 32 != 0 { IC_EXACT } else { IC_FUZZY });
    match kind {
        Some(K_IMPORT) => vec![rs, mode, ex],
        Some(K_EXPORT) => vec![rs, ex, (B_SCHED, IC_SCHED[m2.min(2)])],
        Some(K_CONSTRUCTOR) => vec![rs, ex, (B_DROP, IC_DROP[m2.min(1)])],
        Some(K_DESTRUCTOR) => vec![rs, mode, (B_PICKUP, IC_PICKUP[m2.min(1)])],
        Some(K_DETECTOR) => vec![ex, (B_DET_MODE, IC_DET[get(data, P_MODE2).clamp(0, 2) as usize])],
        Some(K_EXTERNAL) => vec![
            rs,
            mode,
            ex,
            (B_ACCESS, IC_ACCESS[get(data, P_ACCESS).clamp(0, 2) as usize]),
            (SIDE_PRIO, IC_PRIO),
            (B_VOID, IC_VOID[get(data, P_VOID).clamp(0, 1) as usize]),
        ],
        _ => Vec::new(),
    }
}

fn det_amount_of(data: &[i32]) -> i64 {
    ((get(data, P_DET_HI).max(0) as i64) << 15) | (get(data, P_DET_LO).max(0) as i64 & 0x7FFF)
}

fn det_inc_rect(top: bool, i: usize) -> [f32; 4] {
    let p = if top { DET_INC_TOP } else { DET_INC_BOTTOM };
    [p[0] + 33.0 * i as f32, p[1], 30.0, 20.0]
}

/// The network line of the status.
pub fn network_line(data: &[i32]) -> String {
    match get(data, P_LINK) {
        1 => tr!("rsh.network_active_controller", get(data, P_DX), get(data, P_DY), get(data, P_DZ)),
        2 => tr!("rsh.network_without_a_controller").into(),
        3 => tr!("rsh.controller_has_no_energy").into(),
        4 => tr!("rsh.more_than_one_controller_2").into(),
        _ => tr!("rsh.no_cable").into(),
    }
}

/// The status lines (the port's own extra: RS shows none; a tooltip on the title).
pub fn status_lines(block: &str, data: &[i32]) -> [String; 2] {
    let ok = get(data, P_FLAGS) & 4 != 0;
    let second = match port_kind(block) {
        Some(K_CONSTRUCTOR) => tr!("rsh.in_front", if ok { tr!("rsh.free") } else { tr!("rsh.occupied") }),
        Some(K_EXTERNAL) => (if ok { tr!("rsh.inventory_connected") } else { tr!("rsh.no_inventory_in_front") }).to_string(),
        Some(K_DESTRUCTOR) => tr!("rsh.in_front", if ok { tr!("rsh.block_to_break") } else { tr!("rsh.nothing_to_break") }),
        Some(K_DETECTOR) => {
            let on = get(data, P_FLAGS) & 8 != 0;
            tr!("rsh.has_signal", get(data, P_COUNT), if on { tr!("rsh.on") } else { tr!("rsh.off") })
        }
        _ => {
            let ups = PortUps::unpack(get(data, P_SPEED));
            let n = items_per_move(ups.speed) * if ups.stack { STACK_MULT } else { 1 };
            tr!("rsh.inventory_0_5_s", if ok { tr!("rsh.yes") } else { tr!("rsh.no") }, n)
        }
    };
    [network_line(data), second]
}

fn port_draw(host: &dyn ClientHost, block: &str, data: &[i32], draw: &mut dyn DrawContext, origin: [f32; 2]) {
    let filter = almacen::client_touch();
    let kind = port_kind(block);
    if kind == Some(K_INTERFACE) {
        let o = origin;
        let at = |x: f32, y: f32| [o[0] + x, o[1] + y];
        if !draw.sprite(IF_TEX, [0.0, 0.0, IF_W, IF_H], [o[0], o[1], IF_W, IF_H], None) {
            almacen::draw_panel_bg(draw, o[0], o[1], 176.0, IF_H);
            for k in 0..IF_N {
                almacen::draw_slot(draw, o[0] + 8.0 + 18.0 * k as f32, o[1] + IF_CFG_Y);
                almacen::draw_slot(draw, o[0] + 8.0 + 18.0 * k as f32, o[1] + IF_OUT_Y);
            }
        }
        // RS 2's texture has room for one upgrade: the side panel is drawn whole, tall enough
        // for all four upgrade slots, over it.
        almacen::draw_panel_bg(draw, o[0] + 180.0, o[1], 30.0, 10.0 + 18.0 * PORT_UPGRADE_SLOTS as f32);
        for i in 0..PORT_UPGRADE_SLOTS {
            almacen::draw_slot(draw, o[0] + P_UP[0], o[1] + P_UP[1] + 18.0 * i as f32);
        }
        crate::rscfg::title(draw, o, tr!("rsh.interface"));
        // 2.4.2: RS 2 has no label over the exported row.
        crate::rscfg::inventory_label(draw, o, 88.0);
        for k in 0..IF_N {
            let Some((id, n)) = filter.get(k).and_then(|e| e.split_once('*')) else { continue };
            let x = o[0] + 8.0 + 18.0 * k as f32;
            if let Some(key) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) {
                draw.item(key, [x, o[1] + IF_CFG_Y], 16.0);
                let w = draw.text_width(n);
                draw.text(n, at(17.0 - w + 8.0 + 18.0 * k as f32, IF_CFG_Y + 9.0), 0xFFFF_FFFF, true);
            }
        }
        let _ = data;
        return;
    }
    let o = [origin[0] + SX, origin[1]];
    let (w, h, inv) = port_dims(kind);
    for (i, (_, icon)) in side_list(kind, data).iter().enumerate() {
        crate::rscfg::exact_button(draw, o, crate::rscfg::side(i), *icon);
    }
    if kind == Some(K_DETECTOR) {
        if !draw.sprite(DET_TEX, [0.0, 0.0, w, h], [o[0], o[1], w, h], None) {
            almacen::draw_panel_bg(draw, o[0], o[1], w, h);
            almacen::draw_slot(draw, o[0] + DET_SLOT[0], o[1] + DET_SLOT[1]);
            almacen::player_slots(draw, [o[0], o[1] + inv - 84.0]);
        }
    } else if !draw.sprite(P_TEX, [0.0, 0.0, w, h], [o[0], o[1], w, h], None) {
        almacen::draw_panel_bg(draw, o[0], o[1], 176.0, h);
        for k in 0..P_FILTER_N {
            almacen::draw_slot(draw, o[0] + P_FILTER[0] + k as f32 * 18.0, o[1] + P_FILTER[1]);
        }
        if has_upgrades(kind) {
            almacen::draw_panel_bg(draw, o[0] + 180.0, o[1], 30.0, 82.0);
            for i in 0..PORT_UPGRADE_SLOTS {
                almacen::draw_slot(draw, o[0] + P_UP[0], o[1] + P_UP[1] + 18.0 * i as f32);
            }
        }
        almacen::player_slots(draw, [o[0], o[1] + inv - 84.0]);
    }
    crate::rscfg::title(draw, o, port_title(block));
    crate::rscfg::inventory_label(draw, o, inv - 12.0);
    if kind == Some(K_DETECTOR) {
        // RS's increment buttons (the game's own buttons) and its amount field.
        let mouse = PORT_MOUSE.lock().map(|m| *m).unwrap_or([-1.0, -1.0]);
        for (i, n) in DET_STEPS.iter().enumerate() {
            for (top, label) in [(true, format!("+{n}")), (false, format!("-{n}"))] {
                let r = det_inc_rect(top, i);
                let hover = inside(r, [mouse[0] - SX, mouse[1]]);
                let _ = draw.widget_button([o[0] + r[0], o[1] + r[1], r[2], r[3]], &Text::literal(&label), true, hover);
            }
        }
        let text = crate::rsui::det_text(det_amount_of(data));
        let color = if crate::rsui::det_valid(&text).is_some() { 0xFFFF_FFFF } else { 0xFFFF_5555 };
        let shown = almacen::fit_text(draw, &text, DET_FIELD[2]);
        draw.text(&shown, [o[0] + DET_FIELD[0], o[1] + DET_FIELD[1]], color, true);
        static BLINK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if (BLINK.fetch_add(1, std::sync::atomic::Ordering::Relaxed) / 18) % 2 == 0 {
            let tw = draw.text_width(&shown);
            draw.text("_", [o[0] + DET_FIELD[0] + tw, o[1] + DET_FIELD[1]], color, true);
        }
        if let Some(key) = filter.first().and_then(|id| Identifier::parse(id).ok()).and_then(|i| host.item_key(&i)) {
            draw.item(key, [o[0] + DET_SLOT[0], o[1] + DET_SLOT[1]], 16.0);
        }
        return;
    }
    for k in 0..P_FILTER_N {
        let x = P_FILTER[0] + k as f32 * 18.0;
        if let Some(id) = filter.get(k)
            && let Some(key) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i))
        {
            draw.item(key, [o[0] + x, o[1] + P_FILTER[1]], 16.0);
        }
    }
}

/// Where the mouse is over a port's screen (for the Detector's buttons' highlight).
static PORT_MOUSE: std::sync::Mutex<[f32; 2]> = std::sync::Mutex::new([-1.0, -1.0]);

fn port_click(block: &str, data: &[i32], at: [f32; 2], right: bool, target: u8) -> Option<i32> {
    use crate::rscfg::with_right;
    let kind = port_kind(block);
    if kind == Some(K_INTERFACE) {
        for k in 0..IF_N {
            if inside([8.0 + 18.0 * k as f32, IF_CFG_Y, 16.0, 16.0], at) {
                // 2.6.6: RS 3.5's Resource amount screen for a configured slot (a right click:
                // the client can't tell whether the hand is empty).
                if right
                    && let Some((id, n)) = almacen::client_touch().get(k).and_then(|e| e.split_once('*')).map(|(i, n)| (i.to_string(), n.parse::<i32>().unwrap_or(1)))
                    && !id.is_empty()
                {
                    crate::rsui::open_amount(MENU_INTERFACE, k, &id, n);
                    return None;
                }
                return Some(B_IF_CFG + k as i32);
            }
        }
        return None;
    }
    let at = [at[0] - SX, at[1]];
    for (i, (id, _)) in side_list(kind, data).iter().enumerate() {
        if inside(crate::rscfg::side(i), at) {
            return match *id {
                SIDE_PRIO => {
                    // RS 3.5: the priority button opens the Priority screen (CTRL: insert only,
                    // ALT: extract only).
                    let ext = data.get(P_PRIO_EXT).copied().unwrap_or_else(|| get(data, P_PRIO));
                    let v = if target == 2 { ext } else { get(data, P_PRIO) };
                    crate::rsui::open_priority(MENU_PORT, target, v);
                    None
                }
                almacen::B_FILTER_EXACT | almacen::B_FILTER_MODE => Some(*id),
                id => Some(with_right(id, right)),
            };
        }
    }
    if kind == Some(K_DETECTOR) {
        for (i, n) in DET_STEPS.iter().enumerate() {
            if inside(det_inc_rect(true, i), at) {
                crate::rsui::det_step(*n);
                return None;
            }
            if inside(det_inc_rect(false, i), at) {
                crate::rsui::det_step(-*n);
                return None;
            }
        }
    }
    if inside(filter_rect(kind), at) {
        return Some(almacen::B_FILTER);
    }
    None
}

fn port_tooltip(block: &str, data: &[i32], at: [f32; 2]) -> Vec<String> {
    let kind = port_kind(block);
    if kind == Some(K_INTERFACE) {
        // 2.6.6: a configured slot says how to open RS 3.5's Resource amount screen.
        for k in 0..IF_N {
            if inside([8.0 + 18.0 * k as f32, IF_CFG_Y, 16.0, 16.0], at)
                && let Some((_, n)) = almacen::client_touch().get(k).and_then(|e| e.split_once('*')).map(|(i, n)| (i.to_string(), n.to_string()))
            {
                return vec![tr!("rsh.amount", n), format!("§8{}", tr!("rsh.right_click_configure_amount"))];
            }
        }
        return Vec::new();
    }
    if let Ok(mut m) = PORT_MOUSE.lock() {
        *m = at;
    }
    let at = [at[0] - SX, at[1]];
    if inside(filter_rect(kind), at) {
        let mut v: Vec<String> = vec![tr!("rsh.filter_up_to_9").into()];
        v.extend(almacen::client_filter().iter().map(|f| format!("§7· {f}")));
        v.push(
            match kind {
                Some(K_EXPORT) => tr!("rsh.exports_only_these_items"),
                Some(K_CONSTRUCTOR) => tr!("rsh.places_the_first_one_that_is_a_block"),
                Some(K_DESTRUCTOR) => tr!("rsh.empty_breaks_any_block"),
                Some(K_DETECTOR) => tr!("rsh.counts_these_items_empty_all"),
                _ => tr!("rsh.empty_imports_everything"),
            }
            .into(),
        );
        v.push(tr!("rsh.click_with_an_item_add_remove_empty_clea").into());
        return v;
    }
    for (i, (id, _)) in side_list(kind, data).iter().enumerate() {
        if inside(crate::rscfg::side(i), at) {
            let m2 = get(data, P_MODE2);
            let f = get(data, P_FLAGS);
            return match *id {
                crate::rscfg::B_RS => {
                    let mut v = crate::rscfg::redstone_tip(get(data, P_RS));
                    if f & 16 != 0 {
                        v.push(format!("§c{}", tr!("rsh.turned_off_by_redstone")));
                    }
                    v
                }
                almacen::B_FILTER_MODE => crate::rscfg::filter_mode_tip(f & 1 != 0),
                almacen::B_FILTER_EXACT => vec![tr!("rsh.filter_components").into(), crate::rscfg::exact_line(f & 32 != 0)],
                crate::rscfg::B_ACCESS => crate::rscfg::access_tip(get(data, P_ACCESS)),
                crate::rscfg::B_VOID => crate::rscfg::void_tip(get(data, P_VOID) != 0),
                SIDE_PRIO => {
                    let ext = data.get(P_PRIO_EXT).copied().unwrap_or_else(|| get(data, P_PRIO));
                    crate::rscfg::prio_side_tip(get(data, P_PRIO), ext, PRIO_HELD.load(std::sync::atomic::Ordering::Relaxed))
                }
                crate::rscfg::B_SCHED => vec![
                    tr!("rsh.distribution_mode").into(),
                    format!("§7{}", match m2 { 1 => tr!("rsh.round_robin_the_next_one_each_time"), 2 => tr!("rsh.random"), _ => tr!("rsh.default_the_first_one_that_can") }),
                ],
                crate::rscfg::B_DROP => vec![tr!("rsh.drop_items").into(), format!("§7{}", if m2 != 0 { tr!("rsh.yes_drops_the_item_in_front") } else { tr!("rsh.no_places_the_block") })],
                crate::rscfg::B_PICKUP => vec![tr!("rsh.pick_up_items").into(), format!("§7{}", if m2 != 0 { tr!("rsh.yes_stores_items_dropped_in_front") } else { tr!("rsh.no_3") })],
                crate::rscfg::B_DET_MODE => vec![
                    tr!("rsh.detector_mode").into(),
                    format!(
                        "§7{}",
                        match get(data, P_MODE2) {
                            crate::rscfg::DET_UNDER => tr!("rsh.signal_if_there_is_less_than_the_amount"),
                            crate::rscfg::DET_EQUAL => tr!("rsh.signal_if_there_is_exactly_the_amount"),
                            _ => tr!("rsh.signal_if_there_is_more_than_the_amount"),
                        }
                    ),
                ],
                _ => Vec::new(),
            };
        }
    }
    if kind == Some(K_DETECTOR) && inside([DET_FIELD[0] - 2.0, DET_FIELD[1] - 2.0, DET_FIELD[2] + 6.0, DET_FIELD[3] + 4.0], at) {
        return vec![tr!("rsh.amount", det_amount_of(data)), tr!("rsh.gives_a_redstone_signal_of_15_on_all_sid").into()];
    }
    if has_upgrades(kind) && inside([P_UP[0] - 1.0, P_UP[1] - 1.0, 18.0, 18.0 * PORT_UPGRADE_SLOTS as f32], at) {
        let u = PortUps::unpack(get(data, P_SPEED));
        let mut v = vec![
            tr!("rsh.upgrades_4_slots").into(),
            tr!("rsh.speed_up_to_4", u.speed),
            tr!("rsh.stack", if u.stack { tr!("rsh.yes_x4_items") } else { tr!("rsh.no") }),
        ];
        if kind == Some(K_DESTRUCTOR) {
            v.push(tr!("rsh.fortune", u.fortune));
            v.push(tr!("rsh.silk_touch", if u.silk { tr!("rsh.yes") } else { tr!("rsh.no") }));
        }
        return v;
    }
    // The port's status (RS shows none on the screen): on the title.
    if inside([7.0, 5.0, 162.0, 11.0], at) {
        let [l1, l2] = status_lines(block, data);
        let mut v = vec![l1, l2];
        if get(data, P_FLAGS) & 2 == 0 && kind != Some(K_EXTERNAL) && kind != Some(K_DETECTOR) {
            v.push(format!("§c{}", tr!("rsh.no_energy_2")));
        }
        return v;
    }
    Vec::new()
}

/// 2.6.5: which priority a click on the priority button would change (for its tooltip).
pub static PRIO_HELD: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn our_screen(screen: &ScreenView<'_>) -> bool {
    screen.menu == Some(MENU_PORT) || screen.menu == Some(MENU_INTERFACE)
}

// ------------------------------------------------------------------------ terminal

pub(crate) const LINK_KEY: &str = "ayudantes_panel";
pub(crate) const DIM_KEY: &str = "ayudantes_dim";

fn custom_data(stack: &ItemStack) -> Option<Compound> {
    match stack.components()?.as_nbt().get(&"minecraft:custom_data".into())? {
        Tag::Compound(c) => Some(c.clone()),
        _ => None,
    }
}

/// The network block a terminal is linked to: (dimension, position). Before 1.16 it was
/// always a panel; any block of the network works now.
pub fn link_of(stack: &ItemStack) -> Option<(String, [i32; 3])> {
    let data = custom_data(stack)?;
    let pos = match data.get(&LINK_KEY.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => return None,
    };
    let dim = match data.get(&DIM_KEY.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    Some((dim, pos))
}

pub(crate) fn with_link(stack: &ItemStack, dim: &str, pos: [i32; 3]) -> Option<ItemStack> {
    let mut data = custom_data(stack).unwrap_or_default();
    data.insert(LINK_KEY.into(), Tag::IntArray(pos.to_vec()));
    data.insert(DIM_KEY.into(), Tag::String(dim.into()));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut s = stack.clone();
    s.apply_components(&patch).ok()?;
    Some(s)
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, crate::lang::text_of(&line));
}

pub(crate) fn sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    player.entity().is_shift_key_down(host).unwrap_or(false) || player.entity().is_crouching(host).unwrap_or(false)
}

/// 1.16.0: the panel the terminal opens: the linked block when it is a panel, else the
/// network's first storage panel (then its first crafting panel) that is ticking.
fn panel_to_open(host: &dyn Host, level: LevelRef, net: &rsnet::Net, linked: [i32; 3], dim: &str, time: i64) -> Option<(Key, almacen::PanelInfo)> {
    if net.shape.panels.contains(&linked)
        && let Some(x) = almacen::panel_at(dim, linked, time)
    {
        return Some(x);
    }
    let live: Vec<(Key, almacen::PanelInfo)> = net.shape.panels.iter().filter_map(|p| almacen::panel_at(dim, *p, time)).collect();
    let storage = live
        .iter()
        .find(|(k, _)| level.block(host, k.1).map(|b| b.id(host)).is_some_and(|id| !almacen::is_crafting(&id)))
        .cloned();
    storage.or_else(|| live.into_iter().next())
}

pub struct Terminal;

#[mod_api::horizon_part]
impl ItemPart for Terminal {
    /// Shift + right click on any block of a network links the terminal to that network.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let player = host.player(event.player)?;
        if !sneaking(&*host, player) {
            return None;
        }
        let level = player.level(&*host)?;
        let id = level.block(&*host, event.pos)?.id(&*host);
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let p = event.pos;
        if rsnet::node_of(&id).is_some() {
            let new = with_link(event.stack, &dim, p)?;
            let slot = match event.hand {
                Hand::Off => 40,
                _ => player.selected_slot(&*host)? as u32,
            };
            if player.set_inventory_slot(host, slot, Some(new)).is_ok() {
                let _ = p;
            }
            return Some(InteractionResult::SuccessServer);
        }
        None
    }

    /// Right click: opens a panel of the linked network, near one of its transmitters.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let player = host.player(event.player)?;
        if sneaking(&*host, player) {
            return None;
        }
        open_terminal(host, event.player, event.stack)
    }
}

/// 1.46.0: opens the panel a Panel inalámbrico is linked to (its right click, and the
/// «Abrir Panel inalámbrico» key from the inventory).
pub fn open_terminal(host: &mut dyn ServerHost, who: u128, stack: &ItemStack) -> Option<InteractionResult> {
    {
        let player = host.player(who)?;
        let Some((dim, pos)) = link_of(stack) else {
            say(host, player, trs!("rsh.not_linked_shift_right_click_a_network_b"));
            return Some(InteractionResult::SuccessServer);
        };
        let pdim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_default();
        if !dim.is_empty() && !pdim.is_empty() && !almacen::same_dim(&dim, &pdim) {
            say(host, player, trs!("rsh.the_network_is_in_another_dimension"));
            return Some(InteractionResult::SuccessServer);
        }
        let level = player.level(&*host)?;
        let time = level.game_time(&*host).unwrap_or(0);
        let d = if pdim.is_empty() { dim.clone() } else { pdim.clone() };
        let net = rsnet::network(&*host, level, &d, pos, time);
        if net.shape.members.is_empty() {
            say(host, player, trs!("rsh.the_linked_block_is_no_longer_part_of_a"));
            return Some(InteractionResult::SuccessServer);
        }
        if let Some(why) = rsnet::problem(&net, time) {
            say(host, player, &trs!("rsh.the_network_is_not_working_2", why));
            return Some(InteractionResult::SuccessServer);
        }
        // 1.46.0: RS 2's «Abrir» permission.
        if !crate::rs2::permitted(host, level, &net, who, crate::rs2::PERM_OPEN) {
            say(host, player, crate::rs2::no_permission(crate::rs2::PERM_OPEN));
            return Some(InteractionResult::SuccessServer);
        }
        // RS 2: the grid opens even out of reach; it is then inactive and empty until a
        // Transmisor inalámbrico covers the player (checked live by the panel's replies).
        let Some((key, _info)) = panel_to_open(&*host, level, &net, pos, &d, time) else {
            say(host, player, trs!("rsh.the_network_has_no_grid"));
            return Some(InteractionResult::SuccessServer);
        };
        // 2.6.0: RS 2's battery: opening costs 5 FE (with the option on).
        if !crate::bateria::spend(host, who, &[TERMINAL], &[crate::rs2::CREATIVE_TERMINAL], crate::bateria::COST_OPEN) {
            return Some(InteractionResult::SuccessServer);
        }
        let me = player.entity().position(&*host).unwrap_or([0.0; 3]);
        let reach = crate::rs2::nearest_transmitter_covering(&*host, level, &net, me).is_some();
        with(&almacen::WIRELESS, |m| {
            m.insert(who, key.1);
        });
        with(&almacen::OUT_OF_REACH, |s| {
            if reach {
                s.remove(&who);
            } else {
                s.insert(who);
            }
        });
        almacen::queue_open(who, key);
        Some(InteractionResult::SuccessServer)
    }
}

/// Tooltip lines of the network items and blocks.
pub fn tooltip(stack: &ItemStack, id: &str) -> Vec<String> {
    let id = crate::rsnet::canon(id);
    match id {
        TERMINAL => {
            let mut v = match link_of(stack) {
                Some((_, p)) => vec![tr!("rsh.linked_to_the_network_at", p[0], p[1], p[2])],
                None => vec![tr!("rsh.not_linked").into()],
            };
            v.push(tr!("rsh.right_click_opens_a_grid_of_the_network").into());
            v.push(tr!("rsh.within_blocks_of_a_wireless_transmitter", rsnet::TRANSMITTER_RANGE as i64));
            v.push(tr!("rsh.shift_right_click_a_network_block_link").into());
            v
        }
        IMPORTER => vec![
            tr!("rsh.puts_into_its_network_s_disks_what_is").into(),
            tr!("rsh.in_the_inventory_behind_it_filter_of_up").into(),
            tr!("rsh.16_items_0_5_s_16_per_speed_upgrade_x4_w", COST_PER_16),
            tr!("rsh.join_it_with_cable_2").into(),
        ],
        EXPORTER => vec![
            tr!("rsh.takes_the_filtered_items_out_of_its").into(),
            tr!("rsh.network_s_disks_into_the_inventory_behin").into(),
            tr!("rsh.16_items_0_5_s_16_per_speed_upgrade_x4_w", COST_PER_16),
            tr!("rsh.join_it_with_cable_2").into(),
        ],
        INTERFACE => vec![
            tr!("rsh.importer_and_exporter_in_one_on_the").into(),
            tr!("rsh.inventory_behind_it_keeps_a_stack_of_eac").into(),
            tr!("rsh.filtered_item_and_puts_the_rest_in_the_d").into(),
            tr!("rsh.join_it_with_cable").into(),
        ],
        CONSTRUCTOR => vec![
            tr!("rsh.places_in_front_of_its_face_the_first_bl").into(),
            tr!("rsh.of_the_filter_taken_from_the_network_s_d").into(),
            tr!("rsh.1_block_s_2_s_with_speed_upgrade_each", COST_BLOCK),
        ],
        DESTRUCTOR => vec![
            tr!("rsh.breaks_the_block_in_front_of_its_face_an").into(),
            tr!("rsh.its_drops_in_the_network_s_disks").into(),
            tr!("rsh.filter_only_those_blocks_or_all_but_them").into(),
            tr!("rsh.upgrades_fortune_i_iii_or_silk_touch").into(),
            tr!("rsh.1_block_s_2_s_with_speed_upgrade_each", COST_BLOCK),
        ],
        DETECTOR => vec![
            tr!("rsh.redstone_signal_when_the_network_has_at").into(),
            tr!("rsh.least_or_less_than_an_amount_of_the").into(),
            tr!("rsh.filtered_items").into(),
        ],
        rsnet::NET_CABLE => vec![
            tr!("rsh.joins_the_blocks_of_the_storage_network").into(),
            tr!("rsh.controller_disk_drives_grids_autocrafter").into(),
            tr!("rsh.the_controller_provides_the_energy").into(),
        ],
        rsnet::TRANSMITTER => vec![
            tr!("rsh.gives_range_to_the_wireless_grid").into(),
            tr!("rsh.blocks_around_it", rsnet::TRANSMITTER_RANGE as i64),
            tr!("rsh.range_upgrades_4_slots_each").into(),
            tr!("rsh.join_it_to_the_network_with_cable").into(),
        ],
        almacen::CRAFT_BLOCK => vec![
            tr!("rsh.grid_with_a_3x3_crafting_table").into(),
            tr!("rsh.that_refills_from_the_disks_and_encode").into(),
            tr!("rsh.to_write_recipes_onto_patterns").into(),
            tr!("rsh.range_upgrades_are_in_the_wireless").into(),
            tr!("rsh.energy_from_the_controller").into(),
        ],
        _ => Vec::new(),
    }
}

#[cfg_attr(not(test), allow(dead_code))]
/// Whether the Detector gives its signal: at least `amount` (or, as a black list, less than).
pub fn detector_on(count: u64, amount: u32, less: bool) -> bool {
    if less { count < amount as u64 } else { count >= amount as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_numbers() {
        assert_eq!(port_kind(IMPORTER), Some(K_IMPORT));
        assert_eq!(port_kind(EXPORTER), Some(K_EXPORT));
        assert_eq!(port_kind(INTERFACE), Some(K_INTERFACE));
        assert_eq!(port_kind(CONSTRUCTOR), Some(K_CONSTRUCTOR));
        assert_eq!(port_kind(DESTRUCTOR), Some(K_DESTRUCTOR));
        assert_eq!(port_kind(DETECTOR), Some(K_DETECTOR));
        assert_eq!(port_kind("refined_storage_horizon:panel_almacen_1"), None);
        for n in port_names() {
            assert!(port_kind(&format!("refined_storage_horizon:{n}")).is_some(), "{n}");
        }
        assert_eq!(items_per_move(0), 32);
        assert_eq!(items_per_move(4), 160);
        assert_eq!(items_per_move(9), 160);
        let mut u = PortUps::default();
        u.add(UP_SPEED, 3);
        u.add(UP_SPEED, 3);
        u.add(UP_STACK, 1);
        u.add(UP_FORTUNE[1], 1);
        u.add(UP_FORTUNE[0], 1);
        assert_eq!(u, PortUps { speed: 4, stack: true, fortune: 2, silk: false, regulator: false, autocraft: false });
        assert_eq!(PortUps::unpack(u.pack()), u);
        u.add(UP_SILK, 1);
        assert_eq!(PortUps::unpack(u.pack()), u);
        assert_eq!(cost_of(1), 6);
        assert_eq!(cost_of(16), 6);
        assert_eq!(cost_of(17), 12);
        assert!(almacen::is_network_block(IMPORTER));
        assert!(almacen::is_network_block(DETECTOR));
        assert!(almacen::is_network_block(rsnet::NET_CABLE));
        assert!(almacen::is_network_block("refined_storage_horizon:panel_crafteo"));
        assert!(!almacen::is_network_block("minecraft:chest"));
    }

    #[test]
    fn targets_behind_then_front() {
        // Facing north (front to -z): behind is +z.
        assert_eq!(port_targets([0, 64, 0], "north"), vec![[0, 64, 1], [0, 64, -1]]);
        assert_eq!(port_targets([0, 64, 0], "east"), vec![[-1, 64, 0], [1, 64, 0]]);
        assert!(port_targets([0, 64, 0], "").is_empty());
        assert_eq!(front_of([0, 64, 0], "north"), Some([0, 64, -1]));
        assert_eq!(front_of([0, 64, 0], "?"), None);
    }

    #[test]
    fn detector_rules() {
        assert_eq!(detector_amount(-3), 1);
        assert_eq!(detector_amount(4), 64);
        assert_eq!(detector_amount(99), 65536);
        assert!(detector_on(64, 64, false));
        assert!(!detector_on(63, 64, false));
        assert!(detector_on(63, 64, true));
        assert!(!detector_on(64, 64, true));
    }

    #[test]
    fn destructor_never_breaks_the_network_or_bedrock() {
        assert!(unbreakable("minecraft:bedrock"));
        assert!(unbreakable("minecraft:air"));
        assert!(unbreakable(rsnet::NET_CABLE));
        assert!(unbreakable("refined_storage_horizon:drive_almacen"));
        assert!(!unbreakable("minecraft:cobblestone"));
    }

    #[test]
    fn terminal_link_round_trip() {
        use mod_api::prelude::ItemsHost;
        use mod_api::testing::FakeHost;
        let mut host = FakeHost::new();
        let ids = [TERMINAL].map(|s| Identifier::parse(s).unwrap());
        host.registries.resolve_items(ids).unwrap();
        let key = host.item_key(&Identifier::parse(TERMINAL).unwrap()).unwrap();
        let stack = ItemStack::new(key, 1).unwrap();
        assert!(link_of(&stack).is_none());
        let linked = with_link(&stack, "minecraft:overworld", [10, 64, -3]).unwrap();
        assert_eq!(link_of(&linked), Some(("minecraft:overworld".to_string(), [10, 64, -3])));
        let again = with_link(&linked, "minecraft:the_nether", [1, 2, 3]).unwrap();
        assert_eq!(link_of(&again), Some(("minecraft:the_nether".to_string(), [1, 2, 3])));
    }

    #[test]
    fn live_panels_are_found_by_position() {
        let info = |t| almacen::PanelInfo { wireless: false, range: 0.0, sources: Vec::new(), time: t };
        with(&almacen::PANELS, |m| {
            m.insert(("minecraft:overworld".into(), [300, 64, 300]), info(1000));
        });
        // Old news: a panel that hasn't ticked for over 5 s doesn't count.
        assert!(almacen::panel_at("overworld", [300, 64, 300], 1050).is_some());
        assert!(almacen::panel_at("minecraft:overworld", [300, 64, 300], 1200).is_none());
    }
}


thread_local! {
    /// 1.35.1: the face of the target the running port touches.
    static PORT_SIDE: std::cell::Cell<Option<Direction>> = const { std::cell::Cell::new(None) };
}

/// 1.35.1: the face of `target` that looks at `port`.
pub(crate) fn face_toward(target: [i32; 3], port: [i32; 3]) -> Option<Direction> {
    Some(match [port[0] - target[0], port[1] - target[1], port[2] - target[2]] {
        [0, -1, 0] => Direction::Down,
        [0, 1, 0] => Direction::Up,
        [0, 0, -1] => Direction::North,
        [0, 0, 1] => Direction::South,
        [-1, 0, 0] => Direction::West,
        [1, 0, 0] => Direction::East,
        _ => return None,
    })
}

/// 1.35.1: the target's inventory as seen from the port's side (a furnace: input by the top,
/// fuel by the sides, result by the bottom); the whole inventory when the block has no sides.
fn target_cap(host: &mut dyn ServerHost, level: LevelRef, target: [i32; 3]) -> Option<Capability<dyn ResourceHandler<ItemResource>>> {
    let side = PORT_SIDE.with(|c| c.get());
    if side.is_some()
        && let Some(cap) = level.capability(host, &ITEMS, target, side)
    {
        return Some(cap);
    }
    level.capability(host, &ITEMS, target, None)
}


/// 1.38.0: the cable arms of an Importador or Exportador (`north`..`down`), toward each
/// network block beside it, never on its head's side (opposite `facing`).
fn update_arms(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], head_at_facing: bool) {
    let facing = level.block_property(&*host, pos, "facing").unwrap_or_default();
    let head = if head_at_facing { rsnet::facing_static(&facing) } else { rsnet::opposite(&facing) };
    const DIRS: [(&str, [i32; 3]); 6] = [
        ("north", [0, 0, -1]),
        ("south", [0, 0, 1]),
        ("east", [1, 0, 0]),
        ("west", [-1, 0, 0]),
        ("up", [0, 1, 0]),
        ("down", [0, -1, 0]),
    ];
    for (name, d) in DIRS {
        let p = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        let joins = name != head
            && level
                .block(&*host, p)
                .map(|b| b.id(&*host))
                .is_some_and(|nid| rsnet::node_of(&nid).is_some());
        let want = if joins { "true" } else { "false" };
        if level.block_property(&*host, pos, name).is_some_and(|v| v != want) {
            host.set_block_property(pos, name, want);
        }
    }
}
