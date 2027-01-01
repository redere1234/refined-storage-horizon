//! 1.12.0: **Rejilla** (three tiers), an electric storage interface.
//!
//! - It reads every inventory within its radius (4 / 7 / 11 blocks around, 6 up and down):
//!   chests (a double chest once), barrels, shulker boxes, hoppers, crates and drawers of other
//!   mods, and only the output slots (4–8, 12–16) of the mod's helpers. Its menu shows the
//!   items of all of them added up, as a 9 × 5 grid with search, sort and scroll.
//! - Clicks on the grid act on the server: left takes a stack, right half a stack, shift sends
//!   a stack to the inventory; clicking while carrying something puts it in storage (left all,
//!   right one); shift-click on the inventory stores the stack (2.1.7). Slot 0 is a hidden
//!   input slot emptied into storage.
//! - It runs only on electricity (cables, batteries, generators of the mod's network): without
//!   it the grid says «Sin energía».
//! - Interface mode: «Importar» pulls into storage what the six adjacent inventories hold,
//!   «Exportar» keeps them stocked with the filter's items (the mod's multi-item filter).
//!   While either is on, the adjacent inventories are not part of the storage.
//!
//! The item list reaches the client by two typed payloads (`panel_pedir` / `panel_lista`):
//! while the screen is open the client asks every 10 ticks and the server answers with the
//! list its tick last built (items as SNBT plus a count). All capability work happens in the
//! panel's own tick (the level is in place there); a grid click that can't run at once in
//! `menu_button` is queued for the next tick.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use mod_api::*;

use crate::logic;

/// 2.3.0: the text of one tooltip element (an image has none).
macro_rules! tooltip_line {
    ($el:expr) => {
        match $el {
            mod_api::TooltipElement::Text(text, _) => Some(text),
            _ => None,
        }
    };
}

pub const PREFIX: &str = "refined_storage_horizon:panel_almacen_";
pub const MENU: &str = "refined_storage_horizon:panel_almacen";
pub const BLOCK_ENTITY: &str = "panel_almacen";
/// 1.13.0: the crafting panel (1.14.0: the storage panel plus a 3×3 grid and patterns).
pub const CRAFT_BLOCK: &str = "refined_storage_horizon:panel_crafteo";
pub const MENU_CRAFT: &str = "refined_storage_horizon:panel_crafteo";
pub const CRAFT_ENTITY: &str = "panel_crafteo";

// ------------------------------------------------------------------------------ rules

/// The old tier of a `panel_almacen_N` block (1.12–1.13). Since 1.14.0 there is one panel
/// (`panel_almacen_1`); `_2` and `_3` stay registered so saved worlds keep their blocks, work
/// exactly like it, and drop it (plus the upgrades their tier was worth) when broken.
pub fn tier_of(block: &str) -> Option<u8> {
    let block = crate::rsnet::canon(block);
    block.strip_prefix(PREFIX)?.parse::<u8>().ok().filter(|t| (1..=3).contains(t))
}

/// `Some(1)` for every panel (storage, old tiers, crafting): kept for the other files' checks.
pub fn panel_tier(block: &str) -> Option<u8> {
    let block = crate::rsnet::canon(block);
    (tier_of(block).is_some() || block == CRAFT_BLOCK || block == crate::rs2::PATTERN_GRID).then_some(1)
}

pub fn is_crafting(block: &str) -> bool {
    let block = crate::rsnet::canon(block);
    block == CRAFT_BLOCK || block == crate::rs2::PATTERN_GRID
}

/// 1.39.0: the Panel de patrones (its own screen, as in RS 2); the Rejilla de Fabricación has no
/// pattern slots.
pub fn is_pattern_grid(block: &str) -> bool {
    crate::rsnet::canon(block) == crate::rs2::PATTERN_GRID
}

pub fn proc_mode(nbt: &Compound) -> bool {
    read_int(nbt, "modo_proc") == PM_PROC
}

/// 2.6.0: RS 2's four pattern types of the Panel de patrones (`modo_proc`, which was 0 / 1).
pub const PM_CRAFT: i32 = 0;
pub const PM_PROC: i32 = 1;
pub const PM_STONE: i32 = 2;
pub const PM_SMITH: i32 = 3;

pub fn pat_mode(nbt: &Compound) -> i32 {
    match read_int(nbt, "modo_proc") {
        m @ (PM_PROC | PM_STONE | PM_SMITH) => m,
        _ => PM_CRAFT,
    }
}

/// 2.6.0: the stonecutter's input (matrix cell 4, the middle of the left column, where RS 2's
/// stonecutter sprite has its slot) and the smithing table's template, base and addition (the
/// middle row, where RS 2's smithing sprite has its three slots).
pub const STONE_IN: usize = 4;
pub const SMITH_IN: [usize; 3] = [4, 5, 6];

/// The matrix slots a pattern type uses; the others are emptied while it is chosen.
pub fn mode_uses(mode: i32, slot: usize) -> bool {
    match mode {
        PM_STONE => slot == STONE_IN,
        PM_SMITH => SMITH_IN.contains(&slot),
        _ => true,
    }
}

/// What the client gets in place of the crafting result in stonecutter mode: the mark, the
/// chosen result's index (-1 none), then each result.
pub const STONE_MARK: char = '\u{3}';

fn stone_input(items: &[Option<ItemStack>]) -> Option<ItemStack> {
    items.get(STONE_IN).cloned().flatten().filter(|s| s.count() > 0).and_then(|s| keep_count(s, 1))
}

/// The chosen stonecutter result: its index, kept with the input it was chosen for (another
/// input forgets it, as RS 2 does).
fn stone_selected(host: &dyn Host, nbt: &Compound, items: &[Option<ItemStack>]) -> (i32, Vec<ItemStack>) {
    let Some(input) = stone_input(items) else { return (-1, Vec::new()) };
    let options = crate::autocraft::stonecutter_options(host, &input);
    let for_key = match nbt.get(&"corte_entrada".into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    let sel = read_int(nbt, "corte_sel");
    let ok = stack_key(host, &input).is_some_and(|k| k == for_key) && sel >= 0 && (sel as usize) < options.len();
    (if ok { sel } else { -1 }, options)
}

fn stone_listing(host: &dyn Host, nbt: &Compound, items: &[Option<ItemStack>]) -> String {
    let (sel, options) = stone_selected(host, nbt, items);
    let mut out = String::new();
    out.push(STONE_MARK);
    out.push_str(&sel.to_string());
    for st in options.iter().take(256) {
        out.push(PROC_SEP);
        if let Some(c) = st.to_nbt(host) {
            snbt_compound(&c, &mut out);
        }
    }
    out
}

/// 2.6.0: what the smithing table makes from the template, base and addition cells.
pub(crate) fn smith_match(host: &dyn Host, level: LevelRef, items: &[Option<ItemStack>]) -> Option<RecipeMatch> {
    let cells: Vec<Option<ItemStack>> = (0..9).map(|k| items.get(MATRIX.start + k).cloned().flatten()).collect();
    let input = crate::autocraft::smithing_input(&cells);
    if let RecipeInput::Smithing { base: None, .. } = &input {
        return None;
    }
    let id = Identifier::parse("minecraft:smithing").ok()?;
    let m = level.recipe_for(host, &id, &input).ok().flatten()?;
    (m.output.count() > 0).then_some(m)
}

/// The panel's result line for the client, by pattern type.
fn grid_output(host: &dyn Host, level: LevelRef, block: &str, nbt: &Compound, items: &[Option<ItemStack>]) -> String {
    if !is_crafting(block) {
        return String::new();
    }
    match if is_pattern_grid(block) { pat_mode(nbt) } else { PM_CRAFT } {
        PM_PROC => proc_listing(host, nbt),
        PM_STONE => stone_listing(host, nbt, items),
        PM_SMITH => {
            let Some(m) = smith_match(host, level, items) else { return String::new() };
            let Some(c) = m.output.to_nbt(host) else { return String::new() };
            let mut out = String::new();
            snbt_compound(&c, &mut out);
            out
        }
        _ => output_snbt(host, level, items),
    }
}

/// The 9 outputs of a processing pattern being written (ghost cells, as RS 2).
pub fn proc_outputs(host: &dyn Host, nbt: &Compound) -> Vec<Option<ItemStack>> {
    (0..9)
        .map(|i| match nbt.get(&format!("proc_salida_{i}").as_str().into()) {
            Some(Tag::Compound(c)) => ItemStack::from_nbt(host, c),
            _ => None,
        })
        .collect()
}

/// What the client gets in place of the crafting result while in processing mode.
pub const PROC_MARK: char = '\u{2}';
pub const PROC_SEP: char = '\u{1}';

fn proc_listing(host: &dyn Host, nbt: &Compound) -> String {
    let mut out = String::new();
    out.push(PROC_MARK);
    let parts: Vec<String> = proc_outputs(host, nbt)
        .iter()
        .map(|o| {
            let mut t = String::new();
            if let Some(c) = o.as_ref().and_then(|st| st.to_nbt(host)) {
                snbt_compound(&c, &mut t);
            }
            t
        })
        .collect();
    out.push_str(&parts.join(&PROC_SEP.to_string()));
    out
}

/// Blocks of the storage network that are never storage nor an inventory to import from:
/// the panels, the importer and exporter, the autocrafter.
pub fn is_network_block(block: &str) -> bool {
    let block = crate::rsnet::canon(block);
    // 1.16.0: every block of the cable network (and the network cable itself).
    crate::rsnet::node_of(block).is_some()
        || panel_tier(block).is_some()
        || crate::red::port_kind(block).is_some()
        || block == crate::autocraft::BLOCK
        // 1.15.4: the 1.15 blocks are part of the network, never inventories to empty.
        || block == DRIVE_BLOCK
        || block == crate::autocraft::MONITOR
        || block == crate::autocraft::CONTROLLER
}

pub fn block_names() -> Vec<String> {
    vec!["panel_almacen_1".to_string()]
}

/// How far up and down it looks.
#[allow(dead_code)]
pub const VERTICAL: i32 = 6;

/// What a Grid can do. RS 2 has no upgrades on the grid: it shows everything and crafts at
/// full speed. Kept as a unit struct for signature compatibility; its menu data slots are
/// unused (RS 2 panels do not store range upgrades).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelUps;

impl PanelUps {
    /// Item types listed: everything the network holds (RS 2 has no limit).
    pub fn max_types(self) -> usize {
        100_000
    }

    /// Player moves per tick.
    pub fn ops_per_tick(self) -> u32 {
        16
    }

    /// Import / export moves every half second.
    pub fn auto_moves(self) -> u32 {
        self.ops_per_tick()
    }

    /// An energy cost (no efficiency upgrades in RS 2).
    pub fn cost(self, base: u32) -> u32 {
        base
    }

    /// Energy every second just being on.
    pub fn idle_cost(self) -> u32 {
        2
    }

    /// Autocrafts every half second.
    pub fn crafts_per_cycle(self) -> u32 {
        4
    }

    /// How deep a crafting request may go into sub-recipes.
    pub fn craft_depth(self) -> u32 {
        crate::autocraft::MAX_DEPTH
    }

    /// Requested quantity multiplier from a single click.
    pub fn batch_mult(self) -> u64 {
        1
    }

    /// No priority upgrade in RS 2.
    pub fn has_priority(self) -> bool {
        false
    }

    /// Two unused menu data slots.
    pub fn pack(self) -> [i32; 2] {
        [0, 0]
    }

    pub fn unpack(_a: i32, _b: i32) -> Self {
        PanelUps
    }
}


/// Base electricity costs (before efficiency).
pub const COST_PLAYER: u32 = 10;
pub const COST_AUTO: u32 = 6;
/// Most inventories one panel reads.
#[allow(dead_code)]
pub const MAX_SOURCES: usize = 256;

/// 2.1.4: the panels' input slot is hidden, as RS 2's grids have none on screen: a click with
/// an item on the grid drops it here and the next tick stores it in the network. No hopper
/// reaches it (RS 2's grids take nothing from hoppers). 2.1.7: a shift-click from the
/// inventory never reaches it (the server's menu has no hidden slot): `menu_quick_move` stores
/// the stack in the network itself.
pub const SLOT_INPUT: usize = 0;
/// The storage panel: the hidden input and, on the Rejilla portátil only, its disc (RS 2's
/// grids have no upgrade slots). On the other panels slot 1 is hidden and stored like slot 0.
pub const SLOTS: usize = 2;
/// The crafting panel's 3 × 3 matrix: slots 1 to 9 (slot 0 is the hidden input).
pub const MATRIX: std::ops::Range<usize> = 1..10;
pub const SLOT_BLANK: usize = 10;
pub const SLOT_ENCODED: usize = 11;
pub const CRAFT_SLOTS: usize = 12;

/// No face reaches the panel (RS 2: no hoppers into a grid).
pub fn container() -> ModContainer {
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: vec![],
        outputs: vec![],
        menu: Some(MENU.into()), ..Default::default() }
}

/// The crafting panel: the hidden input, the matrix and the patterns (only by hand).
pub fn container_craft() -> ModContainer {
    ModContainer {
        slots: CRAFT_SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: vec![],
        outputs: vec![],
        menu: Some(MENU_CRAFT.into()), ..Default::default() }
}

// Menu data slots (1.14.0: no stored energy; the network's instead).
/// Electricity stored in the generators / batteries the panel reaches, in thousands.
pub const D_NET_K: usize = 0;
/// Its cost every second.
pub const D_IDLE: usize = 1;
pub const D_UPS_A: usize = 2;
pub const D_RADIUS: usize = 3;
pub const D_SOURCES: usize = 4;
/// bit 0 import, 1 export, 2 filter is a blacklist, 3 has power, 4 list truncated.
pub const D_FLAGS: usize = 6;
pub const D_UPS_B: usize = 9;
pub const DATA_SLOTS: usize = 12;

pub const F_IMPORT: i32 = 1;
pub const F_EXPORT: i32 = 2;
pub const F_EXCEPT: i32 = 4;
pub const F_POWER: i32 = 8;
pub const F_TRUNC: i32 = 16;
/// 1.39.0: the Panel de patrones is in processing mode.
pub const F_PROC: i32 = 32;
/// 2.3.1: the filter compares components (exact mode).
pub const F_EXACT: i32 = 1 << 12;
/// 2.6.0: RS 2's redstone mode of the grid (two bits) and whether it keeps the grid off now.
pub const F_RS_SHIFT: i32 = 6;
pub const F_RS_OFF: i32 = 1 << 8;
/// 2.6.0: the Panel de patrones in stonecutter / smithing table mode.
pub const F_STONE: i32 = 1 << 9;
pub const F_SMITH: i32 = 1 << 10;

// Buttons.
pub const B_IMPORT: i32 = 1;
pub const B_EXPORT: i32 = 2;
pub const B_FILTER: i32 = 3;
pub const B_FILTER_MODE: i32 = 4;
/// 2.3.1: right click on the filter mode button: exact / fuzzy (RS 2's fuzzy mode).
pub const B_FILTER_EXACT: i32 = 940;
/// 1.13.0: open the menu again (a new grid size), craft one / the most, clear the matrix.
pub const B_REOPEN: i32 = 5;
pub const B_CRAFT: i32 = 6;
pub const B_CRAFT_MAX: i32 = 7;
pub const B_CLEAR: i32 = 8;
/// 1.14.0: encode the matrix's recipe into the blank pattern.
pub const B_ENCODE: i32 = 9;
/// 1.39.0: the Panel de patrones' mode button (crafting / processing), and its 9 output cells
/// (set from the cursor, cleared with the empty hand or a right click).
pub const B_MODE: i32 = 10;
pub const B_PROC_SET: i32 = 11;
pub const B_PROC_CLR: i32 = 21;
/// 2.6.0: RS 2's pattern type buttons (crafting, processing, stonecutter, smithing table), and
/// a stonecutter result chosen by its index.
pub const B_PMODE: i32 = 1200;
pub const B_STONE_SEL: i32 = 1300;
pub const STONE_MAX: i32 = 256;
/// 1.14.0: a crafting request from the grid: `1<<27 | qty<<22 | version<<15 | index`.
pub const CRAFT_FLAG: i32 = 1 << 27;
pub const GRID_FLAG: i32 = 1 << 24;
pub const EMPTY_CELL: u32 = 0x7FFF;

pub const MODE_STACK: u32 = 0;
pub const MODE_HALF: u32 = 1;
pub const MODE_SHIFT: u32 = 2;

/// A grid click as a menu button id: `1<<24 | version<<17 | mode<<15 | index`.
pub fn grid_button(version: u8, mode: u32, index: u32) -> i32 {
    GRID_FLAG | ((version as i32 & 0x7F) << 17) | ((mode as i32 & 3) << 15) | (index.min(EMPTY_CELL) as i32)
}

/// (version, mode, index) of a grid button id, None for another button.
pub fn parse_grid(id: i32) -> Option<(u8, u32, u32)> {
    if id & GRID_FLAG == 0 || id >> 25 != 0 {
        return None;
    }
    Some((((id >> 17) & 0x7F) as u8, ((id >> 15) & 3) as u32, (id & 0x7FFF) as u32))
}

/// Items a crafting request asks for, by its code (left 1, right 16, shift 64).
pub fn request_qty(code: u32) -> u64 {
    match code {
        1 => 16,
        2 => 64,
        _ => 1,
    }
}


/// (version, qty code, index) of a crafting request id.
pub fn parse_craft(id: i32) -> Option<(u8, u32, u32)> {
    if id & CRAFT_FLAG == 0 || id >> 28 != 0 || id & GRID_FLAG != 0 {
        return None;
    }
    Some((((id >> 15) & 0x7F) as u8, ((id >> 22) & 3) as u32, (id & 0x7FFF) as u32))
}

/// The list's version: 7 bits of a hash of the item keys in order (counts left out, so a
/// count moving does not make a click stale).
pub fn version_of<'a>(keys: impl IntoIterator<Item = &'a str>) -> u8 {
    let mut h: u32 = 0x811C_9DC5;
    for k in keys {
        for b in k.bytes().chain(std::iter::once(0xFF)) {
            h ^= b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    ((h ^ (h >> 7) ^ (h >> 14) ^ (h >> 21)) & 0x7F) as u8
}

/// 1.37.0: a slot's count drawn at half size in the slot's bottom right corner, as
/// Refined Storage 2's grids draw it.
pub(crate) fn small_count(draw: &mut dyn DrawContext, label: &str, x: f32, y: f32) {
    if label.is_empty() {
        return;
    }
    let w = draw.text_width(label) * 0.5;
    let ops = vec![mod_api::client::hud_layout::PoseOp::Translate(x + 16.0 - w, y + 12.0), mod_api::client::hud_layout::PoseOp::Scale(0.5, 0.5)];
    let draws = [
        GuiDraw::Push(ops),
        GuiDraw::Text { text: Text::literal(label), x: 0, y: 0, color: 0xFFFF_FFFF, shadow: true },
        GuiDraw::Pop,
    ];
    if draw.gui_paint(&draws).is_err() {
        draw.text(label, [x + 17.0 - w * 2.0, y + 9.0], 0xFFFF_FFFF, true);
    }
}

/// Short counts for the grid, as RS 2: 999, 1.2K, 12K, 1.2M.
pub fn compact(n: u64) -> String {
    if n < 1000 {
        n.to_string()
    } else if n < 10_000 {
        format!("{}.{}K", n / 1000, (n % 1000) / 100)
    } else if n < 1_000_000 {
        format!("{}K", n / 1000)
    } else if n < 10_000_000 {
        format!("{}.{}M", n / 1_000_000, (n % 1_000_000) / 100_000)
    } else {
        format!("{}M", n / 1_000_000)
    }
}

/// Whether a block is storage the panel reads (and may fill, unless it is a hopper).
#[allow(dead_code)]
pub fn is_storage_block(id: &str) -> bool {
    if id.starts_with("refined_storage_horizon:") || id.contains("ender_chest") {
        return false;
    }
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    ["chest", "barrel", "shulker_box", "hopper", "crate", "drawer"].iter().any(|w| path.contains(w))
}

#[allow(dead_code)]
pub fn is_hopper(id: &str) -> bool {
    id.ends_with("hopper")
}


/// The other half of a double chest, from its `type` and `facing`.
#[allow(dead_code)]
pub fn chest_partner(pos: [i32; 3], kind: &str, facing: &str) -> Option<[i32; 3]> {
    let cw = |f: &str| match f {
        "north" => Some([1, 0, 0]),
        "east" => Some([0, 0, 1]),
        "south" => Some([-1, 0, 0]),
        "west" => Some([0, 0, -1]),
        _ => None,
    };
    let off = match kind {
        "left" => cw(facing)?,
        "right" => cw(facing).map(|o| [-o[0], 0, -o[2]])?,
        _ => return None,
    };
    Some(logic::add(pos, off))
}

/// Where 2.3.1 keeps each filter entry's stack (count 1), parallel to `filtro_gen`.
pub const FILTER_STACKS_KEY: &str = "filtro_gen_pilas";
/// 2.3.1: RS 2's fuzzy mode switch; 1 = exact (components must match). Missing = 0, the
/// behaviour before 2.3.1 (only the item counts).
pub const FILTER_EXACT_KEY: &str = "filtro_gen_exacto";

/// The filter: ids, and whether it is a blacklist.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub ids: Vec<String>,
    pub except: bool,
    /// 2.3.1: exact mode (RS 2 with fuzzy mode off). Off by default and on every save of
    /// before 2.3.1, so old filters keep doing what they did.
    pub exact: bool,
    /// 2.3.1: each entry's stack (count 1) as SNBT ("" when unknown: an entry saved before
    /// 2.3.1, which matches by item in either mode).
    pub keys: Vec<String>,
    /// The same stacks as NBT, to take the exact one out of storage.
    pub stacks: Vec<Option<Compound>>,
}

impl PartialEq for Filter {
    fn eq(&self, o: &Self) -> bool {
        self.ids == o.ids && self.except == o.except && self.exact == o.exact && self.keys == o.keys
    }
}

impl Filter {
    pub fn read(nbt: &Compound) -> Self {
        let ids: Vec<String> = match nbt.get(&crate::FILTER_KEY.into()) {
            Some(Tag::String(s)) => s.to_string_lossy().split('|').filter(|p| !p.is_empty()).map(str::to_string).collect(),
            _ => Vec::new(),
        };
        let saved: Vec<Option<Compound>> = match nbt.get(&FILTER_STACKS_KEY.into()) {
            Some(Tag::List(v)) => v.iter().map(|t| match t { Tag::Compound(c) if !c.is_empty() => Some(c.clone()), _ => None }).collect(),
            _ => Vec::new(),
        };
        // A stack only counts for the entry of its own item (a list pasted without its stacks
        // must not lend them to other entries).
        let stacks: Vec<Option<Compound>> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                saved.get(i).cloned().flatten().filter(|c| match c.get(&"id".into()) {
                    Some(Tag::String(s)) => s.to_string_lossy() == *id,
                    _ => false,
                })
            })
            .collect();
        let keys = stacks
            .iter()
            .map(|c| match c {
                Some(c) => {
                    let mut out = String::new();
                    snbt_compound(c, &mut out);
                    out
                }
                None => String::new(),
            })
            .collect();
        Filter { ids, except: read_int(nbt, "filtro_gen_modo") != 0, exact: read_int(nbt, FILTER_EXACT_KEY) != 0, keys, stacks }
    }
    /// A filter of these ids only (no stacks, fuzzy).
    #[cfg(test)]
    pub fn of_ids(ids: Vec<String>, except: bool) -> Self {
        Filter { ids, except, ..Default::default() }
    }
    /// Writes the list (ids and stacks) back; the modes are left as they are.
    pub fn write(&self, nbt: &mut Compound) {
        if self.ids.is_empty() {
            nbt.remove(&crate::FILTER_KEY.into());
            nbt.remove(&FILTER_STACKS_KEY.into());
            return;
        }
        nbt.insert(crate::FILTER_KEY.into(), Tag::String(self.ids.join("|").as_str().into()));
        let list = (0..self.ids.len()).map(|i| Tag::Compound(self.stacks.get(i).cloned().flatten().unwrap_or_default())).collect();
        nbt.insert(FILTER_STACKS_KEY.into(), Tag::List(list));
    }
    /// A carried stack adds itself or, when it is already there, takes itself out (at most 9,
    /// as Refined Storage). An entry of before 2.3.1 (no stack) is the same as any stack of
    /// its item.
    pub fn toggle(&mut self, host: &dyn Host, stack: &ItemStack) {
        let id = stack.item().id(host);
        let nbt = keep_count(stack.clone(), 1).and_then(|one| one.to_nbt(host));
        let key = nbt.as_ref().map(|c| {
            let mut out = String::new();
            snbt_compound(c, &mut out);
            out
        });
        self.stacks.resize(self.ids.len(), None);
        self.keys.resize(self.ids.len(), String::new());
        let at = key
            .as_ref()
            .and_then(|k| self.keys.iter().position(|x| x == k))
            .or_else(|| (0..self.ids.len()).find(|&i| self.ids[i] == id && self.keys[i].is_empty()));
        if let Some(p) = at {
            self.ids.remove(p);
            self.keys.remove(p);
            self.stacks.remove(p);
            return;
        }
        if self.ids.len() >= 9 {
            self.ids.remove(0);
            self.keys.remove(0);
            self.stacks.remove(0);
        }
        self.ids.push(id);
        self.keys.push(key.unwrap_or_default());
        self.stacks.push(nbt);
    }
    /// Only entry `i`, with its stack and the modes.
    pub fn only(&self, i: usize) -> Self {
        Filter {
            ids: vec![self.ids[i].clone()],
            except: false,
            exact: self.exact,
            keys: vec![self.keys.get(i).cloned().unwrap_or_default()],
            stacks: vec![self.stacks.get(i).cloned().flatten()],
        }
    }
    pub fn clear(&mut self) {
        self.ids.clear();
        self.keys.clear();
        self.stacks.clear();
    }
    /// Whether entry `i` matches item `id` with stack `key` (None: not known, by item only).
    fn entry_matches(&self, i: usize, id: &str, key: Option<&str>) -> bool {
        if self.ids[i] != id {
            return false;
        }
        if !self.exact {
            return true;
        }
        match (key, self.keys.get(i)) {
            (Some(k), Some(e)) if !e.is_empty() => k == e,
            _ => true,
        }
    }
    /// Whether the list holds `id` (with stack `key` in exact mode).
    pub fn listed(&self, id: &str, key: Option<&str>) -> bool {
        (0..self.ids.len()).any(|i| self.entry_matches(i, id, key))
    }
    /// Whether this needs each stack's key to decide (exact mode with a stack on file).
    pub fn needs_key(&self) -> bool {
        self.exact && self.keys.iter().any(|k| !k.is_empty())
    }
    /// What passes: everything with an empty list, else the list (white) or the rest (black).
    pub fn passes(&self, id: &str, key: Option<&str>) -> bool {
        self.ids.is_empty() || self.listed(id, key) != self.except
    }
    /// In exact mode, entry `i`'s own stack (count 1), to take that one out of storage.
    pub fn exact_proto(&self, host: &dyn Host, i: usize) -> Option<ItemStack> {
        if !self.exact {
            return None;
        }
        ItemStack::from_nbt(host, self.stacks.get(i)?.as_ref()?)
    }
    /// What import takes: what passes the filter, and with export on only what isn't exported.
    pub fn imports(&self, id: &str, export_on: bool) -> bool {
        self.imports_key(id, None, export_on)
    }
    pub fn imports_key(&self, id: &str, key: Option<&str>, export_on: bool) -> bool {
        let listed = self.listed(id, key);
        if export_on {
            return !listed || self.except && !listed;
        }
        if self.ids.is_empty() {
            return true;
        }
        listed != self.except
    }
}

/// The key of `stack` only when `filter` needs it.
pub fn key_for(host: &dyn Host, filter: &Filter, stack: Option<&ItemStack>) -> Option<String> {
    if filter.needs_key() { stack.and_then(|s| stack_key(host, s)) } else { None }
}

/// Flips the exact / fuzzy switch of the filter in `nbt`.
pub fn toggle_exact(nbt: &mut Compound) {
    let now = read_int(nbt, FILTER_EXACT_KEY);
    nbt.insert(FILTER_EXACT_KEY.into(), Tag::Int(if now != 0 { 0 } else { 1 }));
}

/// Adds or removes `id` in the filter list (at most 9, as Refined Storage).
#[cfg(test)]
pub fn toggle_filter(ids: &mut Vec<String>, id: &str) {
    if let Some(p) = ids.iter().position(|x| x == id) {
        ids.remove(p);
    } else {
        if ids.len() >= 9 {
            ids.remove(0);
        }
        ids.push(id.to_string());
    }
}

// --------------------------------------------------------------------------- SNBT

fn snbt_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn finite(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

/// A tag as SNBT, what `item_from_snbt` reads back.
pub fn snbt(tag: &Tag, out: &mut String) {
    match tag {
        Tag::End => out.push_str("0b"),
        Tag::Byte(v) => out.push_str(&format!("{v}b")),
        Tag::Short(v) => out.push_str(&format!("{v}s")),
        Tag::Int(v) => out.push_str(&v.to_string()),
        Tag::Long(v) => out.push_str(&format!("{v}L")),
        Tag::Float(b) => out.push_str(&format!("{:?}f", finite(f32::from_bits(*b) as f64) as f32)),
        Tag::Double(b) => out.push_str(&format!("{:?}d", finite(f64::from_bits(*b)))),
        Tag::ByteArray(v) => {
            out.push_str("[B;");
            out.push_str(&v.iter().map(|b| format!("{}b", *b as i8)).collect::<Vec<_>>().join(","));
            out.push(']');
        }
        Tag::String(s) => snbt_string(&s.to_string_lossy(), out),
        Tag::List(v) => {
            out.push('[');
            for (i, t) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                snbt(t, out);
            }
            out.push(']');
        }
        Tag::Compound(c) => snbt_compound(c, out),
        Tag::IntArray(v) => {
            out.push_str("[I;");
            out.push_str(&v.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","));
            out.push(']');
        }
        Tag::LongArray(v) => {
            out.push_str("[L;");
            out.push_str(&v.iter().map(|b| format!("{b}L")).collect::<Vec<_>>().join(","));
            out.push(']');
        }
    }
}

pub fn snbt_compound(c: &Compound, out: &mut String) {
    // Keys sorted, so the same stack always gives the same text.
    let mut entries: Vec<(String, &Tag)> = c.iter().map(|(k, v)| (k.to_string_lossy(), v)).collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    out.push('{');
    for (i, (k, v)) in entries.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        snbt_string(k, out);
        out.push(':');
        snbt(v, out);
    }
    out.push('}');
}

/// One of `stack` as SNBT: the key the list groups by.
pub fn stack_key(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    let mut one = stack.clone();
    one.set_count(1).ok()?;
    let nbt = one.to_nbt(host)?;
    let mut out = String::new();
    snbt_compound(&nbt, &mut out);
    Some(out)
}

// ------------------------------------------------------------------------ payloads

/// Client → server: «send me the list of the panel I have open».
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct PanelRequest {
    pub version: VarInt,
    /// 1.43.0: RS 2's autocrafting preview: the item asked for ("" for none), how many, and
    /// what to do (0 preview, 1 start, 2 the most it can make, 3 start and notify).
    pub ask: String,
    pub qty: VarLong,
    pub mode: VarInt,
}

/// 1.44.0: one line of the preview's tree view.
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct TreeRow {
    pub snbt: String,
    pub depth: VarInt,
    pub qty: VarLong,
    pub kind: VarInt,
}

/// 1.43.0: one row of the autocrafting preview.
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct PreviewRow {
    pub snbt: String,
    pub available: VarLong,
    pub craft: VarLong,
    pub missing: VarLong,
}

#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct PanelEntry {
    pub snbt: String,
    pub count: VarLong,
    /// 1.14.0: an autocrafter in range has a pattern for it.
    pub craft: bool,
}

/// 1.46.0: a network fluid shown in the Panel (RS 2 lists fluids beside items).
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct FluidEntry {
    pub id: String,
    pub mb: VarLong,
}

/// Server → client: the list.
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct PanelReply {
    /// 1.46.0: the network's fluids (id, mB).
    pub fluids: Vec<FluidEntry>,
    pub pos: Vec<i32>,
    pub version: VarInt,
    pub power: bool,
    pub items: Vec<PanelEntry>,
    pub filter: Vec<String>,
    /// 1.13.0: the crafting panel's result as SNBT (count included), or "".
    pub output: String,
    /// 1.14.0: what the autocrafting is doing (or its last message), "" for nothing.
    pub status: String,
    /// 1.43.0: the preview asked for ("qty|key"), "" for none; its state (0 ready, 1 missing,
    /// 2 no pattern, 3 too large, 4 started), the amount and its rows.
    pub prev_tag: String,
    pub prev_state: VarInt,
    pub prev_qty: VarLong,
    pub prev_rows: Vec<PreviewRow>,
    pub prev_tree: Vec<TreeRow>,
    /// 2.6.1: the rest of `status` when it is longer than one payload string holds
    /// ([`PAYLOAD_STRING_MAX`]); the client joins `status` and these in order. The
    /// Network Monitor's device list passes that size on any real network.
    pub status_more: Vec<String>,
}

/// 2.6.1: the most UTF-8 bytes of one payload string (the SDK's `PAYLOAD_MAX_STRING_BYTES`,
/// kept here so the mod builds against every SDK it targets).
pub const PAYLOAD_STRING_MAX: usize = 4096;

/// 2.6.1: the bytes of one reply kept well under vanilla's clientbound custom payload limit
/// (1,048,576 bytes, the channel and framing included).
pub const REPLY_BUDGET: usize = 900_000;

/// 2.6.1: `s` cut into pieces of at most `max` UTF-8 bytes, on character boundaries, in order
/// (one empty piece for an empty `s`).
pub fn split_text(s: &str, max: usize) -> Vec<String> {
    let max = max.max(4);
    let mut out = Vec::new();
    let mut rest = s;
    while rest.len() > max {
        let mut cut = max;
        while cut > 0 && !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        if cut == 0 {
            break;
        }
        out.push(rest[..cut].to_string());
        rest = &rest[cut..];
    }
    out.push(rest.to_string());
    out
}

/// 2.6.1: the whole status text of a reply (`status` and its continuation pieces).
pub fn reply_status(reply: &PanelReply) -> String {
    let mut s = reply.status.clone();
    for p in &reply.status_more {
        s.push_str(p);
    }
    s
}

/// 2.6.1: makes a reply one the payload codec accepts, so sending it can never fail (a failed
/// send ended the server's handler with an error, and Horizon disconnects the player for
/// that: «a mod's payload handler failed»). Every string fits [`PAYLOAD_STRING_MAX`]:
/// the status is split into pieces, and an over-long item or row key is blanked in place
/// (the client skips what it can't read, and the indexes the clicks send stay the same).
/// Lists are cut from the end until the reply fits [`REPLY_BUDGET`].
pub fn fit_reply(reply: &mut PanelReply) {
    const MAX: usize = PAYLOAD_STRING_MAX;
    let fit = |s: &mut String| {
        if s.len() > MAX {
            s.clear();
        }
    };
    if reply.status.len() > MAX || !reply.status_more.is_empty() {
        let whole = reply_status(reply);
        let mut pieces = split_text(&whole, MAX).into_iter();
        reply.status = pieces.next().unwrap_or_default();
        reply.status_more = pieces.collect();
    }
    for f in &mut reply.fluids {
        fit(&mut f.id);
    }
    for e in &mut reply.items {
        fit(&mut e.snbt);
    }
    for f in &mut reply.filter {
        fit(f);
    }
    fit(&mut reply.output);
    fit(&mut reply.prev_tag);
    for r in &mut reply.prev_rows {
        fit(&mut r.snbt);
    }
    for r in &mut reply.prev_tree {
        fit(&mut r.snbt);
    }
    // Generous per-entry sizes (strings, VarInts and the list counts).
    let size = |r: &PanelReply| -> usize {
        64 + r.pos.len() * 5
            + r.fluids.iter().map(|f| f.id.len() + 15).sum::<usize>()
            + r.items.iter().map(|e| e.snbt.len() + 16).sum::<usize>()
            + r.filter.iter().map(|f| f.len() + 5).sum::<usize>()
            + r.output.len()
            + r.status.len()
            + r.status_more.iter().map(|s| s.len() + 5).sum::<usize>()
            + r.prev_tag.len()
            + r.prev_rows.iter().map(|p| p.snbt.len() + 35).sum::<usize>()
            + r.prev_tree.iter().map(|p| p.snbt.len() + 25).sum::<usize>()
    };
    let mut total = size(reply);
    while total > REPLY_BUDGET {
        if let Some(t) = reply.prev_tree.pop() {
            total -= t.snbt.len() + 25;
        } else if let Some(p) = reply.prev_rows.pop() {
            total -= p.snbt.len() + 35;
        } else if let Some(e) = reply.items.pop() {
            total -= e.snbt.len() + 16;
        } else if let Some(f) = reply.fluids.pop() {
            total -= f.id.len() + 15;
        } else if let Some(s) = reply.status_more.pop() {
            total -= s.len() + 5;
        } else if let Some(f) = reply.filter.pop() {
            total -= f.len() + 5;
        } else {
            break;
        }
    }
}

/// 1.46.0: a key pressed to open something from the inventory (0: the Panel inalámbrico
/// / Panel inalámbrico, 1: the Monitor de autofabricación inalámbrico).
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct KeyOpenRequest {
    pub which: VarInt,
}

static KEY_UP: Mutex<Option<ToServer<KeyOpenRequest>>> = Mutex::new(None);

/// 1.46.0: the client sends the key; the server opens the first linked terminal it finds in
/// the inventory (hotbar first), as RS 2's «Open Wireless Grid».
pub fn send_key_open(host: &mut dyn ClientHost, which: i32) {
    let token = KEY_UP.lock().ok().and_then(|g| g.clone());
    if let Some(t) = token {
        let _ = t.send(host, &KeyOpenRequest { which: VarInt(which) });
    }
}

/// 2.6.1: the mod's payload handlers never return an error: Horizon disconnects the player
/// for one. A payload that comes at the wrong time (no player, the world closing) is ignored.
fn serve_key_open(req: KeyOpenRequest, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let Ok(player) = cx.player() else { return Ok(()) };
    let Ok(host) = cx.server_host() else { return Ok(()) };
    if !(0..=2).contains(&req.which.0) {
        return Ok(());
    }
    let who = player.uuid();
    let wanted: &[&str] = if req.which.0 == 2 {
        &[crate::nmonitor::WIRELESS, crate::nmonitor::CREATIVE_WIRELESS]
    } else if req.which.0 == 1 {
        &[crate::rs2::WIRELESS_MONITOR, crate::rs2::CREATIVE_WIRELESS_MONITOR]
    } else {
        &[crate::red::TERMINAL, crate::rs2::CREATIVE_TERMINAL]
    };
    let mut slots = player.inventory_slots(&*host).unwrap_or_default();
    // The hotbar first, as RS 2 looks.
    slots.sort_by_key(|(i, _)| if *i < 9 { *i } else { 100 + *i });
    for (_, stack) in slots {
        let id = crate::rsnet::canon(&stack.item().id(&*host)).to_string();
        if !wanted.contains(&id.as_str()) {
            continue;
        }
        if req.which.0 == 2 {
            crate::nmonitor::open_wireless(host, who, &stack);
        } else if req.which.0 == 1 {
            crate::rs2::open_wireless_monitor(host, who, &stack);
        } else {
            crate::red::open_terminal(host, who, &stack);
        }
        return Ok(());
    }
    let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.you_re_not_carrying_a_wireless_grid")));
    Ok(())
}

static UP: Mutex<Option<ToServer<PanelRequest>>> = Mutex::new(None);
static DOWN: Mutex<Option<ToClient<PanelReply>>> = Mutex::new(None);

pub fn register_payloads(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1").optional();
    let up = view.play_to_server_typed::<PanelRequest>(PayloadId(format!("{}:panel_pedir", crate::MOD_ID)), serve_request);
    let down = view.play_to_client_typed::<PanelReply>(PayloadId(format!("{}:panel_lista", crate::MOD_ID)), |reply, _| {
        receive_reply(reply);
        Ok(())
    });
    // 1.46.0: the «Abrir Panel inalámbrico» key.
    let key_up = view.play_to_server_typed::<KeyOpenRequest>(PayloadId(format!("{}:tecla_abrir", crate::MOD_ID)), serve_key_open);
    if let Ok(mut g) = KEY_UP.lock() {
        *g = Some(key_up);
    }
    // 1.43.0: the autocrafter's name, typed in its screen.
    let name_up = view.play_to_server_typed::<crate::autocraft::NameRequest>(PayloadId(format!("{}:nombre_autocrafteador", crate::MOD_ID)), crate::autocraft::serve_name);
    crate::autocraft::set_name_token(name_up);
    // 2.6.5: what RS 3.5's Priority, Security Card and Detector amount screens set.
    let ui_up = view.play_to_server_typed::<crate::rsui::UiRequest>(PayloadId(format!("{}:ajuste_rs", crate::MOD_ID)), crate::rsui::serve);
    crate::rsui::set_token(ui_up);
    if let Ok(mut g) = UP.lock() {
        *g = Some(up);
    }
    if let Ok(mut g) = DOWN.lock() {
        *g = Some(down);
    }
}

// ---------------------------------------------------------------------- server state

pub(crate) type Key = (String, [i32; 3]);

/// One listed item: its key, a stack of one, the total.
#[derive(Clone)]
pub struct Listed {
    pub key: String,
    pub proto: ItemStack,
    pub count: u64,
    /// 1.14.0: a pattern makes it.
    pub craft: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Listing {
    pub(crate) version: u8,
    pub(crate) power: bool,
    pub(crate) items: Vec<Listed>,
    pub(crate) filter: Vec<String>,
    pub(crate) output: String,
    pub(crate) status: String,
}

/// What a queued click does.
#[derive(Clone, Copy)]
enum Op {
    Take { mode: u32, index: u32, version: u8 },
    Craft { max: bool },
    Clear,
    /// 1.14.0: write the matrix's recipe into the blank pattern.
    Encode,
    /// 1.14.0: ask the autocrafters for `qty` of the listed item at `index`.
    Request { index: u32, version: u8, qty: u64 },
    /// 2.3.0: a recipe viewer's "+" (the plan waits in `transferencia::TRANSFERS`).
    Transfer,
}

#[derive(Clone, Copy)]
struct Action {
    player: u128,
    op: Op,
}

/// 1.13.0: what the other network blocks (importer, exporter, wireless terminal) know of a
/// panel: its sources and the game time it said so. 2.1.3: the wireless reach belongs to the
/// Wireless Transmitter, so `range` is only the base reach kept for saved worlds.
#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct PanelInfo {
    pub(crate) wireless: bool,
    /// 1.29.0: how far the wireless terminal reached it (inert since 2.1.3).
    pub(crate) range: f64,
    pub(crate) sources: Vec<Source>,
    pub(crate) time: i64,
}

pub(crate) static PANELS: Mutex<Option<HashMap<Key, PanelInfo>>> = Mutex::new(None);
/// Players who opened a panel with the wireless terminal, and which panel it was.
/// 2.1.3: RS 2 freezes the position when a wireless grid opens and keeps the menu open
/// afterwards (`WirelessGrid.canMenuStayOpen` returns `true`); the transmitter's range is
/// checked when the grid opens. The panel is all we need to recognise our own menu.
pub(crate) static WIRELESS: Mutex<Option<HashMap<u128, [i32; 3]>>> = Mutex::new(None);
/// Menus to open (again) at the end of the server tick: (player, panel).
pub(crate) static REOPEN: Mutex<Option<Vec<(u128, Key)>>> = Mutex::new(None);

/// Whether two dimension names are the same (`minecraft:overworld` and `overworld`).
pub fn same_dim(a: &str, b: &str) -> bool {
    a == b || a.trim_start_matches("minecraft:") == b.trim_start_matches("minecraft:")
}

/// A live panel at `pos` in `dim` (heard from in the last 5 seconds at `now`).
pub(crate) fn panel_at(dim: &str, pos: [i32; 3], now: i64) -> Option<(Key, PanelInfo)> {
    with(&PANELS, |m| {
        m.iter()
            .find(|(k, i)| k.1 == pos && same_dim(&k.0, dim) && (now - i.time).abs() <= 100)
            .map(|(k, i)| (k.clone(), i.clone()))
    })
}

/// Opens the panel's menu for a player at the end of this server tick.
pub(crate) fn queue_open(player: u128, key: Key) {
    with(&OPEN, |m| {
        m.insert(player, key.clone());
    });
    with(&REOPEN, |q| {
        if !q.iter().any(|(p, _)| *p == player) {
            q.push((player, key));
        }
    });
}

/// End of the server tick: open the menus asked for (a new grid size, the wireless terminal).
pub fn server_tick(host: &mut dyn ServerHost) {
    let todo = with(&REOPEN, std::mem::take);
    for (uuid, key) in todo {
        let Some(level) = host.level(&key.0) else { continue };
        let Some(player) = host.player(uuid) else { continue };
        let Some(entity) = host.block_entity(level, key.1) else { continue };
        let _ = player.open_menu(host, entity);
    }
}

/// The menu part of both panel menus: keeps a menu opened with a transmitter open, as RS 2
/// does (`WirelessGrid.canMenuStayOpen`); the range was checked when it opened, so walking
/// away does not close it.
pub struct PanelMenu;

#[mod_api::horizon_part]
impl MenuPart for PanelMenu {
    /// 2.3.0: a recipe viewer's "+" on the Crafting Grid or the Pattern Grid (JEI's
    /// `IRecipeTransferHandler`, RS 2's grid transfer handlers). The recipe is checked here;
    /// the items move on the grid's next tick (`transferencia::apply`).
    fn menu_transfer(&self, host: &mut dyn ServerHost, event: &mut MenuTransferEvent<'_>) -> Option<RecipeTransferResult> {
        if event.menu != MENU_CRAFT {
            return None;
        }
        let pos = event.pos?;
        let who = event.player;
        let player = host.player(who)?;
        let level = player.level(&*host)?;
        let block = block_id(&*host, level, pos).unwrap_or_default();
        if !is_crafting(&block) {
            return Some(RecipeTransferResult::NotIntoMenu);
        }
        let Some(mut plan) = crate::transferencia::plan(&*host, event.recipe, is_pattern_grid(&block)) else {
            return Some(RecipeTransferResult::NotIntoMenu);
        };
        plan.max = event.max;
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let key: Key = with(&OPEN, |m| match m.get(&who) {
            Some(k) if k.1 == pos => k.clone(),
            _ => (dim, pos),
        });
        // Taking from the network needs the Extract permission (RS 2's security).
        if !crate::rs2::check_at(host, who, &key.0, pos, crate::rs2::PERM_EXTRACT) {
            return Some(RecipeTransferResult::NotIntoMenu);
        }
        if event.dry_run {
            return Some(RecipeTransferResult::Moves);
        }
        with(&crate::transferencia::TRANSFERS, |m| {
            m.insert(key.clone(), (who, plan));
        });
        with(&PENDING, |p| {
            let q = p.entry(key).or_default();
            q.retain(|a| !matches!(a.op, Op::Transfer));
            if q.len() < 32 {
                q.push(Action { player: who, op: Op::Transfer });
            }
        });
        Some(RecipeTransferResult::Moves)
    }

    fn menu_still_valid(&self, _context: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        if event.valid {
            return;
        }
        let Some(pos) = with(&WIRELESS, |m| m.get(&event.player).copied()) else { return };
        if pos == event.pos {
            event.valid = true;
        }
    }

    /// 2.1.4: the storage panel's slot 1 is the Rejilla portátil's disc slot (one disc); a
    /// wireless grid out of reach takes nothing into its hidden input (RS 2: inactive).
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if !matches!(event.container, MenuContainer::Main) {
            return;
        }
        if event.menu == MENU && event.slot == crate::rs2::PORTABLE_DISK {
            if !is_storage_disk_id(&event.stack.item().id(host)) {
                event.may_place = false;
            }
            event.max_stack = 1;
        }
        if (event.menu == MENU || event.menu == MENU_CRAFT)
            && event.slot == SLOT_INPUT
            && event.context.player.is_some_and(out_of_reach)
        {
            event.may_place = false;
        }
    }
}

/// The panel each player opened last (dimension, position).
pub(crate) static OPEN: Mutex<Option<HashMap<u128, Key>>> = Mutex::new(None);
/// Panels someone is looking at, with the game time of the last request.
pub(crate) static VIEWERS: Mutex<Option<HashMap<Key, i64>>> = Mutex::new(None);
pub(crate) static LISTINGS: Mutex<Option<HashMap<Key, Listing>>> = Mutex::new(None);
static PENDING: Mutex<Option<HashMap<Key, Vec<Action>>>> = Mutex::new(None);
/// 2.1.7: stacks a shift-click took from a player's inventory while the level was not in place:
/// the panel's next tick stores them (what the network can't take goes back to the player).
static QUICK_INSERTS: Mutex<Option<HashMap<Key, Vec<ItemStack>>>> = Mutex::new(None);

/// 1.43.0: preview requests waiting for their panel's tick: (player, item key, qty, mode).
static ASKS: Mutex<Option<HashMap<Key, (u128, String, u64, i32)>>> = Mutex::new(None);
/// 1.43.0: computed previews waiting to go to their player.
#[derive(Clone, Default)]
struct PreviewOut {
    tag: String,
    state: i32,
    qty: u64,
    rows: Vec<(String, u64, u64, u64)>,
    tree: Vec<(u32, String, u64, u8)>,
}
static PREVIEWS: Mutex<Option<HashMap<u128, PreviewOut>>> = Mutex::new(None);
/// Player moves spent this tick, per panel.
static SPENT: Mutex<Option<HashMap<Key, (i64, u32)>>> = Mutex::new(None);

pub(crate) fn with<T: Default, R>(m: &Mutex<Option<T>>, f: impl FnOnce(&mut T) -> R) -> R {
    let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(T::default))
}

/// 1.46.0: the fluids last sent to each player (with the panel), so a click names one.
static FLUIDS_SENT: Mutex<Option<HashMap<u128, (Key, Vec<String>)>>> = Mutex::new(None);
pub const FLUID_FLAG: i32 = 1 << 29;

/// 1.46.0: the bucket item of a fluid (`minecraft:water` → `minecraft:water_bucket`).
pub fn bucket_of(fluid: &str) -> String {
    let f = fluid.strip_prefix("minecraft:flowing_").map(|r| format!("minecraft:{r}")).unwrap_or_else(|| fluid.to_string());
    format!("{f}_bucket")
}

/// 1.46.0: the fluid a filled bucket holds (`minecraft:lava_bucket` → `minecraft:lava`).
pub fn fluid_of_bucket(item: &str) -> Option<String> {
    if item == "minecraft:bucket" || item == "minecraft:milk_bucket" {
        return None;
    }
    item.strip_suffix("_bucket").filter(|f| !f.ends_with(':')).map(str::to_string)
}

pub(crate) fn stack_of_id(host: &dyn Host, id: &str) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(id).ok()?)?;
    let st = ItemStack::new(key, 1)?;
    // An unknown id gives air: not a real bucket.
    (st.item().id(host) == id).then_some(st)
}

/// 1.46.0: a click on a fluid of the Panel: an empty bucket takes 1000 mB, a full one is
/// emptied into the network.
fn fluid_click(host: &mut dyn ServerHost, who: u128, key: &Key, index: usize, carried: &mut Option<ItemStack>) {
    let Some(level) = host.level(&key.0) else { return };
    let time = level.game_time(&*host).unwrap_or(0);
    let net = crate::rsnet::network(&*host, level, &key.0, key.1, time);
    if net.shape.members.is_empty() {
        return;
    }
    let held = carried.as_ref().filter(|c| c.count() > 0).map(|c| c.item().id(&*host));
    let Some(held) = held else { return };
    let bucket = crate::tank::BUCKET as u64;
    if held == "minecraft:bucket" {
        if !crate::rs2::check_at(host, who, &key.0, key.1, crate::rs2::PERM_EXTRACT) {
            return;
        }
        let Some(fluid) = with(&FLUIDS_SENT, |m| m.get(&who).filter(|(k, _)| k == key).and_then(|(_, v)| v.get(index).cloned())) else { return };
        let all = crate::fluidos::totals(host, level, crate::fluidos::Store::Net(&net));
        if all.get(&fluid).copied().unwrap_or(0) < bucket {
            return;
        }
        let Some(full) = stack_of_id(&*host, &bucket_of(&fluid)) else { return };
        if crate::fluidos::extract(host, level, crate::fluidos::Store::Net(&net), &fluid, bucket) < bucket {
            return;
        }
        let c = carried.as_mut().unwrap();
        if c.count() == 1 {
            *carried = Some(full);
        } else {
            let rest = c.count() - 1;
            *carried = keep_count(c.clone(), rest);
            if let Some(p) = host.player(who)
                && p.give_stack(host, full.clone()).is_err()
            {
                let _ = crate::fluidos::insert(host, level, crate::fluidos::Store::Net(&net), &fluid, bucket);
            }
        }
    } else if let Some(fluid) = fluid_of_bucket(&held) {
        if !crate::rs2::check_at(host, who, &key.0, key.1, crate::rs2::PERM_INSERT) {
            return;
        }
        if crate::fluidos::network_room(host, level, crate::fluidos::Store::Net(&net), &fluid) < bucket {
            return;
        }
        let Some(empty) = stack_of_id(&*host, "minecraft:bucket") else { return };
        if crate::fluidos::insert(host, level, crate::fluidos::Store::Net(&net), &fluid, bucket) == 0 {
            return;
        }
        let c = carried.as_mut().unwrap();
        if c.count() == 1 {
            *carried = Some(empty);
        } else {
            let rest = c.count() - 1;
            *carried = keep_count(c.clone(), rest);
            if let Some(p) = host.player(who) {
                let _ = p.give_stack(host, empty);
            }
        }
    }
}

fn serve_request(req: PanelRequest, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let Ok(player) = cx.player() else { return Ok(()) };
    let mut reply = {
        let Ok(host) = cx.server_host() else { return Ok(()) };
        let Some(key) = with(&OPEN, |m| m.get(&player.uuid()).cloned()) else { return Ok(()) };
        // Only while the panel's menu is the one open.
        if let Some(menu) = player.container_menu(&*host)
            && let Some(Some(kind)) = menu.kind(&*host)
            && kind != MENU
            && kind != MENU_CRAFT
            && kind != crate::red::MENU_PORT
            && kind != crate::red::MENU_INTERFACE
            && kind != crate::autocraft::MONITOR_MENU
            && kind != crate::rs2::MANAGER_MENU
            && kind != crate::nmonitor::MENU
            && kind != DRIVE_MENU
            && kind != crate::rsextra::STORAGE_MENU
            && kind != crate::rs2::DISK_IF_MENU
        {
            return Ok(());
        }
        let time = player.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0);
        with(&VIEWERS, |v| {
            v.insert(key.clone(), time);
        });
        // Nothing built yet (the tick builds it within half a second): no answer this time.
        if !req.ask.is_empty() && req.ask.len() < 32_768 && crate::rs2::check_at(host, player.uuid(), &key.0, key.1, crate::rs2::PERM_AUTOCRAFTING) {
            let ask = (player.uuid(), req.ask.clone(), req.qty.0.clamp(1, 9_999_999) as u64, req.mode.0);
            with(&ASKS, |m| {
                m.insert(key.clone(), ask);
            });
        }
        let Some(mut listing) = with(&LISTINGS, |l| l.get(&key).cloned()) else { return Ok(()) };
        // 2.1.4: RS 2 checks a wireless grid's reach live: out of it, the grid shows inactive
        // and empty until the player walks back into a transmitter's range.
        let reach = in_reach(host, player.uuid(), &key, time);
        with(&OUT_OF_REACH, |s| {
            if reach {
                s.remove(&player.uuid());
            } else {
                s.insert(player.uuid());
            }
        });
        if !reach {
            listing.items.clear();
            listing.power = false;
        }
        let prev = with(&PREVIEWS, |m| m.remove(&player.uuid())).unwrap_or_default();
        // 1.46.0: the network's fluids too (only for the Panels).
        let fluids: Vec<(String, u64)> = match (player.container_menu(&*host).and_then(|m| m.kind(&*host)).flatten(), host.level(&key.0)) {
            (Some(k), Some(level)) if reach && (k == MENU || k == MENU_CRAFT) => {
                let net = crate::rsnet::network(&*host, level, &key.0, key.1, time);
                if net.shape.members.is_empty() {
                    Vec::new()
                } else {
                    crate::fluidos::totals(host, level, crate::fluidos::Store::Net(&net)).into_iter().filter(|(_, n)| *n > 0).take(256).collect()
                }
            }
            _ => Vec::new(),
        };
        with(&FLUIDS_SENT, |m| {
            m.insert(player.uuid(), (key.clone(), fluids.iter().map(|f| f.0.clone()).collect()));
        });
        PanelReply {
            fluids: fluids.iter().map(|(id, n)| FluidEntry { id: id.clone(), mb: VarLong((*n).min(i64::MAX as u64) as i64) }).collect(),
            prev_tag: prev.tag,
            prev_state: VarInt(prev.state),
            prev_qty: VarLong(prev.qty as i64),
            prev_rows: prev
                .rows
                .into_iter()
                .map(|(k, a, c, m)| PreviewRow { snbt: k, available: VarLong(a as i64), craft: VarLong(c as i64), missing: VarLong(m as i64) })
                .collect(),
            prev_tree: prev.tree.into_iter().map(|(d, k, q, t)| TreeRow { snbt: k, depth: VarInt(d as i32), qty: VarLong(q as i64), kind: VarInt(t as i32) }).collect(),
            pos: key.1.to_vec(),
            version: VarInt(listing.version as i32),
            power: listing.power,
            items: listing
                .items
                .iter()
                .map(|e| PanelEntry { snbt: e.key.clone(), count: VarLong(e.count.min(i64::MAX as u64) as i64), craft: e.craft })
                .collect(),
            filter: listing.filter.clone(),
            output: listing.output.clone(),
            status: listing.status.clone(),
            status_more: Vec::new(),
        }
    };
    // 2.6.1: the Network Monitor's list is longer than one payload string: sent as it was,
    // the reply could not be encoded and the error disconnected the player.
    fit_reply(&mut reply);
    let token = DOWN.lock().ok().and_then(|g| g.clone());
    if let Some(token) = token {
        // A reply that can't go (the player leaving, a full connection) is dropped: the
        // client asks again in half a second.
        let _ = token.reply(cx, &reply);
    }
    Ok(())
}

// ---------------------------------------------------------------------- server work

pub(crate) fn read_int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Long(v)) => (*v).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        Some(Tag::Short(v)) => *v as i32,
        Some(Tag::Byte(v)) => *v as i32,
        _ => 0,
    }
}

/// Kind of a source. 1.16.0: only `SRC_DRIVE` is storage; 0 (a chest, before 1.16) stays
/// readable in saved panels and is ignored.
#[allow(dead_code)]
pub const SRC_STORAGE: i32 = 0;
/// 1.15.0: Unidad de Disco (discos virtuales).
pub const SRC_DRIVE: i32 = 3;

pub const DRIVE_BLOCK: &str = "refined_storage_horizon:drive_almacen";
pub const DRIVE_SLOTS: usize = 8;
pub const DRIVE_MENU: &str = "refined_storage_horizon:drive_almacen";
const DISK_STORE_KEY: &str = "ayudantes_disk_items";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub pos: [i32; 3],
    pub kind: i32,
}

pub(crate) fn read_sources(nbt: &Compound) -> Vec<Source> {
    match nbt.get(&"fuentes".into()) {
        Some(Tag::IntArray(v)) => v.chunks_exact(4).map(|c| Source { pos: [c[0], c[1], c[2]], kind: c[3] }).collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn write_sources(nbt: &mut Compound, s: &[Source]) {
    let flat: Vec<i32> = s.iter().flat_map(|s| [s.pos[0], s.pos[1], s.pos[2], s.kind]).collect();
    nbt.insert("fuentes".into(), Tag::IntArray(flat));
}

pub(crate) fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|b| b.id(host))
}

pub(crate) const SIDES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// 1.15.4: a storage disk's capacity in items (Refined Storage style: 1k = 1024 items), 0 for
/// anything that is not a storage disk (the Disco de Patrones is not one).
pub(crate) fn disk_capacity(id: &str) -> u64 {
    match id.strip_prefix("refined_storage_horizon:").unwrap_or("") {
        "disco_1k" => 1024,
        "disco_4k" => 4096,
        "disco_16k" => 16384,
        "disco_64k" => 65536,
        // 1.19.0: RS's Creative Storage Disk (as good as endless).
        "disco_creativo" => DISK_CREATIVE,
        _ => 0,
    }
}

/// 1.15.4: most item types one storage disk holds.
pub const DISK_MAX_TYPES: u64 = 64;
/// 1.19.0: the creative disk's capacity, and its types.
pub const DISK_CREATIVE: u64 = (1 << 30) - 1;
pub const DISK_CREATIVE_TYPES: u64 = 1024;

/// 1.19.0: most item types a disk of capacity `cap` holds.
pub fn disk_max_types(cap: u64) -> u64 {
    if cap >= DISK_CREATIVE { DISK_CREATIVE_TYPES } else { DISK_MAX_TYPES }
}

/// 1.15.4: (types, items) stored on one storage disk.
pub(crate) fn disk_usage(stack: &ItemStack) -> (u64, u64) {
    let Some(data) = crate::autocraft::custom_data(stack) else { return (0, 0) };
    let Some(Tag::List(entries)) = data.get(&DISK_STORE_KEY.into()) else { return (0, 0) };
    let mut types = 0u64;
    let mut items = 0u64;
    for tag in entries {
        let Tag::Compound(e) = tag else { continue };
        let n = match e.get(&"n".into()) {
            Some(Tag::Long(v)) => (*v).max(0) as u64,
            Some(Tag::Int(v)) => (*v).max(0) as u64,
            _ => 0,
        };
        if n > 0 {
            types += 1;
            items += n;
        }
    }
    (types, items)
}

/// 1.15.3: read one slot of a block entity's container.
pub(crate) fn be_slot(host: &dyn Host, entity: BlockEntityRef, slot: usize) -> Option<ItemStack> {
    entity.item_slot(host, slot as u32).ok().flatten()
}

/// 1.15.3: write one slot of a block entity's container (in its own transaction).
pub(crate) fn be_set(host: &mut dyn ServerHost, entity: BlockEntityRef, slot: usize, stack: Option<ItemStack>) -> bool {
    let r: Result<(), ()> = host.transaction(|host, tx| match entity.set_item_slot(host, tx, slot as u32, stack) {
        Ok(true) => Ok(()),
        _ => Err(()),
    });
    r.is_ok()
}

fn is_storage_disk(id: &str) -> bool {
    disk_capacity(id) > 0
}

/// Read all items stored across disks in a Drive at `pos`.
/// 1.27.0 (Interfaz de discos), 2.1.3: the first item on a storage disc whose prototype passes `keep` (the Disk Interface's
/// filter): (key, one-item prototype, count). None when nothing on the disc passes.
pub(crate) fn disk_first_where(host: &dyn Host, disk: &ItemStack, keep: impl Fn(&ItemStack) -> bool) -> Option<(String, ItemStack, u64)> {
    let data = crate::autocraft::custom_data(disk)?;
    let Some(Tag::List(entries)) = data.get(&DISK_STORE_KEY.into()) else { return None };
    for tag in entries {
        let Tag::Compound(e) = tag else { continue };
        let key = match e.get(&"k".into()) {
            Some(Tag::String(s)) => s.to_string().ok().unwrap_or_default(),
            _ => continue,
        };
        let n = match e.get(&"n".into()) {
            Some(Tag::Long(v)) => *v as u64,
            Some(Tag::Int(v)) => *v as u64,
            _ => continue,
        };
        if n == 0 {
            continue;
        }
        let Some(Tag::Compound(c)) = e.get(&"s".into()) else { continue };
        let Some(proto) = ItemStack::from_nbt(host, c) else { continue };
        if !keep(&proto) {
            continue;
        }
        return Some((key, proto, n));
    }
    None
}

/// 1.27.0: the disc with `amount` of `key` taken out.
pub(crate) fn disk_sub(disk: &ItemStack, key: &str, amount: u64) -> Option<ItemStack> {
    let mut data = crate::autocraft::custom_data(disk).unwrap_or_default();
    let mut entries = match data.remove(&DISK_STORE_KEY.into()) {
        Some(Tag::List(list)) => list,
        _ => return Some(disk.clone()),
    };
    for tag in entries.iter_mut() {
        let Tag::Compound(e) = tag else { continue };
        let k = match e.get(&"k".into()) {
            Some(Tag::String(s)) => s.to_string().ok().unwrap_or_default(),
            _ => continue,
        };
        if k != key {
            continue;
        }
        let n = match e.get(&"n".into()) {
            Some(Tag::Long(v)) => *v as u64,
            Some(Tag::Int(v)) => *v as u64,
            _ => 0,
        };
        e.insert("n".into(), Tag::Long(n.saturating_sub(amount) as i64));
        break;
    }
    entries.retain(|t| matches!(t, Tag::Compound(c) if !matches!(c.get(&"n".into()), Some(Tag::Long(0)) | Some(Tag::Int(0)))));
    data.insert(DISK_STORE_KEY.into(), Tag::List(entries));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut d = disk.clone();
    d.apply_components(&patch).ok()?;
    Some(d)
}

fn drive_contents(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<(String, ItemStack, u64)> {
    let Some(entity) = host.block_entity(level, pos) else { return Vec::new() };
    let mut out = Vec::new();
    for slot in 0..DRIVE_SLOTS {
        let Some(disk) = be_slot(&*host, entity, slot) else { continue };
        let id = disk.item().id(&*host);
        if !is_storage_disk(&id) {
            continue;
        }
        let Some(data) = crate::autocraft::custom_data(&disk) else { continue };
        let Some(Tag::List(entries)) = data.get(&DISK_STORE_KEY.into()) else { continue };
        for tag in entries {
            let Tag::Compound(e) = tag else { continue };
            let key = match e.get(&"k".into()) {
                Some(Tag::String(s)) => s.to_string().ok().unwrap_or_default(),
                _ => continue,
            };
            let n = match e.get(&"n".into()) {
                Some(Tag::Long(v)) => *v as u64,
                Some(Tag::Int(v)) => *v as u64,
                _ => continue,
            };
            if n == 0 {
                continue;
            }
            let proto = match e.get(&"s".into()) {
                Some(Tag::Compound(c)) => ItemStack::from_nbt(&*host, c),
                _ => None,
            };
            let Some(proto) = proto else { continue };
            out.push((key, proto, n));
        }
    }
    out
}

fn drive_extract(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], proto: &ItemStack, amount: u32) -> u32 {
    let Some(key) = stack_key(&*host, proto) else { return 0 };
    let Some(entity) = host.block_entity(level, pos) else { return 0 };
    let mut need = amount;
    for slot in 0..DRIVE_SLOTS {
        if need == 0 {
            break;
        }
        let Some(disk) = be_slot(&*host, entity, slot) else { continue };
        let id = disk.item().id(&*host);
        if !is_storage_disk(&id) {
            continue;
        }
        let mut data = crate::autocraft::custom_data(&disk).unwrap_or_default();
        let mut entries = match data.remove(&DISK_STORE_KEY.into()) {
            Some(Tag::List(list)) => list,
            _ => continue,
        };
        let mut changed = false;
        for tag in entries.iter_mut() {
            if need == 0 {
                break;
            }
            let Tag::Compound(e) = tag else { continue };
            let ek = match e.get(&"k".into()) {
                Some(Tag::String(s)) => s.to_string().ok().unwrap_or_default(),
                _ => continue,
            };
            if ek != key {
                continue;
            }
            let n = match e.get(&"n".into()) {
                Some(Tag::Long(v)) => *v as u64,
                Some(Tag::Int(v)) => *v as u64,
                _ => 0,
            };
            let take = (need as u64).min(n);
            if take == 0 {
                continue;
            }
            let left = n - take;
            need -= take as u32;
            changed = true;
            if left == 0 {
                e.insert("n".into(), Tag::Long(0));
            } else {
                e.insert("n".into(), Tag::Long(left as i64));
            }
        }
        if changed {
            entries.retain(|t| matches!(t, Tag::Compound(c) if !matches!(c.get(&"n".into()), Some(Tag::Long(0)) | Some(Tag::Int(0)))));
            data.insert(DISK_STORE_KEY.into(), Tag::List(entries));
            let mut patch = Compound::new();
            patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
            let mut d = disk.clone();
            if d.apply_components(&patch).is_ok() {
                be_set(host, entity, slot, Some(d));
            }
        }
    }
    amount - need
}

/// Insert up to `left` of `stack` into drive disks. Returns how many remain.
/// 1.15.4: each disk holds as many items as its size (1k = 1024) and up to 64 types; the
/// same item goes first to a disk that already has it.
/// 1.16.0: how many items a disc can take of one item: a disc that already holds it takes
/// up to its free space; another one only on the second pass and while under 64 types.
pub fn disk_room(cap: u64, used: u64, types: u64, has_item: bool, pass: u8) -> u64 {
    let free = cap.saturating_sub(used);
    if cap == 0 || free == 0 {
        0
    } else if has_item {
        free
    } else if pass == 0 || types >= disk_max_types(cap) {
        0
    } else {
        free
    }
}

#[allow(dead_code)]
/// 1.16.0: how a stack of `amount` is spread over the discs of a drive (each disc:
/// capacity, used, types, already holds the item): first the discs that hold it, then any
/// with room. What each disc gets, and what is left.
pub fn disk_plan(discs: &[(u64, u64, u64, bool)], amount: u64) -> (Vec<u64>, u64) {
    let mut put = vec![0u64; discs.len()];
    let mut left = amount;
    for pass in 0..2u8 {
        for (i, &(cap, used, types, has)) in discs.iter().enumerate() {
            if left == 0 {
                break;
            }
            let has = has || put[i] > 0;
            let room = disk_room(cap, used + put[i], types + (put[i] > 0 && !discs[i].3) as u64, has, pass);
            let n = left.min(room);
            put[i] += n;
            left -= n;
        }
    }
    (put, left)
}

/// Insert up to `left` of `stack` into drive disks. Returns how many remain.
/// 1.15.4: each disk holds as many items as its size (1k = 1024) and up to 64 types; the
/// same item goes first to a disk that already has it.
fn drive_insert(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: ItemStack, mut left: u32) -> u32 {
    let Some(key) = stack_key(&*host, &stack) else { return left };
    let Some(entity) = host.block_entity(level, pos) else { return left };
    let proto_nbt = match keep_count(stack.clone(), 1).and_then(|one| one.to_nbt(&*host)) {
        Some(c) => c,
        None => return left,
    };
    // Two passes: disks that already hold this item, then any disk with room.
    for pass in 0..2u8 {
        for slot in 0..DRIVE_SLOTS {
            if left == 0 {
                return 0;
            }
            let Some(disk) = be_slot(&*host, entity, slot) else { continue };
            let id = disk.item().id(&*host);
            let cap = disk_capacity(&id);
            if cap == 0 {
                continue;
            }
            let (types, used) = disk_usage(&disk);
            let mut data = crate::autocraft::custom_data(&disk).unwrap_or_default();
            let mut entries = match data.remove(&DISK_STORE_KEY.into()) {
                Some(Tag::List(list)) => list,
                _ => Vec::new(),
            };
            let at = entries.iter().position(|tag| {
                matches!(tag, Tag::Compound(e) if matches!(e.get(&"k".into()), Some(Tag::String(s)) if s.to_string().ok().as_deref() == Some(key.as_str())))
            });
            let put = (left as u64).min(disk_room(cap, used, types, at.is_some(), pass));
            if put == 0 {
                continue;
            }
            match at {
                Some(i) => {
                    if let Tag::Compound(e) = &mut entries[i] {
                        let n = match e.get(&"n".into()) {
                            Some(Tag::Long(v)) => (*v).max(0) as u64,
                            Some(Tag::Int(v)) => (*v).max(0) as u64,
                            _ => 0,
                        };
                        e.insert("n".into(), Tag::Long((n + put) as i64));
                    }
                }
                None => {
                    let mut e = Compound::new();
                    e.insert("k".into(), Tag::String(key.as_str().into()));
                    e.insert("n".into(), Tag::Long(put as i64));
                    e.insert("s".into(), Tag::Compound(proto_nbt.clone()));
                    entries.push(Tag::Compound(e));
                }
            }
            data.insert(DISK_STORE_KEY.into(), Tag::List(entries));
            let mut patch = Compound::new();
            patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
            let mut d = disk.clone();
            if d.apply_components(&patch).is_ok() && be_set(host, entity, slot, Some(d)) {
                left -= put as u32;
            }
        }
    }
    left
}

/// 1.43.0: puts up to `n` of `stack` into the storage disc `disk` (the Interfaz de discos
/// filling a disc from the network). The new disc and how many went in.
pub(crate) fn disk_add(host: &dyn Host, disk: &ItemStack, stack: &ItemStack, n: u32) -> Option<(ItemStack, u32)> {
    let key = stack_key(host, stack)?;
    let cap = disk_capacity(&disk.item().id(host));
    if cap == 0 || n == 0 {
        return None;
    }
    let proto_nbt = keep_count(stack.clone(), 1).and_then(|one| one.to_nbt(host))?;
    let (types, used) = disk_usage(disk);
    let mut data = crate::autocraft::custom_data(disk).unwrap_or_default();
    let mut entries = match data.remove(&DISK_STORE_KEY.into()) {
        Some(Tag::List(list)) => list,
        _ => Vec::new(),
    };
    let at = entries.iter().position(|tag| {
        matches!(tag, Tag::Compound(e) if matches!(e.get(&"k".into()), Some(Tag::String(s)) if s.to_string().ok().as_deref() == Some(key.as_str())))
    });
    let put = (n as u64).min(disk_room(cap, used, types, at.is_some(), 1));
    if put == 0 {
        return None;
    }
    match at {
        Some(i) => {
            if let Tag::Compound(e) = &mut entries[i] {
                let old = match e.get(&"n".into()) {
                    Some(Tag::Long(v)) => (*v).max(0) as u64,
                    Some(Tag::Int(v)) => (*v).max(0) as u64,
                    _ => 0,
                };
                e.insert("n".into(), Tag::Long((old + put) as i64));
            }
        }
        None => {
            let mut e = Compound::new();
            e.insert("k".into(), Tag::String(key.as_str().into()));
            e.insert("n".into(), Tag::Long(put as i64));
            e.insert("s".into(), Tag::Compound(proto_nbt));
            entries.push(Tag::Compound(e));
        }
    }
    data.insert(DISK_STORE_KEY.into(), Tag::List(entries));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut d = disk.clone();
    d.apply_components(&patch).ok()?;
    Some((d, put as u32))
}

/// 1.15.4: a stack of one of `item` the sources hold (drives included), for the exporters.
/// 1.16.0: only the discs of Unidades de Disco are storage; any other source is ignored.
pub(crate) fn find_proto(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], item: ItemKey) -> Option<ItemStack> {
    for (s, cfg) in crate::rscfg::ordered(&*host, level, sources) {
        if !cfg.can_extract() {
            continue;
        }
        let list = if s.kind == SRC_DRIVE {
            drive_contents(host, level, s.pos)
        } else if crate::rsextra::is_external(&s) {
            crate::rsextra::external_contents(host, level, s.pos)
        } else {
            continue;
        };
        for (_, proto, _) in list {
            if proto.item() == item {
                return Some(proto);
            }
        }
    }
    None
}

/// Everything the sources hold, added up: (key → prototype, total).
pub(crate) fn aggregate(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source]) -> BTreeMap<String, (ItemStack, u64)> {
    let mut map: BTreeMap<String, (ItemStack, u64)> = BTreeMap::new();
    // 1.16.0: the discs only (chests, barrels, hoppers and helpers are never read); 1.17.0:
    // and the inventories of the Almacenamientos externos. 1.43.0: not a storage its redstone
    // mode turns off.
    // 2.1.2: an inventory two external storages reach counts once.
    let mut seen: Vec<[i32; 3]> = Vec::new();
    for (s, cfg) in crate::rscfg::ordered(&*host, level, sources) {
        if !cfg.visible() {
            continue;
        }
        let list = if s.kind == SRC_DRIVE {
            drive_contents(host, level, s.pos)
        } else if crate::rsextra::is_external(&s) {
            match crate::rsextra::external_target(host, level, s.pos) {
                Some(t) if !seen.contains(&t) => {
                    seen.push(t);
                    crate::rsextra::external_contents(host, level, s.pos)
                }
                _ => continue,
            }
        } else {
            continue;
        };
        for (key, proto, n) in list {
            map.entry(key).or_insert((proto, 0)).1 += n;
        }
    }
    map
}

/// The list shown: the most plentiful `max` items, in key order.
pub fn build_list(map: BTreeMap<String, (ItemStack, u64)>, max: usize) -> (Vec<Listed>, bool) {
    let mut all: Vec<Listed> = map.into_iter().map(|(key, (proto, count))| Listed { key, proto, count, craft: false }).collect();
    let truncated = all.len() > max;
    if truncated {
        all.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
        all.truncate(max);
        all.sort_by(|a, b| a.key.cmp(&b.key));
    }
    (all, truncated)
}

/// Takes up to `amount` of `proto` out of the sources: what came out.
pub(crate) fn extract(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], proto: &ItemStack, amount: u32) -> u32 {
    let mut got = 0u32;
    // 1.43.0: as in RS 2, by priority, and only from storages whose access mode and
    // redstone mode let it.
    for (s, cfg) in crate::rscfg::ordered(&*host, level, sources) {
        if got >= amount {
            break;
        }
        if !cfg.can_extract() {
            continue;
        }
        if s.kind == SRC_DRIVE {
            got += drive_extract(host, level, s.pos, proto, amount - got);
        } else if crate::rsextra::is_external(&s) {
            got += crate::rsextra::external_extract(host, level, s.pos, proto, amount - got);
        }
    }
    got
}

/// Puts `stack` in storage (never in helpers or hoppers): first where the same item is,
/// then anywhere. What did not fit. 1.15.0: also writes into Unidades de Disco.
pub(crate) fn insert(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], stack: ItemStack) -> Option<ItemStack> {
    let mut left = stack.count();
    let id = stack.item().id(&*host);
    // 1.43.0: as in RS 2, by priority (equal: discs first, then external storages), only
    // where the access mode, the filter and the redstone mode let it; a storage that voids
    // its excess destroys what of its items it can't take.
    let mut order = crate::rscfg::ordered(&*host, level, sources);
    // 2.5.0: by the insert priority (RS 2 keeps it apart from the extract one).
    order.sort_by_key(|(s, c)| (std::cmp::Reverse(c.prio), crate::rsextra::is_external(s)));
    for (s, cfg) in order {
        if left == 0 {
            break;
        }
        let key = key_for(&*host, &cfg.filter, Some(&stack));
        if !cfg.can_insert_key(&id, key.as_deref()) {
            continue;
        }
        if s.kind == SRC_DRIVE {
            left = drive_insert(host, level, s.pos, stack.clone(), left);
        } else if crate::rsextra::is_external(&s) {
            left = crate::rsextra::external_insert(host, level, s.pos, &stack, left);
        }
        if left > 0 && cfg.voids_key(&id, key.as_deref()) {
            left = 0;
        }
    }
    // 1.16.0: never into chests or other inventories: what the discs can't take is left over.
    if left == 0 {
        None
    } else if left == stack.count() {
        Some(stack)
    } else {
        keep_count(stack, left)
    }
}

pub(crate) fn keep_count(stack: ItemStack, keep: u32) -> Option<ItemStack> {
    if keep == 0 {
        return None;
    }
    let mut s = stack;
    s.set_count(keep).ok()?;
    Some(s)
}

/// 2.1.7: the player's inventory index (`Inventory`'s numbers: 0..9 the hotbar, 9..36 the main
/// inventory) of menu slot `slot` of a block menu with `container_slots` slots of its own, which
/// lists the 27 main slots and then the hotbar. None for the block's own slots and past the menu.
pub fn quick_move_inventory_index(container_slots: usize, slot: usize) -> Option<usize> {
    let n = slot.checked_sub(container_slots)?;
    match n {
        0..27 => Some(9 + n),
        27..36 => Some(n - 27),
        _ => None,
    }
}

/// 2.1.7: what a shift-click into the network did to a stack of `count`, with `left` of it
/// not taken by the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickMove {
    /// All of it stored: the slot ends empty.
    All,
    /// This many stay in the slot.
    Rest(u32),
    /// The network took nothing: the slot keeps the whole stack.
    Nothing,
}

pub fn quick_move_outcome(count: u32, left: u32) -> QuickMove {
    match left {
        0 => QuickMove::All,
        n if n >= count => QuickMove::Nothing,
        n => QuickMove::Rest(n),
    }
}

/// How many a grid click takes.
pub fn take_amount(mode: u32, max_stack: u32, available: u64) -> u32 {
    let full = (max_stack.max(1) as u64).min(available) as u32;
    match mode {
        MODE_HALF => full.div_ceil(2),
        _ => full,
    }
}

/// Runs a grid action against the listing; Some(stack taken) or None.
fn run_take(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], listing: &[Listed], version: u8, mode: u32, index: u32) -> Option<ItemStack> {
    if index == EMPTY_CELL {
        return None;
    }
    if version_of(listing.iter().map(|l| l.key.as_str())) != version {
        return None;
    }
    let entry = listing.get(index as usize)?;
    let max = host.max_stack_size(entry.proto.item()).unwrap_or(64);
    let want = take_amount(mode, max, entry.count);
    if want == 0 {
        return None;
    }
    let got = extract(host, level, sources, &entry.proto, want);
    keep_count(entry.proto.clone(), got)
}

/// Marks the listed items a pattern makes and adds the ones storage has none of (count 0),
/// then puts the list back in key order.
pub fn add_craftables(items: &mut Vec<Listed>, outputs: Vec<(String, ItemStack)>) {
    for (key, proto) in outputs {
        match items.iter_mut().find(|l| l.key == key) {
            Some(l) => l.craft = true,
            None => items.push(Listed { key, proto, count: 0, craft: true }),
        }
    }
    items.sort_by(|a, b| a.key.cmp(&b.key));
}

/// The list as the grid shows it: what storage holds (up to the panel's types) plus what the
/// autocrafters in range can make. (items, truncated, patterns in range)
pub(crate) fn full_listing(host: &mut dyn ServerHost, level: LevelRef, key: &Key, sources: &[Source], ups: PanelUps, time: i64) -> (Vec<Listed>, bool, usize) {
    let (mut items, truncated) = build_list(aggregate(host, level, sources), ups.max_types());
    // 1.16.0: the patterns of the panel's cable network (no radius).
    let net = crate::rsnet::network_of(&*host, level, key, time);
    let pats = crate::autocraft::net_patterns(&net, time);
    let n = pats.len();
    add_craftables(&mut items, pats.into_iter().map(|(_, p)| (p.out_key.clone(), p.proto_out())).collect());
    (items, truncated, n)
}

fn spend_op(key: &Key, time: i64, ops: u32) -> bool {
    with(&SPENT, |m| {
        let e = m.entry(key.clone()).or_insert((time, 0));
        if e.0 != time {
            *e = (time, 0);
        }
        if e.1 >= ops {
            false
        } else {
            e.1 += 1;
            true
        }
    })
}

/// The upgrades in a panel's upgrade slots. RS 2 panels have no range upgrades; kept for
/// signature compatibility only.
pub(crate) fn panel_ups(_host: &dyn Host, _items: &[Option<ItemStack>], _crafting: bool) -> PanelUps {
    PanelUps
}

/// The importer's / exporter's own buffer (they keep theirs).
#[allow(dead_code)]
pub(crate) fn energy_of(nbt: &Compound) -> i32 {
    read_int(nbt, "energy").max(0)
}

#[allow(dead_code)]
pub(crate) fn set_energy(nbt: &mut Compound, v: i32) {
    nbt.insert("energy".into(), Tag::Int(v.max(0)));
}

/// Whether the panel had electricity at its last check (saved as `con_energia`).
pub(crate) fn powered(nbt: &Compound) -> bool {
    read_int(nbt, "con_energia") != 0
}

// ------------------------------------------------------------------------ crafting

fn matrix_input(items: &[Option<ItemStack>]) -> RecipeInput {
    RecipeInput::Crafting {
        width: 3,
        height: 3,
        slots: MATRIX.map(|i| items.get(i).cloned().flatten().filter(|s| s.count() > 0)).collect(),
    }
}

/// The recipe the matrix makes now (the game's crafting recipes, data packs included).
pub(crate) fn craft_match(host: &dyn Host, level: LevelRef, items: &[Option<ItemStack>]) -> Option<RecipeMatch> {
    if !MATRIX.clone().any(|i| items.get(i).and_then(Option::as_ref).is_some_and(|s| s.count() > 0)) {
        return None;
    }
    let id = Identifier::parse("minecraft:crafting").ok()?;
    let m = level.recipe_for(host, &id, &matrix_input(items)).ok().flatten()?;
    (m.output.count() > 0).then_some(m)
}

/// The result as SNBT for the client ("" for none).
fn output_snbt(host: &dyn Host, level: LevelRef, items: &[Option<ItemStack>]) -> String {
    let Some(m) = craft_match(host, level, items) else { return String::new() };
    let Some(nbt) = m.output.to_nbt(host) else { return String::new() };
    let mut out = String::new();
    snbt_compound(&nbt, &mut out);
    out
}

/// Crafts once: takes one of each matrix item (leaving the recipe's remainders), refills the
/// emptied cells from storage with the same item, and returns the result. Remainders that
/// don't fit in their cell go to storage, else to `player`.
fn craft_once(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], items: &mut [Option<ItemStack>], player: Option<PlayerRef>) -> Option<ItemStack> {
    let m = craft_match(&*host, level, items)?;
    let mut extra: Vec<ItemStack> = Vec::new();
    for (k, slot) in MATRIX.enumerate() {
        let Some(st) = items.get_mut(slot).and_then(Option::take) else { continue };
        let proto = keep_count(st.clone(), 1);
        items[slot] = st.shrink(1);
        if let Some(r) = m.remainders.get(k).cloned().flatten().filter(|r| r.count() > 0) {
            if items[slot].is_none() {
                items[slot] = Some(r);
            } else {
                extra.push(r);
            }
        }
        if items[slot].is_none()
            && let Some(p) = proto
            && extract(host, level, sources, &p, 1) == 1
        {
            items[slot] = Some(p);
        }
    }
    for r in extra {
        if let Some(left) = insert(host, level, sources, r)
            && let Some(pl) = player
        {
            let _ = pl.give_stack(host, left);
        }
    }
    Some(m.output)
}

/// Most crafts one shift-click makes: a stack of the result.
pub fn max_crafts(per_craft: u32, max_stack: u32) -> u32 {
    (max_stack.max(1) / per_craft.max(1)).clamp(1, 64)
}

/// Shift-click on the output: crafts up to a stack into the player's inventory. How many
/// crafts were made (the caller pays for them).
fn craft_max(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], items: &mut [Option<ItemStack>], player: PlayerRef) -> u32 {
    let Some(first) = craft_match(&*host, level, items) else { return 0 };
    let max = host.max_stack_size(first.output.item()).unwrap_or(64);
    let n = max_crafts(first.output.count(), max);
    let mut made: Option<ItemStack> = None;
    let mut done = 0;
    for _ in 0..n {
        let Some(out) = craft_once(host, level, sources, items, Some(player)) else { break };
        done += 1;
        match &mut made {
            Some(m) if m.is_stackable_with(&out) && m.count() + out.count() <= 99 => {
                let _ = m.grow(out.count());
            }
            Some(_) => {
                let _ = player.give_stack(host, out);
            }
            None => made = Some(out),
        }
    }
    if let Some(m) = made {
        let _ = player.give_stack(host, m);
    }
    done
}

/// 1.14.0: the «Codificar» button: the matrix's recipe written into one blank pattern
/// (slot 14), the encoded pattern put in slot 15. The matrix keeps its items. Whether it did.
fn encode(host: &mut dyn ServerHost, level: LevelRef, items: &mut [Option<ItemStack>], proc_out: Option<Vec<Option<ItemStack>>>) -> bool {
    if items.len() < CRAFT_SLOTS || items[SLOT_ENCODED].is_some() {
        return false;
    }
    let Some(blank) = items[SLOT_BLANK].clone() else { return false };
    let blank_id = blank.item().id(&*host);
    // 1.15.3: a Disco de Patrones in the blank slot takes the pattern directly.
    let to_disk = blank_id == crate::autocraft::DISK;
    // 1.15.4: a blank Patrón de Procesado always encodes a processing pattern.
    let force_processing = (blank_id == crate::autocraft::PATTERN_PROCESSING && !crate::autocraft::has_pattern(&blank)) || proc_out.is_some();
    let blank_ok = blank_id == crate::autocraft::PATTERN_BLANK || to_disk || (blank_id == crate::autocraft::PATTERN_PROCESSING && !crate::autocraft::has_pattern(&blank));
    if !blank_ok || blank.count() == 0 {
        return false;
    }
    let inputs: Vec<Option<ItemStack>> = MATRIX.map(|i| items[i].clone().and_then(|st| keep_count(st, 1))).collect();
    let recipe = if force_processing { None } else { craft_match(&*host, level, items) };
    // 1.39.0: in processing mode the outputs are the ghost cells (the first one is the result).
    let chosen = proc_out.as_ref().and_then(|v| v.iter().flatten().next().cloned());
    if proc_out.is_some() && chosen.is_none() {
        return false;
    }
    let encoded = match recipe {
        _ if chosen.is_some() => chosen.as_ref().and_then(|out| crate::autocraft::encode_processing_pattern(&*host, &inputs, out)),
        Some(m) => crate::autocraft::encode_pattern(&*host, &inputs, &m.output),
        // 1.15.3: no crafting recipe: a processing pattern when the matrix is one item the
        // fundidor or triturador can process (before, processing patterns could not be made).
        None => processing_output(&*host, &inputs).and_then(|out| crate::autocraft::encode_processing_pattern(&*host, &inputs, &out)),
    };
    let Some(encoded) = encoded else { return false };
    if to_disk {
        let Some(disk) = crate::autocraft::disk_add_pattern(&*host, blank, &encoded) else { return false };
        items[SLOT_BLANK] = Some(disk);
    } else {
        items[SLOT_ENCODED] = Some(encoded);
        items[SLOT_BLANK] = blank.shrink(1);
    }
    true
}

/// 2.6.0: the stonecutter / smithing table pattern of the matrix cells `mode` uses, making
/// `out` (the chosen stonecutter result, the smithing table's result), into the blank pattern
/// or the pattern disc. Whether it did.
fn encode_special(host: &mut dyn ServerHost, items: &mut [Option<ItemStack>], mode: i32, out: Option<ItemStack>) -> bool {
    let Some(out) = out else { return false };
    if items.len() < CRAFT_SLOTS || items[SLOT_ENCODED].is_some() {
        return false;
    }
    let Some(blank) = items[SLOT_BLANK].clone() else { return false };
    let blank_id = blank.item().id(&*host);
    let to_disk = blank_id == crate::autocraft::DISK;
    if !(blank_id == crate::autocraft::PATTERN_BLANK || to_disk) || blank.count() == 0 {
        return false;
    }
    let inputs: Vec<Option<ItemStack>> = MATRIX.map(|i| if mode_uses(mode, i) { items[i].clone().and_then(|st| keep_count(st, 1)) } else { None }).collect();
    if inputs.iter().all(Option::is_none) {
        return false;
    }
    let special = if mode == PM_STONE { crate::autocraft::SPECIAL_STONECUTTER } else { crate::autocraft::SPECIAL_SMITHING };
    let Some(encoded) = crate::autocraft::encode_special_pattern(&*host, &inputs, &out, special) else { return false };
    if to_disk {
        let Some(disk) = crate::autocraft::disk_add_pattern(&*host, blank, &encoded) else { return false };
        items[SLOT_BLANK] = Some(disk);
    } else {
        items[SLOT_ENCODED] = Some(encoded);
        items[SLOT_BLANK] = blank.shrink(1);
    }
    true
}

/// 1.15.3: what the fundidor (or else the triturador) makes from the matrix, when every
/// filled cell holds the same item.
fn processing_output(host: &dyn Host, inputs: &[Option<ItemStack>]) -> Option<ItemStack> {
    let filled: Vec<&ItemStack> = inputs.iter().flatten().collect();
    let first = filled.first()?;
    let id = first.item().id(host);
    if filled.iter().any(|s| s.item().id(host) != id) {
        return None;
    }
    let n = filled.len() as u32;
    let (out_id, per) = (crate::logic::smelt_result(&id)?, 1);
    let key = host.item_key(&Identifier::parse(out_id).ok()?)?;
    ItemStack::new(key, (per * n).max(1))
}

/// The clear button: the matrix into storage; what doesn't fit to the player.
pub(crate) fn clear_matrix(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], items: &mut [Option<ItemStack>], player: Option<PlayerRef>) {
    for slot in MATRIX {
        let Some(st) = items.get_mut(slot).and_then(Option::take) else { continue };
        if let Some(left) = insert(host, level, sources, st) {
            match player {
                Some(p) => {
                    if p.give_stack(host, left.clone()).is_err() {
                        items[slot] = Some(left);
                    }
                }
                None => items[slot] = Some(left),
            }
        }
    }
}

pub fn drive_container() -> ModContainer {
    ModContainer {
        slots: DRIVE_SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: vec![],
        outputs: vec![],
        menu: Some(DRIVE_MENU.into()), ..Default::default() }
}

pub struct Drive;
/// 1.15.4: the Drive's menu part (a separate type from its block entity part).
pub struct DriveMenu;

/// 1.15.4: live drives (heard from in the last seconds), for the Controller.
pub(crate) static DRIVES: Mutex<Option<HashMap<Key, i64>>> = Mutex::new(None);

/// Drive menu data slots (`menu/drive_almacen.json`): each value stays under 2^15, so the
/// item counts travel split in two.
pub const DD_DISKS: usize = 0;
pub const DD_USED_HI: usize = 1;
pub const DD_USED_LO: usize = 2;
pub const DD_CAP_HI: usize = 3;
pub const DD_CAP_LO: usize = 4;
pub const DD_TYPES: usize = 5;
/// 1.43.0: RS 2's storage settings (redstone, access, void, priority, filter mode, off).
pub const DD_RS: usize = 6;

fn split15(v: u64) -> (i32, i32) {
    let v = v.min((1u64 << 30) - 1);
    ((v >> 15) as i32, (v & 0x7FFF) as i32)
}

fn join15(hi: i32, lo: i32) -> u64 {
    ((hi.max(0) as u64) << 15) | (lo.max(0) as u64 & 0x7FFF)
}

/// Short counts: 950, 1,2k, 64k.
#[allow(dead_code)] // 2.6.6: RS 3.5 shows the amounts only in the progress bar tooltip
pub(crate) fn short_count(n: u64) -> String {
    if n < 1000 {
        n.to_string()
    } else if n < 10_000 {
        format!("{},{}k", n / 1000, (n % 1000) / 100)
    } else {
        format!("{}k", n / 1000)
    }
}

pub(crate) fn is_storage_disk_id(id: &str) -> bool {
    disk_capacity(id) > 0 || crate::fluidos::is_fluid_disk(id)
}

#[mod_api::horizon_part]
impl MenuPart for DriveMenu {
    /// Only storage disks go in the drive, one per slot.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if matches!(event.container, MenuContainer::Main) {
            if !is_storage_disk_id(&event.stack.item().id(host)) {
                event.may_place = false;
            }
            event.max_stack = 1;
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for Drive {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
    /// 1.43.0: remembers which Drive the player opens (its filter list).
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if let Some(no) = crate::rs2::guard_open(host, click) {
            return Some(no);
        }
        if click.side == LogicalSide::Server {
            crate::rscfg::remember_open(click.player, click.dimension.key().id().to_string(), click.pos);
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
}

/// 1.19.0: Refined Storage's Disk Drive screen (textures/gui/rs/disk_drive.png, MIT): the eight
/// disks two by four at (61, 54), the inventory at y 141.
/// 2.6.6: as RS 3.5's `DiskDriveScreen` / `StorageBlockScreen` (`AbstractProgressStorageScreen`,
/// 176 × 223): «Disks» at (60, 42), the `ProgressBarWidget` (18 × 72) at (98, 53) on the Drive and
/// (79, 53) on a storage block (`storage.png`), «Inventory» at 129, and the side buttons left of
/// the panel (the screen is [`STORE_X`] wider on the left for them).
pub const DRIVE_W: f32 = 176.0;
pub const DRIVE_H: f32 = 223.0;
/// 2.6.6: the room on the left for RS 3.5's side buttons.
pub const STORE_X: f32 = crate::rscfg::SIDE_X;
const DRIVE_SLOT0: [f32; 2] = [61.0, 54.0];
const DRIVE_SLOTS_RECT: [f32; 4] = [60.0, 53.0, 36.0, 72.0];
const DRIVE_INV_Y: f32 = 141.0;
const DRIVE_TEX: &str = "refined_storage_horizon:gui/rs/disk_drive";
const STORAGE_TEX: &str = "refined_storage_horizon:gui/rs/storage";

/// 2.6.6: the progress bar (RS 3.5's `ProgressBarWidget` at `progressWidgetX`, 53).
pub(crate) fn store_bar(disks: bool) -> [f32; 4] {
    [if disks { 98.0 } else { 79.0 }, 53.0, 18.0, 72.0]
}

/// 2.6.6: RS 3.5's progress bar tooltip: «Stored: 468 / 65,536 (0%)» (no capacity: «Stored: 468»).
pub(crate) fn store_bar_tip(d: &[i32]) -> String {
    let g = |i: usize| d.get(i).copied().unwrap_or(0);
    let used = join15(g(DD_USED_HI), g(DD_USED_LO));
    let cap = join15(g(DD_CAP_HI), g(DD_CAP_LO));
    if cap == 0 {
        return tr!("rsh.stored_no_capacity", thousands(used));
    }
    let pct = (used as u128 * 100 / cap as u128) as u64;
    tr!("rsh.stored_of", thousands(used), thousands(cap), pct)
}

fn drive_slot_pos(i: usize) -> [f32; 2] {
    [DRIVE_SLOT0[0] + (i % 2) as f32 * 18.0, DRIVE_SLOT0[1] + (i / 2) as f32 * 18.0]
}

#[mod_api::horizon_part]
impl BlockEntityPart for Drive {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// Once a second: tell the network it is there and fill the menu's numbers.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let time = level.game_time(&*host).unwrap_or(0);
        let phase = (pos[0] * 3 + pos[2] * 7 + pos[1]).rem_euclid(20) as i64;
        if (time + phase).rem_euclid(5) == 0 {
            crate::rscfg::publish_filter(&(dim.clone(), pos), &event.entity.nbt, true, time);
        }
        // 2.6.6: what RS 3.5's Priority screen set for this Drive.
        let applied = crate::rsui::apply_settings(&dim, pos, &mut event.entity.nbt);
        if (time + phase).rem_euclid(20) != 0 && !applied {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        with(&DRIVES, |m| {
            m.insert((dim.clone(), pos), time);
        });
        let net = crate::rsnet::network(&*host, level, &dim, pos, time);
        let online = crate::rsnet::active(&net, time);
        crate::rsnet::show_active(host, level, pos, online);
        // 1.21.0: each disc's LED, as in RS.
        let states: Vec<i32> = (0..DRIVE_SLOTS)
            .map(|i| match event.entity.items.get(i).and_then(|s| s.as_ref()) {
                None => 0,
                Some(stack) => {
                    let id = stack.item().id(&*host);
                    let c = disk_capacity(&id);
                    if c > 0 {
                        crate::visual::disc_state(disk_usage(stack).1, c, online)
                    } else {
                        let fc = crate::fluidos::fluid_capacity(&id);
                        let fu: u64 = crate::fluidos::entries(stack).iter().map(|(_, n)| n).sum();
                        crate::visual::disc_state(fu, fc, online)
                    }
                }
            })
            .collect();
        let look_changed = crate::visual::set(host, pos, &mut event.entity.nbt, crate::visual::pack_discs(&states));
        let (mut disks, mut used, mut cap, mut types) = (0u64, 0u64, 0u64, 0u64);
        for stack in event.entity.items.iter().take(DRIVE_SLOTS).flatten() {
            let id = stack.item().id(&*host);
            let c = disk_capacity(&id);
            if c == 0 {
                // 2.1.3: fluid discs count too (millibuckets, as the storage blocks show them).
                let fc = crate::fluidos::fluid_capacity(&id);
                if fc == 0 {
                    continue;
                }
                let e = crate::fluidos::entries(stack);
                disks += 1;
                cap += fc;
                used += e.iter().map(|(_, n)| n).sum::<u64>();
                types += e.len() as u64;
                continue;
            }
            let (t, n) = disk_usage(stack);
            disks += 1;
            cap += c;
            used += n;
            types += t;
        }
        let (uh, ul) = split15(used);
        let (ch, cl) = split15(cap);
        let mut data = vec![disks as i32, uh, ul, ch, cl, types.min(32767) as i32];
        data.extend(crate::rscfg::store_data(&*host, level, pos, &event.entity.nbt));
        if event.entity.data != data {
            event.entity.data = data;
        } else if !look_changed && !applied {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        crate::visual::update_tag(&event.entity.nbt)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        crate::visual::draw_drive(host, event);
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            height: DRIVE_H,
            width: STORE_X + DRIVE_W,
            slots: crate::slots_of((0..DRIVE_SLOTS).map(|i| { let p = drive_slot_pos(i); Some([STORE_X + p[0], p[1]]) }).collect()),
            inventory_y: DRIVE_INV_Y,
            inventory_x: STORE_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None, ..Default::default() })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        storage_screen_draw(host, &mut *event.draw, event.origin, event.data, tr!("rsh.disk_drive"), true);
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [event.at[0] - STORE_X, event.at[1]];
        crate::rscfg::store_click(event.data, DD_RS, at, event.right, crate::rscfg::prio_target(_host), DRIVE_MENU)
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if !crate::rscfg::handle(event.context.id, &mut event.entity.nbt) {
            crate::rscfg::handle_filter(&*host, event.context.id, &mut event.entity.nbt, event.carried.as_ref());
        }
    }

    fn screen_tooltip(&self, _host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let start = event.lines.len();
        #[allow(clippy::redundant_closure_call)]
        (|| {
        let at = [event.at[0] - STORE_X, event.at[1]];
        let tip = crate::rscfg::store_tooltip(event.data, DD_RS, at, crate::rscfg::prio_target(_host));
        if !tip.is_empty() {
            event.lines.extend(tip);
        } else if inside(store_bar(true), at) {
            // 2.4.2: RS 2's one line: «Stored: 468 / 65,536 (0%)».
            event.lines.push(store_bar_tip(event.data));
        } else if inside(DRIVE_SLOTS_RECT, at) {
            event.lines.push(tr!("rsh.1k_4k_16k_64k_storage_disks").into());
        }
    })();
        crate::almacen::compact_tip(_host, &mut event.lines, start);
    }
}


/// 1.43.0: the Drive's screen, shared with the storage blocks (`disks` false: no disc slots).
/// 2.6.6: RS 3.5's layout: `origin` is the screen's corner, the panel starts [`STORE_X`] right.
pub(crate) fn storage_screen_draw(_host: &dyn ClientHost, draw: &mut dyn DrawContext, origin: [f32; 2], d: &[i32], title: &str, disks_shown: bool) {
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let o = [origin[0] + STORE_X, origin[1]];
        let tex = draw.sprite(if disks_shown { DRIVE_TEX } else { STORAGE_TEX }, [0.0, 0.0, DRIVE_W, DRIVE_H], [o[0], o[1], DRIVE_W, DRIVE_H], None);
        let tex = tex || (!disks_shown && draw.sprite(DRIVE_TEX, [0.0, 0.0, DRIVE_W, DRIVE_H], [o[0], o[1], DRIVE_W, DRIVE_H], None) && {
            // An older resource pack without storage.png: the Drive's, its disc slots covered.
            draw.fill([o[0] + 60.0, o[1] + 53.0, 36.0, 72.0], 0xFFC6_C6C6);
            true
        });
        if !tex {
            machine_frame(draw, o, DRIVE_W, DRIVE_H, "");
            if disks_shown {
                for i in 0..DRIVE_SLOTS {
                    let p = drive_slot_pos(i);
                    draw_slot(draw, o[0] + p[0], o[1] + p[1]);
                }
            }
            player_slots(draw, [o[0], o[1] + DRIVE_INV_Y - 84.0]);
            for k in 0..9 {
                draw_slot(draw, o[0] + 8.0 + 18.0 * k as f32, o[1] + 20.0);
            }
        }
        crate::rscfg::title(draw, o, title);
        if disks_shown {
            draw.text(tr!("rsh.disks_label"), [o[0] + 60.0, o[1] + 42.0], crate::rscfg::TEXT_DARK, false);
        }
        let used = join15(g(DD_USED_HI), g(DD_USED_LO));
        let cap = join15(g(DD_CAP_HI), g(DD_CAP_LO));
        let frac = if cap == 0 { 0.0 } else { (used as f64 / cap as f64).clamp(0.0, 1.0) as f32 };
        let b = store_bar(disks_shown);
        crate::rscfg::progress_bar(draw, [o[0] + b[0], o[1] + b[1], b[2], b[3]], frac);
        crate::rscfg::store_draw(_host, draw, o, d, DD_RS);
        crate::rscfg::inventory_label(draw, o, DRIVE_INV_Y - 12.0);
}


pub(crate) fn machine_frame(draw: &mut dyn DrawContext, o: [f32; 2], w: f32, h: f32, title: &str) {
    panel_bg(draw, o[0], o[1], w, h);
    text_fit(draw, title, [o[0] + 8.0, o[1] + 6.0], w - 16.0, 0xFF40_4040, false);
}


#[allow(dead_code)]
pub(crate) fn usage_bar(draw: &mut dyn DrawContext, r: [f32; 4], frac: f32) {
    draw.fill(r, 0xFF37_3737);
    draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF8B_8B8B);
    let w = ((r[2] - 2.0) * frac).round();
    if w > 0.0 {
        let c = if frac > 0.9 { 0xFFE0_5050 } else if frac > 0.7 { 0xFFE0_B040 } else { 0xFF3C_C8F0 };
        draw.fill([r[0] + 1.0, r[1] + 1.0, w, r[3] - 2.0], c);
    }
}

pub(crate) fn player_slots(draw: &mut dyn DrawContext, o: [f32; 2]) {
    for r in 0..3 {
        for c in 0..9 {
            draw_slot(draw, o[0] + 8.0 + c as f32 * 18.0, o[1] + 84.0 + r as f32 * 18.0);
        }
    }
    for c in 0..9 {
        draw_slot(draw, o[0] + 8.0 + c as f32 * 18.0, o[1] + 142.0);
    }
}

/// 1.19.1: short tooltips. Keeps the title and the first whole sentences of what was added
/// from `start` (the grey hints, «§8», are left for Shift), wrapped at [`TIP_CHARS`] without
/// cutting words; holding Shift shows everything.
pub const TIP_CHARS: usize = 44;
/// Most wrapped lines the short view shows (the first sentence always shows whole).
pub const TIP_LINES: usize = 4;

pub(crate) fn compact_tip(host: &dyn ClientHost, lines: &mut Vec<String>, start: usize) {
    if lines.len() <= start {
        return;
    }
    let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
    let added: Vec<String> = lines.drain(start..).collect();
    lines.extend(compact_lines(added, shift, true));
}

/// The leading colour codes of a line («§7») and the text after them.
fn split_codes(s: &str) -> (String, String) {
    let mut codes = String::new();
    let mut it = s.chars().peekable();
    while it.peek() == Some(&'§') {
        codes.push(it.next().unwrap_or('§'));
        if let Some(c) = it.next() {
            codes.push(c);
        }
    }
    (codes, it.collect())
}

/// Visible characters of `s` (colour codes left out).
fn visible_len(s: &str) -> usize {
    s.chars().count().saturating_sub(2 * s.matches('§').count())
}

/// Tooltip lines joined back into sentences: a line carries on into the next one of the same
/// colour when it ends in «:», or when it has no closing stop and the next starts in lower case
/// or with «(».
fn join_sentences(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    let mut prev_codes = String::new();
    for l in lines {
        let (codes, text) = split_codes(l);
        let first = text.trim_start().chars().next();
        let continues = first.is_some_and(|c| c.is_lowercase() || c == '(');
        if open && codes == prev_codes && let Some(last) = out.last_mut() {
            let ends = last.trim_end().chars().last();
            if ends == Some(':') || continues {
                last.push(' ');
                last.push_str(text.trim());
                open = !matches!(text.trim_end().chars().last(), Some('.' | '!' | '?' | '…'));
                continue;
            }
        }
        out.push(l.clone());
        open = !matches!(text.trim_end().chars().last(), Some('.' | '!' | '?' | '…'));
        prev_codes = codes;
    }
    out
}

/// `s` wrapped at [`TIP_CHARS`] visible characters on spaces, each piece keeping its colour.
fn wrap_line(s: &str) -> Vec<String> {
    if visible_len(s) <= TIP_CHARS {
        return vec![s.to_string()];
    }
    let (codes, text) = split_codes(s);
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        if !cur.is_empty() && visible_len(&cur) + 1 + visible_len(word) > TIP_CHARS {
            out.push(format!("{codes}{cur}"));
            cur.clear();
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        // A last scrap of a word or two goes back on the line before it.
        match out.last_mut() {
            Some(prev) if visible_len(&cur) <= 8 && visible_len(prev) + 1 + visible_len(&cur) <= TIP_CHARS + 8 => {
                prev.push(' ');
                prev.push_str(&cur);
            }
            _ => out.push(format!("{codes}{cur}")),
        }
    }
    out
}

/// The rule of [`compact_tip`]: `titled` keeps the first line as the title.
pub fn compact_lines(added: Vec<String>, shift: bool, titled: bool) -> Vec<String> {
    if shift {
        return added;
    }
    let mut out = Vec::new();
    let mut rest = added.into_iter();
    if titled && let Some(t) = rest.next() {
        out.push(t);
    }
    let rest: Vec<String> = rest.collect();
    let sentences = join_sentences(&rest);
    let mut shown = 0usize;
    let mut dropped = false;
    for sentence in &sentences {
        if sentence.starts_with("§8") {
            dropped = true;
            continue;
        }
        let wrapped = wrap_line(sentence);
        if shown > 0 && shown + wrapped.len() > TIP_LINES {
            dropped = true;
            break;
        }
        shown += wrapped.len();
        out.extend(wrapped);
    }
    if dropped {
        out.push(tr!("rsh.shift_more").into());
    }
    out
}

/// 1.19.1: `s` cut with «…» so it is at most `max_w` GUI pixels wide.
pub(crate) fn fit_text(draw: &mut dyn DrawContext, s: &str, max_w: f32) -> String {
    if draw.text_width(s) <= max_w {
        return s.to_string();
    }
    let mut t: String = s.to_string();
    while !t.is_empty() && draw.text_width(&format!("{t}…")) > max_w {
        t.pop();
    }
    format!("{}…", t.trim_end())
}

/// Draws `s` at `at`, cut to `max_w` pixels.
pub(crate) fn text_fit(draw: &mut dyn DrawContext, s: &str, at: [f32; 2], max_w: f32, argb: u32, shadow: bool) {
    let t = fit_text(draw, s, max_w);
    draw.text(&t, at, argb, shadow);
}

pub(crate) fn inside_rect(r: [f32; 4], at: [f32; 2]) -> bool {
    inside(r, at)
}

pub struct Panel;

#[mod_api::horizon_part]
impl BlockPart for Panel {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        if let Some(keep) = crate::rs2::guard_break(host, event.player, event.pos) {
            return Some(keep);
        }
        // 2.6.0: as in RS 2, the Portable Grid's item keeps its energy.
        if event.will_harvest {
            crate::bateria::carry_portable(host, event.player, event.pos);
        }
        None
    }
    /// Remembers which panel the player opens; the furnace template opens the menu.
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.side != LogicalSide::Server {
            return None;
        }
        let dim = click.dimension.key().id().to_string();
        // 1.28.0: a Gestor de seguridad with cards lets only their players in.
        if let Some(level) = host.level(&dim) {
            let time = level.game_time(&*host).unwrap_or(0);
            let net = crate::rsnet::network(&*host, level, &dim, click.pos, time);
            if !net.shape.security.is_empty() && !crate::rs2::allowed(host, level, &net, click.player) {
                if let Some(p) = host.player(click.player) {
                    say(host, p, trs!("rsh.the_security_manager_doesn_t_let_you_use"));
                }
                return Some(InteractionResult::Consume);
            }
        }
        with(&OPEN, |m| {
            m.insert(click.player, (dim, click.pos));
        });
        // Opened by hand: the normal distance rule again.
        with(&WIRELESS, |m| {
            m.remove(&click.player);
        });
        with(&OUT_OF_REACH, |s| {
            s.remove(&click.player);
        });
        None
    }

    /// 1.14.0: placing or removing a panel changes the cable networks.
    fn state_for_placement(&self, _level: &dyn LevelHost, _event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        None
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, crate::lang::text_of(&line));
}

#[mod_api::horizon_part]
impl BlockEntityPart for Panel {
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
        let id = block_id(&*host, level, pos).unwrap_or_default();
        let crafting = is_crafting(&id);
        // 1.30.0: the Rejilla portátil works as in RS 2: on its own, without cable or controller,
        // a Rejilla over the disc in its own slot.
        let portable = crate::rs2::is_portable(&id);
        let time = level.game_time(&*host).unwrap_or(0);
        let key: Key = (dim.clone(), pos);
        let slots = if crafting { CRAFT_SLOTS } else { SLOTS };
        if event.entity.items.len() < slots {
            event.entity.items.resize(slots, None);
        }
        // A disc in the hidden input (a shift-click, or 1.28/1.29's one-slot screen) moves to the
        // disc slot when that is empty, as RS 2's Portable Grid takes it.
        if portable
            && event.entity.items.len() == SLOTS
            && event.entity.items[crate::rs2::PORTABLE_DISK].is_none()
            && event.entity.items[SLOT_INPUT].as_ref().is_some_and(|d| is_storage_disk_id(&d.item().id(&*host)))
        {
            event.entity.items[crate::rs2::PORTABLE_DISK] = event.entity.items[SLOT_INPUT].take();
        }
        let mut nbt = std::mem::take(&mut event.entity.nbt);
        let mut changed = false;
        // 1.15.0: restore crafting jobs after restart (once per panel cold start).
        crate::autocraft::load_jobs_from_nbt(&*host, &key, &nbt, time);
        // 1.14.0: no battery any more (an old saved `energy` is dropped). 2.6.0: but the
        // Portable Grid's, RS 2's battery.
        if !portable && nbt.remove(&"energy".into()).is_some() {
            changed = true;
        }
        let ups = panel_ups(&*host, &event.entity.items, crafting);
        // 1.16.0: no radius and no interface mode: the panel works with the Unidades de Disco of its
        // cable network (Cable), powered by the network's controller.
        let flags_io = false;
        if read_int(&nbt, "importar") != 0 || read_int(&nbt, "exportar") != 0 {
            nbt.remove(&"importar".into());
            nbt.remove(&"exportar".into());
            changed = true;
        }
        let phase = (pos[0] * 7 + pos[2] * 13 + pos[1]).rem_euclid(100) as i64;
        let net = crate::rsnet::network_of(&*host, level, &key, time);

        // Electricity: once a second the idle cost through the controller (and at once when a
        // cable or block was placed or removed). No power: nothing works.
        let mut power = powered(&nbt);
        let net_changed = crate::energia::changed(&dim, pos);
        // 2.6.0: RS 2's redstone mode: a grid the signal turns off is inactive (greyed out,
        // no clicks) and uses no energy.
        let rs_ok = portable || read_int(&nbt, crate::rscfg::K_RS) == 0 || crate::rscfg::redstone_ok(&*host, level, pos, &nbt);
        if portable {
            // 2.6.0: RS 2's battery: with the option on, an empty Portable Grid is inactive.
            let want = !crate::bateria::portable_spends(&*host, &id) || crate::energia::stored(&nbt) >= crate::bateria::COST_EXTRACT as u64;
            if power != want {
                power = want;
                nbt.insert("con_energia".into(), Tag::Int(power as i32));
                changed = true;
            }
        } else if !rs_ok {
            if power {
                power = false;
                nbt.insert("con_energia".into(), Tag::Int(0));
                crate::rsnet::show_active(host, level, pos, false);
                changed = true;
            }
        } else if net_changed || (time + phase).rem_euclid(20) == 0 || (!power && (time + phase).rem_euclid(4) == 0 && read_int(&nbt, crate::rscfg::K_RS) != 0) {
            power = crate::rsnet::draw(host, level, &net, time, ups.idle_cost());
            let stored_k = (crate::rsnet::stored(host, level, &net, time) / 1000).min(32767) as i32;
            nbt.insert("con_energia".into(), Tag::Int(power as i32));
            nbt.insert("red_k".into(), Tag::Int(stored_k));
            crate::rsnet::show_active(host, level, pos, power);
            changed = true;
        }

        // The storage: the network's Unidades de Disco (the discs inside them).
        let sources = if portable { vec![Source { pos, kind: SRC_DRIVE }] } else { net.sources() };
        let rescan = read_sources(&nbt) != sources || !nbt.contains_key(&"fuentes".into());
        if rescan {
            write_sources(&mut nbt, &sources);
            nbt.remove(&"fuentes_modo".into());
            changed = true;
        }
        let r = net.shape.devices().min(32767) as i32;
        // 1.13.0: tell the importers, exporters and terminals about this panel.
        if !portable && (rescan || (time + phase).rem_euclid(20) == 0 || with(&PANELS, |m| !m.contains_key(&key))) {
            let info = PanelInfo { wireless: false, range: 0.0, sources: sources.clone(), time };
            with(&PANELS, |m| {
                m.insert(key.clone(), info);
            });
        }

        // 2.1.4: a panel saved by 2.1.2 (four upgrade slots) moves to RS 2's layout: what sat in
        // the old input and upgrade slots goes to the network (else it drops on the panel).
        let migrated = event.entity.items.len() > slots;
        if migrated {
            let old = std::mem::take(&mut event.entity.items);
            let (kept, extra) = migrate_slots(old, crafting, portable);
            event.entity.items = kept;
            event.entity.items.resize(slots, None);
            for st in extra.into_iter().filter(|s| s.count() > 0) {
                if let Some(rest) = insert(host, level, &sources, st) {
                    let _ = level.pop_resource(host, pos, rest);
                }
            }
            changed = true;
        }

        // Queued clicks.
        let actions = with(&PENDING, |p| p.remove(&key)).unwrap_or_default();
        let mut crafted = false;
        let acted = !actions.is_empty();
        if !actions.is_empty() {
            let listing = full_listing(host, level, &key, &sources, ups, time).0;
            for a in actions {
                if !power || !spend_op(&key, time, ups.ops_per_tick()) {
                    break;
                }
                let Some(player) = host.player(a.player) else { continue };
                let mut cost = 0u32;
                match a.op {
                    Op::Take { mode, index, version } => {
                        if let Some(stack) = run_take(host, level, &sources, &listing, version, mode, index) {
                            cost = ups.cost(COST_PLAYER);
                            if let Err(_e) = player.give_stack(host, stack.clone()) {
                                // Could not give it: back to storage.
                                let _ = insert(host, level, &sources, stack);
                            }
                        }
                    }
                    Op::Craft { max } if crafting => {
                        if max {
                            cost = ups.cost(COST_PLAYER) * craft_max(host, level, &sources, &mut event.entity.items, player);
                        } else if let Some(out) = craft_once(host, level, &sources, &mut event.entity.items, Some(player)) {
                            cost = ups.cost(COST_PLAYER);
                            let _ = player.give_stack(host, out);
                        }
                        crafted = true;
                    }
                    Op::Clear if crafting => {
                        clear_matrix(host, level, &sources, &mut event.entity.items, Some(player));
                        cost = ups.cost(COST_PLAYER);
                        crafted = true;
                    }
                    Op::Encode if crafting => {
                        let po = (is_pattern_grid(&id) && proc_mode(&nbt)).then(|| proc_outputs(&*host, &nbt));
                        let pm = if is_pattern_grid(&id) { pat_mode(&nbt) } else { PM_CRAFT };
                        let done = match pm {
                            PM_STONE => {
                                let (sel, options) = stone_selected(&*host, &nbt, &event.entity.items);
                                let out = usize::try_from(sel).ok().and_then(|i| options.get(i).cloned());
                                encode_special(host, &mut event.entity.items, PM_STONE, out)
                            }
                            PM_SMITH => {
                                let out = smith_match(&*host, level, &event.entity.items).map(|m| m.output);
                                encode_special(host, &mut event.entity.items, PM_SMITH, out)
                            }
                            _ => encode(host, level, &mut event.entity.items, po),
                        };
                        if done {
                            cost = ups.cost(COST_PLAYER);
                            set_status(&key, trs!("rsh.pattern_encoded").into());
                        } else {
                            set_status(&key, trs!("rsh.missing_blank_pattern_or_recipe").into());
                        }
                        crafted = true;
                    }
                    Op::Transfer if crafting => {
                        if let Some((who, plan)) = with(&crate::transferencia::TRANSFERS, |m| m.remove(&key))
                            && who == a.player
                        {
                            let pattern = is_pattern_grid(&id);
                            crate::transferencia::apply(host, level, &sources, &listing, &mut event.entity.items, &mut nbt, pattern, player, &plan);
                            cost = ups.cost(COST_PLAYER);
                            crafted = true;
                        }
                    }
                    Op::Request { index, version, qty } => {
                        let msg = request_craft(host, level, &key, &sources, &listing, ups, time, a.player, version, index, qty);
                        set_status(&key, msg);
                    }
                    _ => {}
                }
                // 2.6.0: the Portable Grid pays RS 2's 5 FE per insert / extract from its battery.
                if cost > 0 && portable && crate::bateria::portable_spends(&*host, &id) && !crate::energia::draw(&mut nbt, crate::bateria::COST_EXTRACT) {
                    power = false;
                    nbt.insert("con_energia".into(), Tag::Int(0));
                }
                if cost > 0 && !portable && !crate::rsnet::draw_at(host, level, &key, time, cost) {
                    power = false;
                    nbt.insert("con_energia".into(), Tag::Int(0));
                }
            }
            changed = true;
        }

        // 1.43.0: RS 2's autocrafting preview (and its start) asked from the open panel.
        if power
            && let Some((who, ask, qty, mode)) = with(&ASKS, |m| m.remove(&key))
        {
            let out = preview_craft(host, level, &key, &sources, ups, time, who, &ask, qty, mode);
            with(&PREVIEWS, |m| {
                m.insert(who, out);
            });
        }

        // 2.1.7: what a shift-click from the inventory left for this tick.
        let quick = with(&QUICK_INSERTS, |m| m.remove(&key)).unwrap_or_default();
        for stack in quick {
            if !power {
                give_back(host, level, &key, pos, stack);
                changed = true;
                continue;
            }
            let before = stack.count();
            let left = insert(host, level, &sources, stack);
            if left.as_ref().map_or(0, ItemStack::count) != before {
                if portable && crate::bateria::portable_spends(&*host, &id) && !crate::energia::draw(&mut nbt, crate::bateria::COST_INSERT) {
                    power = false;
                }
                if !portable && !crate::rsnet::draw_at(host, level, &key, time, ups.cost(COST_PLAYER)) {
                    power = false;
                }
                changed = true;
            }
            if let Some(left) = left {
                give_back(host, level, &key, pos, left);
                changed = true;
            }
        }
        // The hidden input into storage (slot 1 too on the panels that have no disc there).
        let hidden: &[usize] = if portable || crafting { &[SLOT_INPUT] } else { &[SLOT_INPUT, 1] };
        for &slot in hidden {
            let Some(stack) = event.entity.items.get_mut(slot).and_then(Option::take) else { continue };
            if !power {
                // 2.1.4: nothing to store it in: back to whoever has the panel open, else on the panel.
                give_back(host, level, &key, pos, stack);
                changed = true;
                continue;
            }
            let before = stack.count();
            let left = insert(host, level, &sources, stack);
            if left.as_ref().map_or(0, ItemStack::count) != before {
                if portable && crate::bateria::portable_spends(&*host, &id) && !crate::energia::draw(&mut nbt, crate::bateria::COST_INSERT) {
                    power = false;
                }
                if !portable && !crate::rsnet::draw_at(host, level, &key, time, ups.cost(COST_PLAYER)) {
                    power = false;
                }
                changed = true;
            }
            // What the network can't take goes back too: a hidden slot never keeps anything.
            if let Some(left) = left {
                give_back(host, level, &key, pos, left);
                changed = true;
            }
        }

        // 2.6.0: the stonecutter and smithing table types use one / three cells of the matrix;
        // what lies in the others goes back to the network (else to the player), as RS 2 keeps
        // one inventory per type.
        if crafting && is_pattern_grid(&id) && pat_mode(&nbt) >= PM_STONE {
            let mode = pat_mode(&nbt);
            for slot in MATRIX.filter(|&i| !mode_uses(mode, i)) {
                let Some(stack) = event.entity.items.get_mut(slot).and_then(Option::take) else { continue };
                let left = if power { insert(host, level, &sources, stack) } else { Some(stack) };
                if let Some(left) = left {
                    give_back(host, level, &key, pos, left);
                }
                changed = true;
            }
        }

        // Interface mode, every half second.
        if power && flags_io && (time + phase).rem_euclid(10) == 0 {
            let moves = interface(host, level, pos, &nbt, &sources, ups.auto_moves());
            if moves > 0 {
                if !portable && !crate::rsnet::draw_at(host, level, &key, time, ups.cost(COST_AUTO) * moves) {
                    power = false;
                }
                changed = true;
            }
        }

        // 1.14.0: crafting requests, every half second.
        if (time + phase).rem_euclid(10) == 5 {
            if power {
                if let Some(msg) = crate::autocraft::run_jobs(host, level, &key, &sources, ups.crafts_per_cycle(), time) {
                    set_status(&key, msg);
                }
            } else if crate::autocraft::has_jobs(&key) {
                set_status(&key, trs!("rsh.crafting_paused_no_energy").into());
            }
        }

        // The list, while someone looks at it.
        let watched = with(&VIEWERS, |v| match v.get(&key) {
            Some(&t) if time - t <= 40 && time >= t => true,
            Some(_) => {
                v.remove(&key);
                false
            }
            None => false,
        });
        let mut types = read_int(&nbt, "tipos");
        let mut total_k = read_int(&nbt, "total_k");
        let mut truncated = read_int(&nbt, "truncado") != 0;
        let mut patterns = read_int(&nbt, "patrones");
        // 1.23.0: the list follows the network every 4 ticks (was 10), and at once after a click.
        if watched && ((time + phase).rem_euclid(2) == 0 || crafted || acted || changed) {
            let filter = Filter::read(&nbt);
            let (items, trunc, pats) = if power { full_listing(host, level, &key, &sources, ups, time) } else { (Vec::new(), false, 0) };
            types = items.iter().filter(|i| i.count > 0).count() as i32;
            total_k = (items.iter().map(|i| i.count).sum::<u64>() / 1000).min(32767) as i32;
            truncated = trunc;
            patterns = pats.min(32767) as i32;
            nbt.insert("tipos".into(), Tag::Int(types));
            nbt.insert("total_k".into(), Tag::Int(total_k));
            nbt.insert("truncado".into(), Tag::Int(truncated as i32));
            nbt.insert("patrones".into(), Tag::Int(patterns));
            let version = version_of(items.iter().map(|i| i.key.as_str()));
            let output = grid_output(&*host, level, &id, &nbt, &event.entity.items);
            let status = job_status(&key);
            with(&LISTINGS, |l| {
                l.insert(key.clone(), Listing { version, power, items, filter: filter.ids.clone(), output, status });
            });
        } else if watched && crafting && (crafted || (time + phase).rem_euclid(4) == 0) {
            // The result follows the matrix faster than the list.
            let output = grid_output(&*host, level, &id, &nbt, &event.entity.items);
            with(&LISTINGS, |l| {
                if let Some(x) = l.get_mut(&key) {
                    x.output = output;
                }
            });
        } else if !watched && time.rem_euclid(200) == 0 {
            with(&LISTINGS, |l| {
                l.remove(&key);
            });
        }

        if power != powered(&nbt) {
            nbt.insert("con_energia".into(), Tag::Int(power as i32));
            changed = true;
        }
        // Menu numbers, a few times a second.
        if time.rem_euclid(4) == 0 {
            let filter = Filter::read(&nbt);
            let mut flags = 0;
            if read_int(&nbt, "importar") != 0 {
                flags |= F_IMPORT;
            }
            if read_int(&nbt, "exportar") != 0 {
                flags |= F_EXPORT;
            }
            if filter.except {
                flags |= F_EXCEPT;
            }
            if filter.exact {
                flags |= F_EXACT;
            }
            if power {
                flags |= F_POWER;
            }
            if truncated {
                flags |= F_TRUNC;
            }
            if is_pattern_grid(&id) {
                flags |= match pat_mode(&nbt) {
                    PM_PROC => F_PROC,
                    PM_STONE => F_STONE,
                    PM_SMITH => F_SMITH,
                    _ => 0,
                };
            }
            // 2.6.0: RS 2's redstone mode side button (not on the Rejilla portátil).
            flags |= read_int(&nbt, crate::rscfg::K_RS).clamp(0, 2) << F_RS_SHIFT;
            if !rs_ok {
                flags |= F_RS_OFF;
            }
            let [ua, ub] = ups.pack();
            // 2.6.6: the Portable Grid's slot 0 is its battery (energy + 1, 0 = none), for RS
            // 3.5's bar.
            let net_k = if portable {
                if crate::bateria::portable_spends(&*host, &id) { crate::energia::stored(&nbt).min(crate::bateria::CAPACITY as u64) as i32 + 1 } else { 0 }
            } else {
                read_int(&nbt, "red_k")
            };
            let data = vec![
                net_k,
                ups.idle_cost() as i32,
                ua,
                r,
                sources.len() as i32,
                types,
                flags,
                ups.ops_per_tick() as i32,
                total_k,
                ub,
                ups.max_types() as i32,
                patterns,
            ];
            debug_assert_eq!(data.len(), DATA_SLOTS);
            if event.entity.data != data {
                event.entity.data = data;
                changed = true;
            }
        }
        // 1.30.0: the disc slot as the storage writes left it (they write the live block entity).
        // (Not on the tick that moved a 2.1.2 panel's slots: the live entity still has the old ones.)
        if portable
            && !migrated
            && let Some(e) = host.block_entity(level, pos)
        {
            event.entity.items[crate::rs2::PORTABLE_DISK] = be_slot(&*host, e, crate::rs2::PORTABLE_DISK);
        }
        // 1.15.0: persist job queue into the panel NBT.
        // 2.4.1: a queue that changed counts as a change (before, a tick with nothing else new
        // answered «Unchanged», the saved queue never updated, and leaving the world lost it).
        let jobs_before = nbt.get(&crate::autocraft::JOBS_NBT.into()).cloned();
        crate::autocraft::save_jobs_to_nbt(&key, &mut nbt);
        if nbt.get(&crate::autocraft::JOBS_NBT.into()).cloned() != jobs_before {
            changed = true;
        }
        event.entity.nbt = nbt;
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn screen(&self, _host: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(screen_for(crate::rsnet::canon(event.block)))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        client_draw(host, crate::rsnet::canon(event.block), event.data, &mut *event.draw, event.origin);
    }

    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        client_click(host, crate::rsnet::canon(event.block), event.data, event.at, event.right)
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let start = event.lines.len();
        #[allow(clippy::redundant_closure_call)]
        (|| {
        event.lines.extend(client_tooltip(host, crate::rsnet::canon(event.block), event.data, event.at));
    })();
        crate::almacen::compact_tip(host, &mut event.lines, start);
    }

    /// 2.1.7: Shift + click on a stack of the player's inventory with a grid open stores the
    /// whole stack in the network, as RS 2's quick move does; what the network can't take stays
    /// in the slot. Since 2.1.4 the grids' input slot is hidden, so the server's menu has no slot
    /// for the game's own routing to move it to, and the shift-click did nothing.
    ///
    /// The SDK's `stack` can't be emptied (an `ItemStack` is never empty), so the stack is taken
    /// out of the player's slot first: all of it stored, the click is left to the game, which
    /// finds the slot empty; some left, the click is handled and the slot keeps the rest.
    /// The grid's own visible slots (crafting matrix, patterns, the portable grid's disc) keep
    /// the game's routing, and so does a disc into the portable grid's empty disc slot.
    fn menu_quick_move(&self, host: &mut dyn ServerHost, event: &mut MenuQuickMoveEvent<'_>) -> Flow {
        let Some(inv) = quick_move_inventory_index(event.container_slots, event.slot) else { return Flow::Continue };
        let pos = event.pos;
        let Some(player) = host.players().acting_player() else { return Flow::Cancel };
        let who = player.uuid();
        let Some(level) = player.level(&*host) else { return Flow::Cancel };
        let block = block_id(&*host, level, pos).unwrap_or_default();
        if crate::rs2::is_portable(&block)
            && event.entity.items.get(crate::rs2::PORTABLE_DISK).is_some_and(Option::is_none)
            && is_storage_disk_id(&event.stack.item().id(&*host))
        {
            return Flow::Continue;
        }
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let key: Key = with(&OPEN, |m| match m.get(&who) {
            Some(k) if k.1 == pos => k.clone(),
            _ => (dim, pos),
        });
        // An inactive grid (no power, a wireless grid out of reach) or no «Insertar»
        // permission: nothing moves, as in RS 2.
        if out_of_reach(who) || !powered(&event.entity.nbt) || !crate::rs2::check_at(host, who, &key.0, pos, crate::rs2::PERM_INSERT) {
            return Flow::Cancel;
        }
        let stack = event.stack.clone();
        let count = stack.count();
        let place = ItemPlace::PlayerSlot { player: who, slot: inv as i32 };
        let res = ItemResource::of(&stack);
        let took = host
            .transaction(|h, tx| {
                let n = place.extract(h, tx, &res, count);
                if n == count { Ok(n) } else { Err(()) }
            })
            .unwrap_or(0);
        if took != count {
            return Flow::Cancel;
        }
        if !level.in_place(&*host) {
            // The panel's next tick stores it.
            with(&QUICK_INSERTS, |m| {
                m.entry(key).or_default().push(stack);
            });
            return Flow::Continue;
        }
        let crafting = is_crafting(&block);
        let sources = read_sources(&event.entity.nbt);
        let left = insert(host, level, &sources, stack);
        let left_n = left.as_ref().map_or(0, ItemStack::count);
        if left_n != count && !crate::rs2::is_portable(&block) {
            let time = level.game_time(&*host).unwrap_or(0);
            let ups = panel_ups(&*host, &event.entity.items, crafting);
            if !crate::rsnet::draw_at(host, level, &key, time, ups.cost(COST_PLAYER)) {
                event.entity.nbt.insert("con_energia".into(), Tag::Int(0));
            }
        }
        match quick_move_outcome(count, left_n) {
            QuickMove::All => Flow::Continue,
            QuickMove::Rest(_) | QuickMove::Nothing => {
                // The slot is empty now; handled, it holds what is left of `stack`.
                if let Some(left) = left {
                    *event.stack = left;
                }
                Flow::Cancel
            }
        }
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let id = event.context.id;
        let pos = event.context.pos;
        let Some(player) = host.player(event.context.player) else { return };
        let Some(level) = player.level(&*host) else { return };
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        // The key the panel was opened with (same dimension text as its tick), else ours.
        let key: Key = with(&OPEN, |m| match m.get(&event.context.player) {
            Some(k) if k.1 == pos => k.clone(),
            _ => {
                let k = (dim, pos);
                m.insert(event.context.player, k.clone());
                k
            }
        });
        let block = block_id(&*host, level, pos).unwrap_or_default();
        let crafting = is_crafting(&block);
        let who = event.context.player;
        // 2.1.4: a wireless grid out of every transmitter's reach is inactive (RS 2): no click
        // reaches the network; the item on the cursor stays there.
        if out_of_reach(who) {
            return;
        }
        let qkey = key.clone();
        let queue = move |op: Op| {
            with(&PENDING, |p| {
                let q = p.entry(qkey.clone()).or_default();
                if q.len() < 32 {
                    q.push(Action { player: who, op });
                }
            });
        };
        match id {
            B_IMPORT | B_EXPORT if !crafting => {
                let k = if id == B_IMPORT { "importar" } else { "exportar" };
                let now = read_int(&event.entity.nbt, k);
                event.entity.nbt.insert(k.into(), Tag::Int(if now != 0 { 0 } else { 1 }));
                return;
            }
            B_FILTER_MODE if !crafting => {
                let now = read_int(&event.entity.nbt, "filtro_gen_modo");
                event.entity.nbt.insert("filtro_gen_modo".into(), Tag::Int(if now != 0 { 0 } else { 1 }));
                return;
            }
            B_FILTER_EXACT if !crafting => {
                toggle_exact(&mut event.entity.nbt);
                return;
            }
            B_FILTER if !crafting => {
                let mut f = Filter::read(&event.entity.nbt);
                match event.carried.as_ref().filter(|s| s.count() > 0) {
                    Some(stack) => f.toggle(&*host, stack),
                    None => f.clear(),
                }
                f.write(&mut event.entity.nbt);
                return;
            }
            B_REOPEN => {
                queue_open(event.context.player, key);
                return;
            }
            n if is_pattern_grid(&block) && (B_PMODE..B_PMODE + 4).contains(&n) => {
                event.entity.nbt.insert("modo_proc".into(), Tag::Int(n - B_PMODE));
                let output = grid_output(&*host, level, &block, &event.entity.nbt, &event.entity.items);
                with(&LISTINGS, |l| {
                    if let Some(x) = l.get_mut(&key) {
                        x.output = output;
                    }
                });
                return;
            }
            n if is_pattern_grid(&block) && (B_STONE_SEL..B_STONE_SEL + STONE_MAX).contains(&n) => {
                if let Some(k) = stone_input(&event.entity.items).and_then(|i| stack_key(&*host, &i)) {
                    event.entity.nbt.insert("corte_sel".into(), Tag::Int(n - B_STONE_SEL));
                    event.entity.nbt.insert("corte_entrada".into(), Tag::String(k.as_str().into()));
                }
                let output = grid_output(&*host, level, &block, &event.entity.nbt, &event.entity.items);
                with(&LISTINGS, |l| {
                    if let Some(x) = l.get_mut(&key) {
                        x.output = output;
                    }
                });
                return;
            }
            crate::rscfg::B_RS | 950 if !crate::rs2::is_portable(&block) => {
                let _ = crate::rscfg::handle(id, &mut event.entity.nbt);
                return;
            }
            B_MODE if is_pattern_grid(&block) => {
                let on = !proc_mode(&event.entity.nbt);
                event.entity.nbt.insert("modo_proc".into(), Tag::Int(on as i32));
                let output = if on { proc_listing(&*host, &event.entity.nbt) } else { String::new() };
                with(&LISTINGS, |l| {
                    if let Some(x) = l.get_mut(&key) {
                        x.output = output;
                    }
                });
                return;
            }
            n if is_pattern_grid(&block) && ((B_PROC_SET..B_PROC_SET + 9).contains(&n) || (B_PROC_CLR..B_PROC_CLR + 9).contains(&n)) => {
                let (i, set) = if n >= B_PROC_CLR { (n - B_PROC_CLR, false) } else { (n - B_PROC_SET, true) };
                let k = format!("proc_salida_{i}");
                let carried = event.carried.as_ref().filter(|s| s.count() > 0).cloned();
                match carried.filter(|_| set).and_then(|st| st.to_nbt(&*host)) {
                    Some(c) => {
                        event.entity.nbt.insert(k.as_str().into(), Tag::Compound(c));
                    }
                    None => {
                        event.entity.nbt.remove(&k.as_str().into());
                    }
                }
                let output = proc_listing(&*host, &event.entity.nbt);
                with(&LISTINGS, |l| {
                    if let Some(x) = l.get_mut(&key) {
                        x.output = output;
                    }
                });
                return;
            }
            B_ENCODE if crafting => {
                // Done by the tick (the level is in place there).
                queue(Op::Encode);
                return;
            }
            B_CRAFT | B_CRAFT_MAX | B_CLEAR if crafting => {
                if !powered(&event.entity.nbt) {
                    return;
                }
                // 2.6.0: the stonecutter and smithing table types craft nothing here.
                if id != B_CLEAR && is_pattern_grid(&block) && pat_mode(&event.entity.nbt) >= PM_STONE {
                    return;
                }
                if event.entity.items.len() < CRAFT_SLOTS {
                    event.entity.items.resize(CRAFT_SLOTS, None);
                }
                let op = match id {
                    B_CRAFT => Op::Craft { max: false },
                    B_CRAFT_MAX => Op::Craft { max: true },
                    _ => Op::Clear,
                };
                if !level.in_place(&*host) {
                    // The level isn't in place here: the panel's next tick does it (to the inventory).
                    queue(op);
                    return;
                }
                let ups = panel_ups(&*host, &event.entity.items, true);
                let time = level.game_time(&*host).unwrap_or(0);
                if !spend_op(&key, time, ups.ops_per_tick()) {
                    return;
                }
                let sources = read_sources(&event.entity.nbt);
                let mut cost = 0;
                match op {
                    Op::Craft { max: false } => {
                        // One craft onto the cursor, when it fits there.
                        let Some(m) = craft_match(&*host, level, &event.entity.items) else { return };
                        let fits = match event.carried.as_ref() {
                            None => true,
                            Some(c) => {
                                let max = host.max_stack_size(c.item()).unwrap_or(64);
                                c.is_stackable_with(&m.output) && c.count() + m.output.count() <= max
                            }
                        };
                        if !fits {
                            return;
                        }
                        if let Some(out) = craft_once(host, level, &sources, &mut event.entity.items, Some(player)) {
                            cost = ups.cost(COST_PLAYER);
                            match event.carried.as_mut() {
                                Some(c) => {
                                    let _ = c.grow(out.count());
                                }
                                None => *event.carried = Some(out),
                            }
                        }
                    }
                    Op::Craft { max: true } => {
                        cost = ups.cost(COST_PLAYER) * craft_max(host, level, &sources, &mut event.entity.items, player);
                    }
                    _ => {
                        clear_matrix(host, level, &sources, &mut event.entity.items, Some(player));
                        cost = ups.cost(COST_PLAYER);
                    }
                }
                if cost > 0 && !crate::rsnet::draw_at(host, level, &key, time, cost) {
                    event.entity.nbt.insert("con_energia".into(), Tag::Int(0));
                }
                // The client sees the new result at once.
                let output = output_snbt(&*host, level, &event.entity.items);
                with(&LISTINGS, |l| {
                    if let Some(x) = l.get_mut(&key) {
                        x.output = output;
                    }
                });
                return;
            }
            _ => {}
        }
        // 1.46.0: a fluid of the list, with a bucket on the cursor.
        if id & FLUID_FLAG != 0 && id > 0 {
            fluid_click(host, who, &key, (id & 0xFFFF) as usize, event.carried);
            return;
        }
        // 1.14.0: a crafting request from the grid (planned by the tick).
        // (Carrying something, the click stores it as a grid click would.)
        if let Some((version, code, index)) = parse_craft(id)
            && event.carried.is_none()
        {
            // 1.46.0: RS 2's «Autofabricación» permission.
            if !crate::rs2::check_at(host, who, &key.0, pos, crate::rs2::PERM_AUTOCRAFTING) {
                return;
            }
            queue(Op::Request { index, version, qty: request_qty(code) });
            return;
        }
        let as_grid = parse_craft(id).map(|(v, c, i)| (v, if c == 1 { MODE_HALF } else { MODE_STACK }, i));
        let Some((version, mode, index)) = parse_grid(id).or(as_grid) else { return };
        if !powered(&event.entity.nbt) {
            return;
        }
        // 1.46.0: RS 2's «Insertar» and «Extraer» permissions.
        let perm = if event.carried.is_some() { crate::rs2::PERM_INSERT } else { crate::rs2::PERM_EXTRACT };
        if !crate::rs2::check_at(host, who, &key.0, pos, perm) {
            return;
        }
        // 2.6.0: RS 2's Wireless Grid battery: 5 FE an insert or an extract (option on).
        let cost = if event.carried.is_some() { crate::bateria::COST_INSERT } else { crate::bateria::COST_EXTRACT };
        if !crate::bateria::spend_grid(host, who, pos, cost) {
            return;
        }
        // Carrying something: into the input slot (left all, right one); the tick stores it.
        if let Some(carried) = event.carried.take() {
            let put = if mode == MODE_HALF { 1 } else { carried.count() };
            let max = host.max_stack_size(carried.item()).unwrap_or(64);
            let slots = if crafting { CRAFT_SLOTS } else { SLOTS };
            if event.entity.items.len() < slots {
                event.entity.items.resize(slots, None);
            }
            let slot = &mut event.entity.items[SLOT_INPUT];
            let room = match slot {
                None => max,
                Some(s) if s.is_stackable_with(&carried) => max.saturating_sub(s.count()),
                Some(_) => 0,
            };
            let n = put.min(room);
            if n == 0 {
                *event.carried = Some(carried);
                return;
            }
            match slot {
                None => *slot = keep_count(carried.clone(), n),
                Some(s) => {
                    let _ = s.grow(n);
                }
            }
            let rest = carried.count() - n;
            *event.carried = keep_count(carried, rest);
            return;
        }
        let time = level.game_time(&*host).unwrap_or(0);
        let sources = read_sources(&event.entity.nbt);
        let ups = panel_ups(&*host, &event.entity.items, crafting);
        if level.in_place(&*host) {
            if !spend_op(&key, time, ups.ops_per_tick()) {
                return;
            }
            let listing = full_listing(host, level, &key, &sources, ups, time).0;
            if let Some(stack) = run_take(host, level, &sources, &listing, version, mode, index) {
                if !crate::rsnet::draw_at(host, level, &key, time, ups.cost(COST_PLAYER)) {
                    event.entity.nbt.insert("con_energia".into(), Tag::Int(0));
                }
                if mode == MODE_SHIFT {
                    if player.give_stack(host, stack.clone()).is_err() {
                        let _ = insert(host, level, &sources, stack);
                    }
                } else {
                    *event.carried = Some(stack);
                }
            }
        } else {
            // The level isn't in place here: the panel's next tick does it (to the inventory).
            queue(Op::Take { mode, index, version });
        }
    }
}

/// 2.1.4: a saved panel's items in RS 2's layout, and what no longer has a slot. 2.1.2 kept
/// the input in slot 0 and four upgrades in slots 1..=4 (the Rejilla portátil its disc in 4);
/// its crafting panel had upgrades in 1, 2, 12 and 13, the matrix in 3..12 and the patterns in
/// 14 and 15.
fn migrate_slots(old: Vec<Option<ItemStack>>, crafting: bool, portable: bool) -> (Vec<Option<ItemStack>>, Vec<ItemStack>) {
    let mut old = old;
    let mut take = |i: usize| old.get_mut(i).and_then(Option::take);
    let mut kept: Vec<Option<ItemStack>> = Vec::new();
    if crafting {
        kept.resize(CRAFT_SLOTS, None);
        kept[SLOT_INPUT] = take(0);
        for (k, i) in (3..12).enumerate() {
            kept[MATRIX.start + k] = take(i);
        }
        kept[SLOT_BLANK] = take(14);
        kept[SLOT_ENCODED] = take(15);
    } else {
        kept.resize(SLOTS, None);
        kept[SLOT_INPUT] = take(0);
        if portable {
            kept[crate::rs2::PORTABLE_DISK] = take(4);
        }
    }
    let extra = old.into_iter().flatten().collect();
    (kept, extra)
}

/// 2.1.4: a stack the panel can't keep (its slots are hidden): to a player who has the panel
/// open, else dropped on the panel.
fn give_back(host: &mut dyn ServerHost, level: LevelRef, key: &Key, pos: [i32; 3], stack: ItemStack) {
    let viewer = with(&OPEN, |m| m.iter().find(|(_, k)| *k == key).map(|(p, _)| *p));
    if let Some(player) = viewer.and_then(|p| host.player(p))
        && player.give_stack(host, stack.clone()).is_ok()
    {
        return;
    }
    let _ = level.pop_resource(host, pos, stack);
}

/// 2.1.4: players whose wireless grid is out of every Transmisor inalámbrico's reach right now
/// (RS 2 checks the reach live: the grid stays open, inactive and empty, until they walk back).
pub(crate) static OUT_OF_REACH: Mutex<Option<std::collections::HashSet<u128>>> = Mutex::new(None);

/// 2.1.4: whether `player` reaches the panel `key`: always when opened by hand, and with a
/// wireless grid while any Transmisor inalámbrico of its network covers them (16 blocks, +8 for
/// each Mejora de alcance in that transmitter, unlimited with the creative one).
pub(crate) fn in_reach(host: &mut dyn ServerHost, player: u128, key: &Key, time: i64) -> bool {
    let Some(panel) = with(&WIRELESS, |m| m.get(&player).copied()) else { return true };
    if panel != key.1 {
        return true;
    }
    let Some(level) = host.level(&key.0) else { return false };
    let Some(p) = host.player(player) else { return false };
    let me = p.entity().position(&*host).unwrap_or([0.0; 3]);
    let net = crate::rsnet::network(&*host, level, &key.0, key.1, time);
    crate::rs2::nearest_transmitter_covering(&*host, level, &net, me).is_some()
}

pub(crate) fn out_of_reach(player: u128) -> bool {
    with(&OUT_OF_REACH, |s| s.contains(&player))
}

/// The autocrafting line shown under the grid, per panel.
static STATUS: Mutex<Option<HashMap<Key, String>>> = Mutex::new(None);

fn set_status(key: &Key, msg: String) {
    with(&STATUS, |m| {
        m.insert(key.clone(), msg);
    });
}

/// The running job's progress, else the last message.
fn job_status(key: &Key) -> String {
    crate::autocraft::progress(key).unwrap_or_else(|| with(&STATUS, |m| m.get(key).cloned().unwrap_or_default()))
}

/// A crafting request: plans it against what storage holds and the patterns in range, and
/// queues the job. The message for the player.
#[allow(clippy::too_many_arguments)]
fn request_craft(
    host: &mut dyn ServerHost,
    level: LevelRef,
    key: &Key,
    sources: &[Source],
    listing: &[Listed],
    ups: PanelUps,
    time: i64,
    player: u128,
    version: u8,
    index: u32,
    qty: u64,
) -> String {
    if version_of(listing.iter().map(|l| l.key.as_str())) != version {
        return trs!("rsh.the_list_changed_try_again").into();
    }
    let Some(entry) = listing.get(index as usize).filter(|e| e.craft) else {
        return trs!("rsh.no_pattern_for_that_item").into();
    };
    let net = crate::rsnet::network_of(&*host, level, key, time);
    let pats = crate::autocraft::net_patterns(&net, time);
    let stock: HashMap<String, u64> = aggregate(host, level, sources).into_iter().map(|(k, (_, n))| (k, n)).collect();
    let qty = qty.saturating_mul(ups.batch_mult()).max(1);
    crate::autocraft::start_job(
        &*host,
        key,
        player,
        &entry.key,
        qty,
        &stock,
        pats,
        ups.craft_depth(),
        ups.has_priority(),
        false,
        time,
    )
}

/// 1.43.0: the preview of `qty` × `ask` for the panel's network, its «Máx» (mode 2), or the
/// request itself (mode 1, 3 with notify).
#[allow(clippy::too_many_arguments)]
fn preview_craft(host: &mut dyn ServerHost, level: LevelRef, key: &Key, sources: &[Source], ups: PanelUps, time: i64, player: u128, ask: &str, qty: u64, mode: i32) -> PreviewOut {
    let net = crate::rsnet::network_of(&*host, level, key, time);
    let pats = crate::autocraft::net_patterns(&net, time);
    let stock: HashMap<String, u64> = aggregate(host, level, sources).into_iter().map(|(k, (_, n))| (k, n)).collect();
    let recipes = crate::autocraft::recipes_of(&pats);
    let depth = ups.craft_depth();
    let max = crate::autocraft::MAX_CRAFTS;
    let qty = if mode == 2 { crate::autocraft::max_craftable(ask, &stock, &recipes, depth, max).max(1) } else { qty.max(1) };
    let tag = format!("{qty}|{ask}");
    if mode == 1 || mode == 3 {
        let msg = crate::autocraft::start_job(&*host, key, player, ask, qty, &stock, pats, depth, ups.has_priority(), mode == 3, time);
        let ok = crate::lang::key_of(&msg).as_deref() == Some("rsh.crafting_x_crafts");
        set_status(key, msg);
        if ok {
            return PreviewOut { tag, state: 4, qty, rows: Vec::new(), tree: Vec::new() };
        }
    }
    let p = crate::autocraft::preview(ask, qty, &stock, &recipes, depth, max);
    PreviewOut { tag, state: p.state as i32, qty, rows: p.rows.into_iter().take(200).collect(), tree: p.tree.into_iter().take(300).collect() }
}

/// Import / export for one half second: the moves made (1.14.0; the caller pays for them).
fn interface(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &Compound, sources: &[Source], max_moves: u32) -> u32 {
    let import = read_int(nbt, "importar") != 0;
    let export = read_int(nbt, "exportar") != 0;
    let filter = Filter::read(nbt);
    let mut moves = max_moves;
    for off in SIDES {
        let at = logic::add(pos, off);
        let Some(id) = block_id(&*host, level, at) else { continue };
        if is_network_block(&id) {
            continue;
        }
        let Some(cap) = level.capability(host, &ITEMS, at, None) else { continue };
        // Export: one stack of each filter item in the adjacent inventory.
        if export {
            for (fi, fid) in filter.ids.iter().enumerate() {
                if moves == 0 {
                    break;
                }
                let Some(item) = Identifier::parse(fid).ok().and_then(|i| host.item_key(&i)) else { continue };
                let max = host.max_stack_size(item).unwrap_or(64);
                let mut have = 0u32;
                // 2.3.1: in exact mode, that very stack (and only it counts as stocked).
                let exact = filter.exact_proto(&*host, fi);
                let exact_key = exact.as_ref().and_then(|p| stack_key(&*host, p));
                let mut proto: Option<ItemStack> = exact;
                for i in 0..cap.size(host) {
                    if let Some(r) = cap.resource(host, i)
                        && r.item() == item
                        && (exact_key.is_none() || r.to_stack(1).and_then(|st| stack_key(&*host, &st)) == exact_key)
                    {
                        have += cap.amount(host, i);
                    }
                }
                if have >= max {
                    continue;
                }
                // The stored stack of this item (first found, any components; drives too).
                proto = proto.or_else(|| find_proto(host, level, sources, item));
                let Some(proto) = proto else { continue };
                let want = max - have;
                let got = extract(host, level, sources, &proto, want);
                if got == 0 {
                    continue;
                }
                let res = ItemResource::of(&proto);
                let put = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert_any(h, tx, &res, got))).unwrap_or(0).min(got);
                if put < got
                    && let Some(back) = keep_count(proto.clone(), got - put)
                {
                    let _ = insert(host, level, sources, back);
                }
                moves -= 1;
            }
        }
        // Import: what passes the filter (with export on, what isn't exported).
        if import {
            let slots: Vec<usize> = (0..cap.size(host)).collect();
            for i in slots {
                if moves == 0 {
                    break;
                }
                let Some(r) = cap.resource(host, i) else { continue };
                let n = cap.amount(host, i);
                if n == 0 {
                    continue;
                }
                let iid = r.item().id(&*host);
                let key = key_for(&*host, &filter, r.to_stack(1).as_ref());
                if !filter.imports_key(&iid, key.as_deref(), export) {
                    continue;
                }
                let Some(proto) = r.to_stack(1) else { continue };
                let got = host.transaction(|h, tx| Ok::<u32, ()>(cap.extract(h, tx, i, &r, n))).unwrap_or(0).min(n);
                let Some(stack) = keep_count(proto, got) else { continue };
                if let Some(rest) = insert(host, level, sources, stack) {
                    // No room: put it back where it was.
                    let res = ItemResource::of(&rest);
                    let c = rest.count();
                    let _ = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, i, &res, c)));
                    if c == got {
                        continue;
                    }
                }
                moves -= 1;
            }
        }
        if moves == 0 {
            break;
        }
    }
    max_moves - moves
}

/// 1.13.0: the menu's screen, Refined Storage's Grid look (see `layout`): side buttons at the
/// left, the panel to their right, grid size chosen by the player (3 / 5 / 7 rows; the crafting
/// panel 3 / 4 / 5). Always `Some`.
/// 1.39.0: the crafting screen being laid out is the Rejilla de Fabricación (RS 2's crafting grid,
/// no pattern slots), not the Panel de patrones.
static PLAIN_CRAFT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn set_plain(block: &str) {
    let plain = kind_of_block(block) == Kind::Crafting && !is_pattern_grid(block);
    PLAIN_CRAFT.store(plain, std::sync::atomic::Ordering::Relaxed);
}

fn plain_craft() -> bool {
    PLAIN_CRAFT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn screen_for(block: &str) -> Screen {
    set_plain(block);
    let kind = kind_of_block(block);
    let size = with_client(|s| s.size);
    let l = layout(kind, size);
    // In container slot order. 2.1.4: slot 0 (the input) is hidden, as RS 2's grids have no
    // input slot; the Rejilla portátil shows its disc in the side panel.
    let mut slots = vec![None];
    match kind {
        Kind::Storage => {
            // 2.6.6: RS 3.5's disc slot at (−19, 8), left of the panel.
            slots.push(crate::rs2::is_portable(block).then_some(PORTABLE_DISC));
        }
        Kind::Crafting => {
            for i in 0..9 {
                slots.push(Some([l.matrix[0] + (i % 3) as f32 * CELL, l.matrix[1] + (i / 3) as f32 * CELL]));
            }
            if plain_craft() {
                slots.push(None);
                slots.push(None);
            } else {
                slots.push(Some(l.blank));
                slots.push(Some(l.encoded));
            }
        }
    }
    Screen {
        width: W,
        height: l.h,
        slots: crate::slots_of(slots),
        inventory_y: l.inv_y,
        inventory_x: MX + 8.0,
        own_labels: true,
        own_background: true,
        recipe_book: None,
        recipe_book_toggle: None, ..Default::default() }
}

// ------------------------------------------------------------------------ client

/// Which screen: the storage panel or the crafting panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Storage,
    Crafting,
}

pub fn kind_of_block(block: &str) -> Kind {
    let block = crate::rsnet::canon(block);
    if block == CRAFT_BLOCK || block == crate::rs2::PATTERN_GRID || block.ends_with(":panel_crafteo") { Kind::Crafting } else { Kind::Storage }
}

/// Left edge of the panel itself (the side buttons live in 0..22).
pub const MX: f32 = 24.0;
pub const MW: f32 = 193.0;
/// 1.19.0: the panel, then RS's 30 px side panel 4 px to its right.
pub const W: f32 = MX + MW + 34.0;
pub const COLS: usize = 9;
pub const CELL: f32 = 18.0;

/// Rows of the item grid for each size (0 small, 1 medium, 2 large).
pub fn rows_for(kind: Kind, size: u8) -> usize {
    match (kind, size) {
        (Kind::Storage, 0) => 3,
        (Kind::Storage, 2) => 7,
        // 1.46.0: RS 2's «Estirar»: as tall as a normal screen allows.
        (Kind::Storage, 3) => 9,
        (Kind::Storage, _) => 5,
        (Kind::Crafting, 0) => 3,
        (Kind::Crafting, 2) => 5,
        (Kind::Crafting, 3) => 6,
        (Kind::Crafting, _) => 4,
    }
}

pub fn size_name(size: u8) -> &'static str {
    match size {
        0 => tr!("rsh.small"),
        2 => tr!("rsh.large"),
        3 => tr!("rsh.stretch"),
        _ => tr!("rsh.medium"),
    }
}

/// Where everything is, relative to the screen's top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub kind: Kind,
    pub rows: usize,
    pub h: f32,
    /// Items' top left of the first cell; the grid is `COLS` × `rows` cells of `CELL`.
    pub grid: [f32; 2],
    pub scroll: [f32; 4],
    pub search: [f32; 4],
    pub input: [f32; 2],
    /// 1.14.0: the four upgrade slots.
    pub ups: [[f32; 2]; 4],
    /// The four filter cells, first one's item top left.
    pub filter: [f32; 2],
    /// The electricity box (no bar any more: the network's state).
    pub energy: [f32; 4],
    /// The autocrafting line.
    pub status: [f32; 4],
    /// Crafting only: the matrix's first slot, the output's frame, the clear button, the
    /// patterns and the encode button.
    pub matrix: [f32; 2],
    pub output: [f32; 4],
    pub clear: [f32; 4],
    pub blank: [f32; 2],
    pub encoded: [f32; 2],
    pub encode: [f32; 4],
    /// 1.39.0: the Panel de patrones' mode button and its processing outputs' first cell.
    pub mode: [f32; 4],
    pub proc_out: [f32; 2],
    pub inv_label_y: f32,
    pub inv_y: f32,
}

impl Layout {
    /// 2.6.0: the item corner of matrix slot `slot` (container slot 1 to 9).
    pub fn matrix_cell(&self, slot: usize) -> [f32; 2] {
        let k = slot.saturating_sub(MATRIX.start).min(8);
        [self.matrix[0] + (k % 3) as f32 * CELL, self.matrix[1] + (k / 3) as f32 * CELL]
    }
}

/// 2.4.2: 65536 → «65,536», as RS 2 writes amounts in tooltips.
pub fn thousands(n: u64) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 2.4.1: the clear button. In processing mode RS 2 puts it right of the outputs, beside
/// their scroll bar (before it stayed where the crafting mode has it, over the outputs).
pub fn clear_rect(l: &Layout, proc: bool) -> [f32; 4] {
    if proc && l.proc_out[0] > 0.0 {
        [l.proc_out[0] + 3.0 * CELL + 2.0, l.proc_out[1] + 1.0, 7.0, 7.0]
    } else {
        l.clear
    }
}

pub fn layout(kind: Kind, size: u8) -> Layout {
    // 1.19.0: Refined Storage's own Grid / Pattern Grid geometry (textures/gui/rs/*.png, MIT):
    // a 19 px top, 18 px rows, the item cells at (8, 20), the scrollbar at (174, 20), the search
    // field at (93, 5) as the texture draws it (2.1.5: was 80, the text sat left of the box), and RS's bottom part with the 3×3 matrix, the output, the pattern slots
    // and the player inventory. The four upgrades sit in RS's side panel (197, 0) and the input
    // slot in a one-slot panel under it.
    let rows = rows_for(kind, size);
    let grid_end = RS_TOP + rows as f32 * CELL;
    let mut l = Layout {
        kind,
        rows,
        h: 0.0,
        grid: [MX + 8.0, RS_TOP + 1.0],
        scroll: [MX + 174.0, RS_TOP + 1.0, 12.0, rows as f32 * CELL - 2.0],
        search: [MX + 93.0, 5.0, 76.0, 12.0],
        input: [MX + 204.0, 92.0],
        ups: [[MX + 204.0, 6.0], [MX + 204.0, 24.0], [MX + 204.0, 42.0], [MX + 204.0, 60.0]],
        filter: [0.0; 2],
        energy: [0.0; 4],
        status: [0.0; 4],
        matrix: [0.0; 2],
        output: [0.0; 4],
        clear: [0.0; 4],
        blank: [0.0; 2],
        encoded: [0.0; 2],
        encode: [0.0; 4],
        mode: [0.0; 4],
        proc_out: [0.0; 2],
        inv_label_y: 0.0,
        inv_y: 0.0,
    };
    match kind {
        Kind::Storage => {
            l.inv_y = grid_end + 17.0;
            l.h = grid_end + RS_BOTTOM_STORAGE;
        }
        Kind::Crafting if plain_craft() => {
            // 1.39.0: RS 2's crafting grid (textures/gui/crafting_grid.png): the matrix at
            // (26, 5) under the list, the arrow and the 26 px result box at (129, 18), the
            // inventory at 74; no pattern slots.
            l.matrix = [MX + 26.0, grid_end + 5.0];
            l.clear = [MX + 82.0, grid_end + 5.0, 7.0, 7.0];
            l.output = [MX + 129.0, grid_end + 18.0, 26.0, 26.0];
            l.blank = [-1000.0, -1000.0];
            l.encoded = [-1000.0, -1000.0];
            l.inv_y = grid_end + 74.0;
            l.h = grid_end + RS_BOTTOM_CRAFT;
        }
        Kind::Crafting => {
            // 2.4.2: RS 2's pattern type tabs at the right: crafting, then processing.
            // 2.6.0: four of them, as RS 2 (crafting, processing, stonecutter, smithing table).
            l.mode = [MX + 171.0, grid_end + 5.0, 18.0, 75.0];
            l.proc_out = [MX + 69.0, grid_end + 13.0];
            // 1.25.0: Refined Storage 2's pattern grid: its crafting sprite at (12, 12) in the
            // big box, the pattern slots at 152, 87 / 152, 123, the inventory at 168.
            l.matrix = [MX + 13.0, grid_end + 13.0];
            l.clear = [MX + 70.0, grid_end + 12.0, 7.0, 7.0];
            l.output = [MX + 116.0, grid_end + 26.0, 26.0, 26.0];
            l.blank = [MX + 152.0, grid_end + 14.0];
            l.encoded = [MX + 152.0, grid_end + 50.0];
            l.encode = [MX + 152.0, grid_end + 32.0, 16.0, 16.0];
            l.inv_y = grid_end + 95.0;
            l.h = grid_end + RS_BOTTOM_PATTERN;
        }
    }
    l.inv_label_y = l.inv_y - 12.0;
    // The line over the inventory: the autocrafting status on the left, the network's energy on
    // the right (RS shows «Inventory» there).
    l.status = [MX + 7.0, l.inv_label_y - 1.0, 112.0, 10.0];
    l.energy = [MX + 122.0, l.inv_label_y - 1.0, 64.0, 10.0];
    l.filter = [l.energy[0] + 1.0, l.energy[1] + 1.0];
    l.h = l.h.max(120.0);
    l
}

/// RS's top part (title and search) and its bottom parts' heights.
pub const RS_TOP: f32 = 19.0;
pub const RS_BOTTOM_STORAGE: f32 = 99.0;
pub const RS_BOTTOM_PATTERN: f32 = 177.0;
/// 1.39.0: RS 2's crafting grid below the list.
pub const RS_BOTTOM_CRAFT: f32 = 156.0;
pub const RS_CRAFT_TEX: &str = "refined_storage_horizon:gui/rs/crafting_grid";
pub const RS_PROCESSING: &str = "refined_storage_horizon:gui/rs/pattern_processing";
pub const RS_PROCESSING_MATRIX: &str = "refined_storage_horizon:gui/rs/processing_matrix";
/// 2.6.0: the port's own stonecutter and smithing table backgrounds (drawn after RS 2's).
pub const RS_PATTERN_STONE: &str = "refined_storage_horizon:gui/rs/pattern_stonecutter";
pub const RS_PATTERN_SMITH: &str = "refined_storage_horizon:gui/rs/pattern_smithing";
/// The four pattern types' icons, in `PM_*` order.
pub const PATTERN_TYPE_ICONS: [&str; 4] = ["minecraft:crafting_table", "minecraft:furnace", "minecraft:stonecutter", "minecraft:smithing_table"];
pub const RS_GRID_TEX: &str = "refined_storage_horizon:gui/rs/grid";
pub const RS_PATTERN_TEX: &str = "refined_storage_horizon:gui/rs/pattern_grid";
/// 1.25.0: Refined Storage 2's sprites.
pub const RS_ROW: &str = "refined_storage_horizon:gui/rs/grid_row";
pub const RS_PATTERN_CRAFTING: &str = "refined_storage_horizon:gui/rs/pattern_crafting";
pub const RS_SIDE_TEX: &str = "refined_storage_horizon:gui/rs/importer";
pub const RS_SIDE_BUTTON: &str = "refined_storage_horizon:gui/rs/side_button";
pub const RS_SIDE_BUTTON_ON: &str = "refined_storage_horizon:gui/rs/side_button_on";
pub const RS_PROGRESS: &str = "refined_storage_horizon:gui/rs/progress_bar";

/// The side buttons, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Side {
    /// 1.46.0: RS 2's view type (all / not autocraftable / autocraftable).
    View,
    /// 1.46.0: RS 2's resource type (all / items / fluids).
    Resource,
    Sort,
    Direction,
    SearchMode,
    Size,
    Import,
    Export,
    FilterMode,
    /// 2.6.0: RS 2's redstone mode, first of a grid's side buttons.
    Redstone,
}

pub fn side_buttons(kind: Kind) -> &'static [Side] {
    match kind {
        // 1.16.0: no interface mode (the Interfaz does it): no import/export buttons.
        // 2.6.0: RS 2's redstone mode first, as AbstractGridScreen adds it.
        Kind::Storage => &[Side::Redstone, Side::View, Side::Sort, Side::Direction, Side::Resource, Side::SearchMode, Side::Size],
        Kind::Crafting => &[Side::Redstone, Side::View, Side::Sort, Side::Direction, Side::Resource, Side::SearchMode, Side::Size],
    }
}

/// The side buttons of `block`'s screen: the Rejilla portátil (on its own, no network) has no
/// redstone mode.
pub fn side_list(block: &str, kind: Kind) -> Vec<Side> {
    let portable = crate::rs2::is_portable(block);
    side_buttons(kind).iter().copied().filter(|b| !(portable && *b == Side::Redstone)).collect()
}

/// 2.6.0: the pattern type the menu data says (`PM_*`; crafting on the other grids).
pub fn pmode_of(flags: i32) -> i32 {
    if flags & F_PROC != 0 {
        PM_PROC
    } else if flags & F_STONE != 0 {
        PM_STONE
    } else if flags & F_SMITH != 0 {
        PM_SMITH
    } else {
        PM_CRAFT
    }
}

/// 2.6.0: the stonecutter mode's parts (relative to the screen), from the pattern area's
/// top left (`l.matrix` - 1): the result list (4 × 3 buttons of 16 × 18) and its scroll bar.
pub fn stone_list_rect(l: &Layout) -> [f32; 4] {
    [l.matrix[0] - 1.0 + 59.0, l.matrix[1] - 1.0 + 1.0, 64.0, 54.0]
}
pub fn stone_scroll_rect(l: &Layout) -> [f32; 4] {
    [l.matrix[0] - 1.0 + 127.0, l.matrix[1] - 1.0 + 10.0, 12.0, 45.0]
}
pub const STONE_COLS: usize = 4;
pub const STONE_ROWS: usize = 3;
pub fn stone_max_scroll(n: usize) -> usize {
    n.div_ceil(STONE_COLS).saturating_sub(STONE_ROWS)
}
/// The smithing table's result (its frame's item corner).
pub fn smith_out(l: &Layout) -> [f32; 2] {
    [l.matrix[0] - 1.0 + 81.0, l.matrix[1] - 1.0 + 19.0]
}

/// 2.6.0: the clear button by pattern type: RS 2 moves it with each type's renderer.
pub fn clear_rect_for(l: &Layout, mode: i32) -> [f32; 4] {
    match mode {
        PM_PROC => clear_rect(l, true),
        // Over the scroll bar, clear of the matrix's (hidden) cells.
        PM_STONE => [l.matrix[0] - 1.0 + 129.0, l.matrix[1] - 1.0 + 1.0, 7.0, 7.0],
        PM_SMITH => [l.matrix[0] - 1.0 + 100.0, l.matrix[1] - 1.0 + 23.0, 7.0, 7.0],
        _ => clear_rect(l, false),
    }
}

/// 2.6.6: RS 3.5's Portable Grid: the disc panel left of the screen (30 × 26 at −27, 3), its
/// slot at (−19, 8), the battery bar at (171, height − 81) and the side buttons 26 lower.
pub const RS_PORTABLE_TEX: &str = "refined_storage_horizon:gui/rs/portable_grid";
const PORTABLE_DISC_W: f32 = 30.0;
const PORTABLE_DISC_H: f32 = 26.0;
pub const PORTABLE_DISC: [f32; 2] = [MX - 19.0, 8.0];
const PORTABLE_BAR: [f32; 4] = [MX + 171.0, 0.0, 18.0, 72.0];

/// The Portable Grid's battery from its menu data (slot 0 holds energy + 1 when it spends one).
pub fn portable_battery(data: &[i32]) -> Option<u32> {
    let v = get(data, D_NET_K);
    (v > 0).then(|| (v - 1).clamp(0, crate::bateria::CAPACITY as i32) as u32)
}

/// Side button `i` of `block`'s grid (the Portable Grid's start under its disc panel).
pub fn side_rect_for(block: &str, i: usize) -> [f32; 4] {
    let r = side_rect(i);
    if crate::rs2::is_portable(block) { [r[0], r[1] + PORTABLE_DISC_H, r[2], r[3]] } else { r }
}

pub fn side_rect(i: usize) -> [f32; 4] {
    // 2.6.6: RS 3.5's `addSideButton`: x = −20 from the panel (which starts at MX).
    [MX - 20.0, 6.0 + 20.0 * i as f32, 18.0, 18.0]
}

/// Icons of `textures/gui/ayudantes/iconos_rs.png` (16 px each, in a row).
pub const ICON_SHEET: &str = "refined_storage_horizon:gui/ayudantes/iconos_rs";
pub const I_SORT: [u8; 4] = [0, 1, 2, 100];
/// 1.46.0: icons of `iconos_rs3.png` (RS 2's sprites, MIT), numbered from 100.
pub const ICON_SHEET3: &str = "refined_storage_horizon:gui/ayudantes/iconos_rs3";
pub const I_VIEW: [u8; 4] = [101, 102, 103, 121];
pub const I_RESOURCE: [u8; 3] = [104, 105, 106];
pub const I_STRETCH: u8 = 107;
pub const I_DESC: u8 = 3;
pub const I_ASC: u8 = 4;
pub const I_SEARCH: u8 = 5;
pub const I_SEARCH_AUTO: u8 = 6;
pub const I_SIZE: [u8; 3] = [7, 8, 9];
pub const I_IMPORT: u8 = 10;
pub const I_EXPORT: u8 = 11;
pub const I_WHITE: u8 = 12;
pub const I_BLACK: u8 = 13;
const ICON_LETTER: [&str; 16] = ["Q", "A", "@", "v", "^", "S", "F", "1", "2", "3", "I", "E", "B", "N", "x", ">"];

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn slot_rect(p: [f32; 2]) -> [f32; 4] {
    [p[0] - 1.0, p[1] - 1.0, 18.0, 18.0]
}

fn filter_rect(l: &Layout) -> [f32; 4] {
    l.energy
}

fn grid_rect(l: &Layout) -> [f32; 4] {
    [l.grid[0], l.grid[1], COLS as f32 * CELL, l.rows as f32 * CELL]
}

struct CEntry {
    /// 1.46.0: the client tick its amount last changed (RS 2's «Última modificación»).
    changed: u64,
    /// 1.46.0: a network fluid (its id); `count` is then in mB and `index` its place in the list.
    fluid: Option<String>,
    /// 1.43.0: the item's key (SNBT), for the autocrafting preview.
    key: String,
    stack: ItemStack,
    count: u64,
    index: u32,
    name: String,
    id: String,
    craft: bool,
}

struct ClientState {
    tick: u64,
    drawn_at: u64,
    asked_at: u64,
    version: u8,
    power: bool,
    entries: Vec<CEntry>,
    filter: Vec<String>,
    search: String,
    focused: bool,
    sort: u8,
    reverse: bool,
    autofocus: bool,
    size: u8,
    /// 1.46.0: view type (0 all, 1 not autocraftable, 2 autocraftable) and resource type (0
    /// all, 1 items, 2 fluids).
    view: u8,
    rtype: u8,
    scroll: usize,
    cache: HashMap<String, (ItemStack, String, String)>,
    received: bool,
    /// Set when the menu closes: the next draw is the first of a new opening.
    fresh: bool,
    kind: Kind,
    output: Option<(ItemStack, String)>,
    /// 1.39.0: the processing outputs of the Panel de patrones.
    proc_out: Vec<Option<ItemStack>>,
    /// 2.6.0: the stonecutter's results for the input, the chosen one and the list's scroll.
    stone: Vec<ItemStack>,
    stone_sel: i32,
    stone_scroll: usize,
    /// 2.6.0: the pattern type last drawn (`PM_*`), for the mouse wheel.
    pmode: i32,
    status: String,
    /// 1.43.0: RS 2's autocrafting preview window, open over the panel.
    dlg: Option<CraftDlg>,
    /// 2.3.0: answers for the search's `#tag` (by entry and tag) and `$tooltip` (by entry).
    tags: HashMap<String, bool>,
    /// 2.3.1: every tag name of an entry (item tags, plus its block's for a block item), for
    /// RS 2's partial tag search (`#ingot` finds `c:ingots/iron`).
    tag_names: HashMap<String, Vec<String>>,
    tips: HashMap<String, String>,
    /// 2.3.0: RS 2's search history (Up / Down in the search box), newest last, and where
    /// browsing it stands.
    history: Vec<String>,
    history_at: Option<usize>,
}

/// 1.43.0: RS 2's autocrafting preview: the amount, the resources it takes and Start.
struct CraftDlg {
    key: String,
    stack: ItemStack,
    name: String,
    amount: String,
    notify: bool,
    /// The «qty|key» last asked and when it was edited.
    asked: String,
    edited_at: u64,
    /// 1.43.0: a request waiting to go: 1 start, 2 max, 3 start and notify.
    send_mode: i32,
    /// The answer: «qty|key», state and rows (stack, name, available, craft, missing).
    tag: String,
    state: i32,
    rows: Vec<(ItemStack, String, u64, u64, u64)>,
    /// 1.44.0: the tree view (depth, stack, name, amount, kind) and whether it is shown.
    tree: Vec<(u32, ItemStack, String, u64, u8)>,
    tree_view: bool,
    scroll: usize,
    /// Where the window was drawn, in GUI pixels.
    origin: [f32; 2],
}

impl CraftDlg {
    fn qty(&self) -> u64 {
        self.amount.parse::<u64>().unwrap_or(0).clamp(1, DLG_MAX)
    }
    fn want(&self) -> String {
        format!("{}|{}", self.qty(), self.key)
    }
    /// Lines the list scrolls: rows of three, or one tree line each.
    fn max_scroll(&self) -> usize {
        if self.tree_view { self.tree.len().saturating_sub(DLG_TREE_LINES) } else { self.rows.len().div_ceil(3).saturating_sub(DLG_ROWS) }
    }
}

const DLG_TREE_LINES: usize = 6;
const DLG_STYLE: [f32; 4] = [7.0, 66.0, 62.0, 18.0];

const DLG_MAX: u64 = 9_999_999;
const DARK_TEXT: u32 = 0xFF40_4040;
const DLG_W: f32 = 254.0;
const DLG_H: f32 = 249.0;
const DLG_TEX: &str = "refined_storage_horizon:gui/rs/autocrafting_preview";
const DLG_LIST_TEX: &str = "refined_storage_horizon:gui/rs/preview_list";
const DLG_ROW_TEX: &str = "refined_storage_horizon:gui/rs/preview_row";
const DLG_FIELD: [f32; 4] = [75.0, 49.0, 70.0, 12.0];
const DLG_SLOT: [f32; 4] = [152.0, 43.0, 26.0, 26.0];
const DLG_INC: [(f32, f32, i64); 6] = [(75.0, 24.0, 1), (99.0, 24.0, 10), (123.0, 24.0, 64), (75.0, 65.0, -1), (99.0, 65.0, -10), (123.0, 65.0, -64)];
const DLG_BTN: [f32; 2] = [22.0, 20.0];
const DLG_MAXB: [f32; 4] = [184.0, 46.0, 34.0, 20.0];
const DLG_LIST: [f32; 4] = [7.0, 90.0, 241.0, 121.0];
const DLG_ROWS: usize = 4;
const DLG_SCROLL: [f32; 4] = [236.0, 91.0, 12.0, 119.0];
const DLG_NOTIFY: [f32; 4] = [7.0, 224.0, 10.0, 10.0];
const DLG_CANCEL: [f32; 4] = [101.0, 219.0, 70.0, 20.0];
const DLG_START: [f32; 4] = [177.0, 219.0, 70.0, 20.0];

impl Default for ClientState {
    fn default() -> Self {
        ClientState {
            tick: 0,
            drawn_at: 0,
            asked_at: 0,
            version: 0,
            power: false,
            entries: Vec::new(),
            filter: Vec::new(),
            search: String::new(),
            focused: false,
            sort: 0,
            reverse: false,
            autofocus: false,
            size: 1,
            view: 0,
            rtype: 0,
            scroll: 0,
            cache: HashMap::new(),
            received: false,
            fresh: true,
            kind: Kind::Storage,
            output: None,
            proc_out: Vec::new(),
            stone: Vec::new(),
            stone_sel: -1,
            stone_scroll: 0,
            pmode: 0,
            status: String::new(),
            dlg: None,
            tags: HashMap::new(),
            tag_names: HashMap::new(),
            tips: HashMap::new(),
            history: Vec::new(),
            history_at: None,
        }
    }
}

static CLIENT: Mutex<Option<ClientState>> = Mutex::new(None);
static INBOX: Mutex<Option<PanelReply>> = Mutex::new(None);

fn receive_reply(reply: PanelReply) {
    if let Ok(mut g) = INBOX.lock() {
        *g = Some(reply);
    }
}

/// One row of the list as the sort and the filters see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row<'a> {
    pub name: &'a str,
    pub id: &'a str,
    pub count: u64,
    pub craft: bool,
    pub fluid: bool,
    pub changed: u64,
}

/// 1.46.0: RS 2's view type and resource type: whether a row is shown.
pub fn shown(r: &Row<'_>, view: u8, rtype: u8) -> bool {
    // 2.5.0: RS 3.5.0's four view types: all, autocraftable, not autocraftable, stored. (1 was
    // «not autocraftable» but showed everything stored.)
    let view_ok = match view {
        1 => !r.craft,
        2 => r.craft,
        3 => r.count > 0,
        _ => true,
    };
    let type_ok = match rtype {
        1 => !r.fluid,
        2 => r.fluid,
        _ => true,
    };
    view_ok && type_ok
}

/// Display order of `rows` for a sort (0 quantity, 1 name, 2 ID, 3 last modified), search and
/// filters applied; `reverse` flips the order (quantity: most first; name and ID: A-Z; last
/// modified: newest first). 2.3.0: the search is RS 2's query language (`consulta`); this form
/// knows no tags or tooltips.
pub fn order_rows(rows: &[Row<'_>], search: &str, sort: u8, reverse: bool, view: u8, rtype: u8) -> Vec<usize> {
    order_rows_with(rows, search, sort, reverse, view, rtype, &|_, _| false, &|_, _| false)
}

/// One row as the query sees it: `tag(i, t)` and `tip(i, t)` answer from the client's caches.
struct RowFacts<'a, 'r> {
    row: &'a Row<'r>,
    i: usize,
    tag: &'a dyn Fn(usize, &str) -> bool,
    tip: &'a dyn Fn(usize, &str) -> bool,
}

impl crate::consulta::Hechos for RowFacts<'_, '_> {
    fn nombre(&self) -> &str {
        self.row.name
    }
    fn id(&self) -> &str {
        self.row.id
    }
    fn cantidad(&self) -> u64 {
        self.row.count
    }
    fn etiqueta(&self, t: &str) -> bool {
        (self.tag)(self.i, t)
    }
    fn descripcion(&self, t: &str) -> bool {
        (self.tip)(self.i, t)
    }
}

/// `order_rows` with the tags and tooltips of each row (by its index).
#[allow(clippy::too_many_arguments)]
pub fn order_rows_with(
    rows: &[Row<'_>],
    search: &str,
    sort: u8,
    reverse: bool,
    view: u8,
    rtype: u8,
    tag: &dyn Fn(usize, &str) -> bool,
    tip: &dyn Fn(usize, &str) -> bool,
) -> Vec<usize> {
    let query = crate::consulta::parse(search);
    let mut v: Vec<usize> = (0..rows.len())
        .filter(|&i| {
            let e = &rows[i];
            if !shown(e, view, rtype) {
                return false;
            }
            match &query {
                None => true,
                Some(q) => crate::consulta::matches(q, &RowFacts { row: e, i, tag, tip }),
            }
        })
        .collect();
    match sort {
        1 => v.sort_by(|&a, &b| rows[a].name.to_lowercase().cmp(&rows[b].name.to_lowercase())),
        2 => v.sort_by(|&a, &b| rows[a].id.cmp(rows[b].id)),
        3 => v.sort_by(|&a, &b| rows[b].changed.cmp(&rows[a].changed).then_with(|| rows[a].name.cmp(rows[b].name))),
        _ => v.sort_by(|&a, &b| rows[b].count.cmp(&rows[a].count).then_with(|| rows[a].name.cmp(rows[b].name))),
    }
    if reverse {
        v.reverse();
    }
    v
}

/// 2.3.0: the cache key of a row's answer for a tag.
fn tag_key(entry: &str, tag: &str) -> String {
    format!("{entry}\u{1f}{tag}")
}

fn order(entries: &[CEntry], search: &str, sort: u8, reverse: bool, view: u8, rtype: u8) -> Vec<usize> {
    let rows: Vec<Row<'_>> = entries
        .iter()
        .map(|e| Row { name: &e.name, id: &e.id, count: e.count, craft: e.craft, fluid: e.fluid.is_some(), changed: e.changed })
        .collect();
    order_rows(&rows, search, sort, reverse, view, rtype)
}

fn visible(s: &ClientState) -> Vec<usize> {
    if !s.search.contains(['#', '$']) {
        return order(&s.entries, &s.search, s.sort, s.reverse, s.view, s.rtype);
    }
    // 2.3.0: `#tag` and `$tooltip` answer from what `fill_search_facts` looked up.
    let rows: Vec<Row<'_>> = s
        .entries
        .iter()
        .map(|e| Row { name: &e.name, id: &e.id, count: e.count, craft: e.craft, fluid: e.fluid.is_some(), changed: e.changed })
        .collect();
    let tag = |i: usize, t: &str| s.entries.get(i).is_some_and(|e| s.tags.get(&tag_key(&e.key, t)).copied().unwrap_or(false));
    let tip = |i: usize, t: &str| s.entries.get(i).and_then(|e| s.tips.get(&e.key)).is_some_and(|d| d.contains(t));
    order_rows_with(&rows, &s.search, s.sort, s.reverse, s.view, s.rtype, &tag, &tip)
}

/// 2.3.0: looks up, a slice per tick, the tags and tooltips the search asks about for the
/// grid's entries (`#` and `$` of RS 2's search language), so `visible` can answer them.
fn fill_search_facts(host: &dyn ClientHost, s: &mut ClientState) {
    if !s.search.contains(['#', '$']) {
        return;
    }
    let Some(q) = crate::consulta::parse(&s.search) else { return };
    let mut tags = Vec::new();
    crate::consulta::tags(&q, &mut tags);
    let tips = crate::consulta::wants_tooltips(&q);
    if s.tags.len() > 50_000 {
        s.tags.clear();
    }
    if s.tag_names.len() > 8192 {
        s.tag_names.clear();
    }
    if s.tips.len() > 8192 {
        s.tips.clear();
    }
    let item_reg = Identifier::parse("minecraft:item").ok();
    let mut budget = 400usize;
    for e in &s.entries {
        if budget == 0 {
            break;
        }
        for t in &tags {
            let k = tag_key(&e.key, t);
            if s.tags.contains_key(&k) {
                continue;
            }
            budget = budget.saturating_sub(1);
            // 2.3.1: RS 2's partial tag names: any tag of the entry whose name holds what was
            // typed (the SDK now lists an item's tags).
            if !s.tag_names.contains_key(&e.key) {
                budget = budget.saturating_sub(8);
                // Not known yet (no tags from the server): asked again later, nothing cached.
                let Some(all) = entry_tag_names(host, e) else { continue };
                s.tag_names.insert(e.key.clone(), all);
            }
            let partial = s.tag_names.get(&e.key).is_some_and(|all| crate::consulta::partial_tag_hit(all, t));
            let names = crate::consulta::tag_names(t);
            let hit = partial || names.iter().any(|name| match &e.fluid {
                Some(f) => host.fluid_in_tag(f, name).unwrap_or(false),
                None => {
                    let item = Identifier::parse(&e.id).ok();
                    let in_items = match (&item_reg, &item) {
                        (Some(reg), Some(id)) => host.registry_entry_in_tag(&RegistryEntry::new(reg.clone(), id.clone()), name).unwrap_or(false),
                        _ => false,
                    };
                    // RS 2.0.1: a block item also answers for its block's tags.
                    in_items || host.block_key(&e.id).and_then(|b| host.block_in_tag(b, name)).unwrap_or(false)
                }
            });
            s.tags.insert(k, hit);
        }
        if tips && !s.tips.contains_key(&e.key) {
            budget = budget.saturating_sub(4);
            let text = if e.fluid.is_some() { e.name.to_lowercase() } else { tooltip_text(host, &e.stack) };
            s.tips.insert(e.key.clone(), text);
        }
    }
}

/// 2.3.1: the names of every tag `e` is in (lowercase): its item tags and, for a block item,
/// its block's; a fluid's fluid tags. None while the game has no tags to give.
fn entry_tag_names(host: &dyn ClientHost, e: &CEntry) -> Option<Vec<String>> {
    let tags = host.tags();
    let mut keys = Vec::new();
    match &e.fluid {
        Some(f) => {
            if let Some(k) = host.fluid_key(f) {
                keys.extend(tags.fluid_tags(k)?);
            }
        }
        None => {
            if let Some(item) = Identifier::parse(&e.id).ok().and_then(|i| host.item_key(&i)) {
                keys.extend(tags.item_tags(item)?);
            }
            if let Some(b) = host.block_key(&e.id) {
                keys.extend(tags.block_tags(b).unwrap_or_default());
            }
        }
    }
    let mut out: Vec<String> = keys.into_iter().filter_map(|k| tags.name(k)).map(|n| n.to_string().to_lowercase()).collect();
    out.sort();
    out.dedup();
    Some(out)
}

/// An item's tooltip as plain lowercase text, one line per row (RS 2's `$` search).
fn tooltip_text(host: &dyn ClientHost, stack: &ItemStack) -> String {
    let mut out = String::new();
    for el in ItemResource::of(stack).tooltip(host, false, false).unwrap_or_default() {
        if let Some(t) = tooltip_line!(el)
            && let Ok(line) = host.text_string(&t)
        {
            out.push_str(&line.to_lowercase());
            out.push('\n');
        }
    }
    out
}

pub fn sort_name(sort: u8) -> &'static str {
    match sort {
        1 => tr!("rsh.name"),
        2 => tr!("rsh.id"),
        3 => tr!("rsh.last_modified"),
        _ => tr!("rsh.quantity"),
    }
}

pub fn direction_name(sort: u8, reverse: bool) -> &'static str {
    match (sort, reverse) {
        (0, false) => tr!("rsh.most_to_least"),
        (0, true) => tr!("rsh.least_to_most"),
        (3, false) => tr!("rsh.newest_first"),
        (3, true) => tr!("rsh.oldest_first"),
        (_, false) => tr!("rsh.a_z"),
        (_, true) => tr!("rsh.z_a"),
    }
}

/// 1.46.0: a fluid's name from its id (`minecraft:water` → «Agua»).
pub fn fluid_name(id: &str) -> String {
    match id {
        "minecraft:water" => tr!("rsh.water").into(),
        "minecraft:lava" => tr!("rsh.lava").into(),
        _ => {
            let p = id.rsplit(':').next().unwrap_or(id).replace('_', " ");
            let mut c = p.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

/// 1.46.0: a fluid amount as RS 2 shows it in the grid (buckets, «1.5k B»; under one bucket in mB).
pub fn fluid_amount(mb: u64) -> String {
    if mb < 1000 {
        format!("{mb}mB")
    } else {
        format!("{}B", compact(mb / 1000))
    }
}

fn max_scroll(n: usize, rows: usize) -> usize {
    n.div_ceil(COLS).saturating_sub(rows)
}

fn with_client<R>(f: impl FnOnce(&mut ClientState) -> R) -> R {
    with(&CLIENT, f)
}

fn cached(host: &dyn ClientHost, cache: &mut HashMap<String, (ItemStack, String, String)>, snbt: &str) -> Option<(ItemStack, String, String)> {
    if let Some(c) = cache.get(snbt) {
        return Some(c.clone());
    }
    let st = host.item_from_snbt(snbt)?;
    let name = host.hover_name(&st);
    let id = st.item().id(host);
    let c = (st, name, id);
    cache.insert(snbt.to_string(), c.clone());
    Some(c)
}

/// Client tick: apply the latest reply, ask again every 10 ticks while the screen is drawn.
pub fn client_tick(host: &mut dyn ClientHost) {
    let reply = INBOX.lock().ok().and_then(|mut g| g.take());
    let ask = with_client(|s| {
        s.tick += 1;
        if let Some(r) = reply {
            let status = reply_status(&r);
            s.version = (r.version.0 & 0x7F) as u8;
            s.power = r.power;
            s.filter = r.filter;
            s.status = crate::lang::show(&status);
            s.received = true;
            let mut entries = Vec::with_capacity(r.items.len() + r.fluids.len());
            // 1.46.0: when each amount last changed, for RS 2's «Última modificación».
            let before: HashMap<String, (u64, u64)> = s.entries.iter().map(|e| (e.key.clone(), (e.count, e.changed))).collect();
            let now = if before.is_empty() { 0 } else { s.tick };
            let stamp = |k: &str, n: u64| match before.get(k) {
                Some(&(c, t)) if c == n => t,
                _ => now,
            };
            for (i, e) in r.items.into_iter().enumerate() {
                if let Some((stack, name, id)) = cached(&*host, &mut s.cache, &e.snbt) {
                    let count = e.count.0.max(0) as u64;
                    entries.push(CEntry { changed: stamp(&e.snbt, count), fluid: None, key: e.snbt.clone(), stack, count, index: i as u32, name, id, craft: e.craft });
                }
            }
            for (i, f) in r.fluids.into_iter().enumerate() {
                let snbt = format!("{{id:\"{}\",count:1}}", bucket_of(&f.id));
                let icon = cached(&*host, &mut s.cache, &snbt).filter(|c| c.2 == bucket_of(&f.id)).or_else(|| cached(&*host, &mut s.cache, "{id:\"minecraft:bucket\",count:1}"));
                if let Some((stack, _, _)) = icon {
                    let key = format!("fluid:{}", f.id);
                    let count = f.mb.0.max(0) as u64;
                    entries.push(CEntry { changed: stamp(&key, count), name: fluid_name(&f.id), id: f.id.clone(), fluid: Some(f.id), key, stack, count, index: i as u32, craft: false });
                }
            }
            if let Some(rest) = r.output.strip_prefix(STONE_MARK) {
                // 2.6.0: the stonecutter's results and the chosen one.
                s.proc_out.clear();
                let mut parts = rest.split(PROC_SEP);
                s.stone_sel = parts.next().and_then(|t| t.parse().ok()).unwrap_or(-1);
                let list: Vec<ItemStack> = parts.filter_map(|t| cached(&*host, &mut s.cache, t).map(|c| c.0)).collect();
                if list.len() != s.stone.len() {
                    s.stone_scroll = 0;
                }
                s.stone = list;
                s.output = usize::try_from(s.stone_sel).ok().and_then(|i| s.stone.get(i).cloned()).map(|st| {
                    let name = host.hover_name(&st);
                    (st, name)
                });
            } else if let Some(rest) = r.output.strip_prefix(PROC_MARK) {
                s.output = None;
                s.stone.clear();
                s.proc_out = rest.split(PROC_SEP).map(|t| if t.is_empty() { None } else { cached(&*host, &mut s.cache, t).map(|c| c.0) }).collect();
            } else {
                s.proc_out.clear();
                s.stone.clear();
                s.output = if r.output.is_empty() { None } else { cached(&*host, &mut s.cache, &r.output).map(|(st, name, _)| (st, name)) };
            }
            if s.cache.len() > 4096 {
                s.cache.clear();
            }
            s.entries = entries;
            let n = visible(s).len();
            s.scroll = s.scroll.min(max_scroll(n, rows_for(s.kind, s.size)));
            // 1.43.0: the autocrafting preview's answer.
            if !r.prev_tag.is_empty()
                && let Some(d) = s.dlg.as_mut()
                && r.prev_tag.split_once('|').map(|x| x.1) == Some(d.key.as_str())
            {
                if r.prev_state.0 == 4 {
                    s.dlg = None;
                } else {
                    let mut rows = Vec::new();
                    for row in &r.prev_rows {
                        if let Some((st, name, _)) = cached(&*host, &mut s.cache, &row.snbt) {
                            rows.push((st, name, row.available.0.max(0) as u64, row.craft.0.max(0) as u64, row.missing.0.max(0) as u64));
                        }
                    }
                    let mut tree = Vec::new();
                    for t in &r.prev_tree {
                        if let Some((st, name, _)) = cached(&*host, &mut s.cache, &t.snbt) {
                            tree.push((t.depth.0.max(0) as u32, st, name, t.qty.0.max(0) as u64, t.kind.0.clamp(0, 2) as u8));
                        }
                    }
                    let d = s.dlg.as_mut().unwrap();
                    // «Máx» answers with the amount it found.
                    if let Some((q, _)) = r.prev_tag.split_once('|')
                        && q != d.qty().to_string()
                        && d.asked == r.prev_tag.replacen(q, "max", 1)
                    {
                        d.amount = q.to_string();
                        d.asked = r.prev_tag.clone();
                    }
                    if r.prev_tag == d.want() {
                        d.tag = r.prev_tag.clone();
                        d.state = r.prev_state.0;
                        d.rows = rows;
                        d.tree = tree;
                        d.scroll = d.scroll.min(d.max_scroll());
                    }
                }
            }
        }
        let open = s.tick.saturating_sub(s.drawn_at) <= 3;
        if !open {
            s.dlg = None;
        }
        // 2.3.0: the tags and tooltips the search asks about.
        if open {
            fill_search_facts(&*host, s);
        }
        // 1.43.0: what the preview window asks this time.
        let tick = s.tick;
        let extra = s.dlg.as_mut().and_then(|d| {
            if d.send_mode != 0 {
                let mode = d.send_mode;
                d.send_mode = 0;
                if mode == 2 {
                    d.asked = format!("max|{}", d.key);
                }
                return Some((d.key.clone(), d.qty(), mode));
            }
            let want = d.want();
            // Typed amounts settle for 4 ticks first; the list follows the storage each second.
            if (want != d.asked && tick.saturating_sub(d.edited_at) >= 4) || tick.is_multiple_of(20) {
                d.asked = want;
                return Some((d.key.clone(), d.qty(), 0));
            }
            None
        });
        // 1.37.0: every 2 ticks (was 10), so items appear and vanish almost at once.
        if open && (s.tick.saturating_sub(s.asked_at) >= 2 || extra.is_some()) {
            s.asked_at = s.tick;
            Some((s.version, extra))
        } else {
            None
        }
    });
    if let Some((v, extra)) = ask {
        let token = UP.lock().ok().and_then(|g| g.clone());
        if let Some(t) = token {
            let (ask, qty, mode) = extra.unwrap_or_default();
            let _ = t.send(host, &PanelRequest { version: VarInt(v as i32), ask, qty: VarLong(qty as i64), mode: VarInt(mode) });
        }
    }
}

pub fn our_screen(screen: &ScreenView<'_>) -> bool {
    screen.menu == Some(MENU) || screen.menu == Some(MENU_CRAFT)
}

fn screen_kind(screen: &ScreenView<'_>) -> Kind {
    if screen.menu == Some(MENU_CRAFT) { Kind::Crafting } else { Kind::Storage }
}

/// 2.3.0: puts the search in the history (once, newest last; up to 50, as RS 2).
fn remember_search(s: &mut ClientState) {
    let q = s.search.trim().to_string();
    s.history_at = None;
    if q.is_empty() {
        return;
    }
    s.history.retain(|h| *h != q);
    s.history.push(q);
    if s.history.len() > 50 {
        s.history.remove(0);
    }
}

pub fn on_close() {
    with_client(|s| {
        remember_search(s);
        s.entries.clear();
        s.received = false;
        s.focused = false;
        s.scroll = 0;
        s.version = 0;
        s.output = None;
        s.status.clear();
        s.filter.clear();
        s.fresh = true;
        s.dlg = None;
    });
}

fn get(data: &[i32], i: usize) -> i32 {
    data.get(i).copied().unwrap_or(0)
}

/// 1.13.0: for the port screens (red.rs). Marks a screen of ours as drawn (so the client keeps
/// asking the server) and returns the last filter list received.
pub(crate) fn client_touch() -> Vec<String> {
    with_client(|s| {
        if s.fresh {
            s.fresh = false;
        }
        s.drawn_at = s.tick;
        s.filter.clone()
    })
}

/// 1.15.4: for the Monitor's screen: the list received (stack, name, index in the reply) and
/// the status text.
pub(crate) fn client_rows() -> (Vec<(ItemStack, String, u32)>, String) {
    with_client(|s| (s.entries.iter().map(|e| (e.stack.clone(), e.name.clone(), e.index)).collect(), s.status.clone()))
}

/// The last filter list received (for tooltips).
pub(crate) fn client_filter() -> Vec<String> {
    with_client(|s| s.filter.clone())
}

pub(crate) fn draw_panel_bg(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32) {
    panel_bg(draw, x, y, w, h);
}

pub(crate) fn draw_slot(draw: &mut dyn DrawContext, x: f32, y: f32) {
    slot_frame(draw, x, y);
}

pub(crate) fn draw_inset(draw: &mut dyn DrawContext, r: [f32; 4], inner: u32) {
    inset(draw, r, inner);
}

pub(crate) fn draw_side_button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], i: u8, on: bool) {
    side_button(draw, o, r, i, on);
}

/// A vanilla-like raised panel: black outline, white top left, dark bottom right, light grey.
fn panel_bg(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32) {
    draw.fill([x + 1.0, y, w - 2.0, 1.0], 0xFF00_0000);
    draw.fill([x + 1.0, y + h - 1.0, w - 2.0, 1.0], 0xFF00_0000);
    draw.fill([x, y + 1.0, 1.0, h - 2.0], 0xFF00_0000);
    draw.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], 0xFF00_0000);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0xFFFF_FFFF);
    draw.fill([x + 3.0, y + 3.0, w - 4.0, h - 4.0], 0xFF55_5555);
    draw.fill([x + 3.0, y + 3.0, w - 6.0, h - 6.0], 0xFFC6_C6C6);
}

/// A sunken frame (slot look): dark top left, white bottom right, `inner` inside.
fn inset(draw: &mut dyn DrawContext, r: [f32; 4], inner: u32) {
    draw.fill(r, 0xFF37_3737);
    draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 1.0, r[3] - 1.0], 0xFFFF_FFFF);
    draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], inner);
}

fn slot_frame(draw: &mut dyn DrawContext, x: f32, y: f32) {
    inset(draw, [x - 1.0, y - 1.0, 18.0, 18.0], 0xFF8B_8B8B);
}

fn icon(draw: &mut dyn DrawContext, i: u8, at: [f32; 2]) {
    if i >= 100 {
        let src = [(i - 100) as f32 * 16.0, 0.0, 16.0, 16.0];
        if !draw.sprite(ICON_SHEET3, src, [at[0], at[1], 16.0, 16.0], None) {
            let t = ["T", "*", "-", "+", "*", "I", "F", "#"][((i - 100) as usize).min(7)];
            let w = draw.text_width(t);
            draw.text(t, [at[0] + (16.0 - w) / 2.0, at[1] + 4.0], 0xFFFF_FFFF, true);
        }
        return;
    }
    let src = [i as f32 * 16.0, 0.0, 16.0, 16.0];
    if !draw.sprite(ICON_SHEET, src, [at[0], at[1], 16.0, 16.0], None) {
        let t = ICON_LETTER[(i as usize).min(15)];
        let w = draw.text_width(t);
        draw.text(t, [at[0] + (16.0 - w) / 2.0, at[1] + 4.0], 0xFFFF_FFFF, true);
    }
}

/// An RS side button: 18 × 18, raised, green when on.
fn side_button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], i: u8, on: bool) {
    let (x, y) = (o[0] + r[0], o[1] + r[1]);
    draw.fill([x, y, 18.0, 18.0], 0xFF00_0000);
    draw.fill([x + 1.0, y + 1.0, 16.0, 16.0], 0xFFEE_EEEE);
    draw.fill([x + 2.0, y + 2.0, 15.0, 15.0], 0xFF55_5555);
    draw.fill([x + 2.0, y + 2.0, 14.0, 14.0], if on { 0xFF4E_9A4E } else { 0xFFA8_A8A8 });
    icon(draw, i, [x + 1.0, y + 1.0]);
}

fn side_icon(s: &ClientState, b: Side, flags: i32) -> (u8, bool) {
    match b {
        Side::View => (I_VIEW[(s.view as usize).min(3)], false),
        Side::Resource => (I_RESOURCE[(s.rtype as usize).min(2)], false),
        Side::Sort => (I_SORT[(s.sort as usize).min(3)], false),
        Side::Direction => (if s.reverse { I_ASC } else { I_DESC }, false),
        Side::SearchMode => (if s.autofocus { I_SEARCH_AUTO } else { I_SEARCH }, s.autofocus),
        Side::Size => (if s.size == 3 { I_STRETCH } else { I_SIZE[(s.size as usize).min(2)] }, false),
        Side::Import => (I_IMPORT, flags & F_IMPORT != 0),
        Side::Export => (I_EXPORT, flags & F_EXPORT != 0),
        // 2.3.1: lit in exact mode.
        Side::FilterMode => (if flags & F_EXCEPT != 0 { I_BLACK } else { I_WHITE }, flags & F_EXACT != 0),
        Side::Redstone => (crate::rscfg::IC_RS[((flags >> F_RS_SHIFT) & 3).min(2) as usize], false),
    }
}

fn client_draw(host: &dyn ClientHost, block: &str, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2]) {
    set_plain(block);
    let kind = kind_of_block(block);
    let plain = plain_craft();
    let pm = if kind == Kind::Crafting && !plain { pmode_of(get(data, D_FLAGS)) } else { PM_CRAFT };
    let proc = pm == PM_PROC;
    let at = |x: f32, y: f32| [o[0] + x, o[1] + y];
    let flags = get(data, D_FLAGS);
    with_client(|s| {
        s.kind = kind;
        s.pmode = pm;
        if s.fresh {
            s.fresh = false;
            s.focused = s.autofocus;
        }
        s.drawn_at = s.tick;
        let l = layout(kind, s.size);
        let power = flags & F_POWER != 0;
        // 1.19.0: Refined Storage's own textures, cut the way RS's GridScreen cuts them.
        // 2.6.6: RS 3.5's Portable Grid with a battery: `portable_grid.png` (room for the bar).
        let portable = crate::rs2::is_portable(block);
        let battery = if portable { portable_battery(data) } else { None };
        let tex = if kind == Kind::Crafting { if plain { RS_CRAFT_TEX } else { RS_PATTERN_TEX } } else if battery.is_some() { RS_PORTABLE_TEX } else { RS_GRID_TEX };
        let bottom_h = if kind == Kind::Crafting { if plain { RS_BOTTOM_CRAFT } else { RS_BOTTOM_PATTERN } } else { RS_BOTTOM_STORAGE };
        let drawn = draw.sprite(tex, [0.0, 0.0, MW, RS_TOP], [o[0] + MX, o[1], MW, RS_TOP], None);
        if drawn {
            for r in 0..l.rows {
                let src_y = RS_TOP + if r == 0 { 0.0 } else if r + 1 == l.rows { 2.0 * CELL } else { CELL };
                draw.sprite(tex, [0.0, src_y, MW, CELL], [o[0] + MX, o[1] + RS_TOP + r as f32 * CELL, MW, CELL], None);
            }
            let by = RS_TOP + l.rows as f32 * CELL;
            draw.sprite(tex, [0.0, RS_TOP + 3.0 * CELL, MW, bottom_h], [o[0] + MX, o[1] + by, MW, bottom_h], None);
            // 1.25.0: RS 2 draws the slots of each row with its row sprite.
            for r in 0..l.rows {
                draw.sprite(RS_ROW, [0.0, 0.0, 162.0, CELL], [o[0] + MX + 7.0, o[1] + RS_TOP + r as f32 * CELL, 162.0, CELL], None);
            }
            if kind == Kind::Crafting && !plain {
                if pm == PM_STONE {
                    // 2.6.0: the stonecutter type: the input, the arrow, the result list.
                    draw.sprite(RS_PATTERN_STONE, [0.0, 0.0, 140.0, 56.0], [o[0] + MX + 12.0, o[1] + by + 12.0, 140.0, 56.0], None);
                } else if pm == PM_SMITH {
                    // 2.6.0: the smithing table type: template, base, addition, the result.
                    draw.sprite(RS_PATTERN_SMITH, [0.0, 0.0, 98.0, 18.0], [o[0] + MX + 12.0, o[1] + by + 30.0, 98.0, 18.0], None);
                } else if proc {
                    // 1.39.0: RS 2's processing sprite: inputs (the matrix) and the outputs.
                    draw.sprite(RS_PROCESSING, [0.0, 0.0, 130.0, 54.0], [o[0] + MX + 12.0, o[1] + by + 12.0, 130.0, 54.0], None);
                    draw.sprite(RS_PROCESSING_MATRIX, [0.0, 0.0, 54.0, 54.0], [o[0] + MX + 12.0, o[1] + by + 12.0, 54.0, 54.0], None);
                    draw.sprite(RS_PROCESSING_MATRIX, [0.0, 0.0, 54.0, 54.0], [o[0] + l.proc_out[0] - 1.0, o[1] + by + 12.0, 54.0, 54.0], None);
                } else {
                    draw.sprite(RS_PATTERN_CRAFTING, [0.0, 0.0, 130.0, 54.0], [o[0] + MX + 12.0, o[1] + by + 12.0, 130.0, 54.0], None);
                }
            }
            // 2.6.6: RS 3.5's Portable Grid: its disc in a small panel left of the screen, at
            // (−27, 3) (`portable_grid.png` at 226, 0, 30 × 26).
            if portable {
                let p = [o[0] + MX - PORTABLE_DISC_W + 3.0, o[1] + 3.0, PORTABLE_DISC_W, PORTABLE_DISC_H];
                if !draw.sprite(RS_PORTABLE_TEX, [226.0, 0.0, PORTABLE_DISC_W, PORTABLE_DISC_H], p, None) {
                    panel_bg(draw, p[0], p[1], p[2], p[3]);
                    slot_frame(draw, o[0] + PORTABLE_DISC[0], o[1] + PORTABLE_DISC[1]);
                }
            }
        } else {
            // Without the textures (a resource pack removed them): the old flat look.
            panel_bg(draw, o[0] + MX, o[1], MW, l.h);
            if portable {
                panel_bg(draw, o[0] + MX - PORTABLE_DISC_W + 3.0, o[1] + 3.0, PORTABLE_DISC_W, PORTABLE_DISC_H);
            }
            let gr = grid_rect(&l);
            for r in 0..l.rows {
                for c in 0..COLS {
                    slot_frame(draw, o[0] + gr[0] + c as f32 * CELL, o[1] + gr[1] + r as f32 * CELL);
                }
            }
            inset(draw, [o[0] + l.scroll[0], o[1] + l.scroll[1], l.scroll[2], l.scroll[3]], 0xFF8B_8B8B);
            draw.fill([o[0] + l.search[0], o[1] + l.search[1], l.search[2], l.search[3]], 0xFF8B_8B8B);
            if portable {
                slot_frame(draw, o[0] + PORTABLE_DISC[0], o[1] + PORTABLE_DISC[1]);
            }
            for r in 0..3 {
                for c in 0..9 {
                    slot_frame(draw, o[0] + MX + 8.0 + c as f32 * 18.0, o[1] + l.inv_y + r as f32 * 18.0);
                }
            }
            for c in 0..9 {
                slot_frame(draw, o[0] + MX + 8.0 + c as f32 * 18.0, o[1] + l.inv_y + 58.0);
            }
            if kind == Kind::Crafting {
                for i in 0..9 {
                    slot_frame(draw, o[0] + l.matrix[0] + (i % 3) as f32 * CELL, o[1] + l.matrix[1] + (i / 3) as f32 * CELL);
                }
                if !plain {
                    for p in [l.blank, l.encoded] {
                        slot_frame(draw, o[0] + p[0], o[1] + p[1]);
                    }
                }
                let r = l.output;
                inset(draw, [o[0] + r[0], o[1] + r[1], r[2], r[3]], 0xFF8B_8B8B);
            }
        }
        // Side buttons, RS style (icons.png's button at 238,16 / 238,34 when on).
        // 2.6.6: RS 3.5's battery bar (`ProgressBarWidget` at 171, height − 81).
        if let Some(e) = battery {
            crate::rscfg::progress_bar(draw, [o[0] + PORTABLE_BAR[0], o[1] + l.h - 81.0, PORTABLE_BAR[2], PORTABLE_BAR[3]], e as f32 / crate::bateria::CAPACITY as f32);
        }
        for (i, b) in side_list(block, kind).iter().enumerate() {
            let (ic, on) = side_icon(s, *b, flags);
            let r = side_rect_for(block, i);
            if *b == Side::Redstone {
                // 2.6.0: RS 2's redstone mode sprites (the ports' sheet).
                crate::rscfg::button(draw, o, r, ic);
                continue;
            }
            let dst = [o[0] + r[0], o[1] + r[1], 18.0, 18.0];
            if draw.sprite(if on { RS_SIDE_BUTTON_ON } else { RS_SIDE_BUTTON }, [0.0, 0.0, 18.0, 18.0], dst, None) {
                icon(draw, ic, [dst[0] + 1.0, dst[1] + 1.0]);
            } else {
                side_button(draw, o, r, ic, on);
            }
        }
        // Title, RS's place (7, 7); shortened if it would reach the search field.
        let mut title = if kind == Kind::Crafting && !plain { tr!("rsh.pattern_grid").to_string() } else if kind == Kind::Crafting { tr!("rsh.crafting_grid").to_string() } else if crate::rs2::is_portable(block) { tr!("rsh.portable_grid").to_string() } else { tr!("rsh.grid").to_string() };
        if draw.text_width(&title) > l.search[0] - MX - 10.0 {
            title = if kind == Kind::Crafting && !plain { tr!("rsh.patterns").into() } else if kind == Kind::Crafting { tr!("rsh.crafting").into() } else { tr!("rsh.storage").into() };
        }
        draw.text(&title, at(MX + 7.0, 7.0), 0xFF40_4040, false);
        // Search field: RS draws the text straight on the textured box.
        let sr = l.search;
        // 1.40.0: no placeholder (RS 2's search field is empty until you type).
        let placeholder = false;
        let shown = {
            let mut t = s.search.clone();
            while draw.text_width(&t) > sr[2] - 8.0 && !t.is_empty() {
                t.remove(0);
            }
            if s.focused && (s.tick / 6) % 2 == 0 { format!("{t}_") } else { t }
        };
        // 2.3.0: as RS 2, a query that does not parse is written in red.
        let color = if placeholder {
            0xFFC0_C0C0
        } else if crate::consulta::valid(&s.search) {
            0xFFFF_FFFF
        } else {
            0xFFFF_5555
        };
        draw.text(&shown, at(sr[0] + 2.0, sr[1] + 2.0), color, true);

        // The items.
        let gr = grid_rect(&l);
        let vis = visible(s);
        // 1.40.0: as RS 2, no words in the list: empty while it loads or finds nothing, and
        // greyed out without energy.
        if !power {
            draw.fill([o[0] + gr[0] - 1.0, o[1] + gr[1] - 1.0, gr[2], gr[3]], 0x8020_2020);
        } else if !s.received || vis.is_empty() {
        } else {
            let first = s.scroll * COLS;
            for (slot, &i) in vis.iter().skip(first).take(COLS * l.rows).enumerate() {
                let e = &s.entries[i];
                let x = o[0] + gr[0] + (slot % COLS) as f32 * CELL;
                let y = o[1] + gr[1] + (slot / COLS) as f32 * CELL;
                // «+» for what only a pattern makes (RS's «Craft»); a green corner when also craftable.
                let label = if e.fluid.is_some() {
                    fluid_amount(e.count)
                } else if e.count == 0 && e.craft {
                    "+".to_string()
                } else {
                    compact(e.count)
                };
                // 1.37.0: RS 2's small count (half size, bottom right of the slot).
                if !draw.item_stack(&e.stack, [x, y], 16.0) {
                    draw.gui_draw_item_with(&e.stack, [x, y], Some(""));
                }
                small_count(draw, &label, x, y);
            }
        }
        // Scrollbar: the game's creative inventory knob (12 x 15), greyed when there is nothing to scroll.
        let sc = l.scroll;
        let ms = max_scroll(vis.len(), l.rows);
        let knob_h = 15.0;
        let track = (sc[3] - knob_h).max(0.0);
        let ky = if ms == 0 { 0.0 } else { track * s.scroll as f32 / ms as f32 };
        let kdst = [o[0] + sc[0], o[1] + sc[1] + ky, 12.0, knob_h];
        let knob = if ms == 0 { "minecraft:container/creative_inventory/scroller_disabled" } else { "minecraft:container/creative_inventory/scroller" };
        if !draw.sprite(knob, [0.0, 0.0, 12.0, 15.0], kdst, None) {
            draw.fill(kdst, 0xFF55_5555);
            draw.fill([kdst[0], kdst[1], 11.0, 14.0], 0xFFFF_FFFF);
            draw.fill([kdst[0] + 1.0, kdst[1] + 1.0, 10.0, 13.0], 0xFFC6_C6C6);
        }

        if kind == Kind::Crafting {
            // The output (RS's 24 × 24 box) and, on the pattern side, RS's «create pattern» button.
            let r = l.output;
            if pm == PM_STONE {
                // 2.6.0: the stonecutter's results, four a row, the chosen one pressed.
                let lr = stone_list_rect(&l);
                let ms = stone_max_scroll(s.stone.len());
                s.stone_scroll = s.stone_scroll.min(ms);
                for (slot, st) in s.stone.iter().enumerate().skip(s.stone_scroll * STONE_COLS).take(STONE_COLS * STONE_ROWS) {
                    let k = slot - s.stone_scroll * STONE_COLS;
                    let x = o[0] + lr[0] + (k % STONE_COLS) as f32 * 16.0;
                    let y = o[1] + lr[1] + (k / STONE_COLS) as f32 * 18.0;
                    let sprite = if slot as i32 == s.stone_sel { "minecraft:container/stonecutter/recipe_selected" } else { "minecraft:container/stonecutter/recipe" };
                    if !draw.sprite(sprite, [0.0, 0.0, 16.0, 18.0], [x, y, 16.0, 18.0], None) {
                        draw.fill([x, y, 16.0, 18.0], if slot as i32 == s.stone_sel { 0xFF7F_B27F } else { 0xFFC6_C6C6 });
                    }
                    if !draw.item_stack(st, [x, y + 1.0], 16.0) {
                        draw.gui_draw_item_with(st, [x, y + 1.0], Some(""));
                    }
                    if st.count() > 1 {
                        small_count(draw, &st.count().to_string(), x, y + 1.0);
                    }
                }
                let sc = stone_scroll_rect(&l);
                let track = sc[3] - 15.0;
                let ky = if ms == 0 { 0.0 } else { track * s.stone_scroll as f32 / ms as f32 };
                let knob = if ms == 0 { "minecraft:container/stonecutter/scroller_disabled" } else { "minecraft:container/stonecutter/scroller" };
                let kdst = [o[0] + sc[0], o[1] + sc[1] + ky, 12.0, 15.0];
                if !draw.sprite(knob, [0.0, 0.0, 12.0, 15.0], kdst, None) {
                    draw.fill(kdst, 0xFFC6_C6C6);
                }
            } else if pm == PM_SMITH {
                if let Some((stack, _)) = &s.output {
                    let p = smith_out(&l);
                    draw.gui_draw_item_with(stack, [o[0] + p[0], o[1] + p[1]], None);
                }
            } else if proc {
                // The processing outputs (ghost cells: what the machine gives back).
                for (i, st) in s.proc_out.iter().enumerate().take(9) {
                    let Some(st) = st else { continue };
                    let x = o[0] + l.proc_out[0] + (i % 3) as f32 * CELL;
                    let y = o[1] + l.proc_out[1] + (i / 3) as f32 * CELL;
                    if !draw.item_stack(st, [x, y], 16.0) {
                        draw.gui_draw_item_with(st, [x, y], Some(""));
                    }
                    if st.count() > 1 {
                        small_count(draw, &st.count().to_string(), x, y);
                    }
                }
            } else if let Some((stack, _)) = &s.output {
                draw.gui_draw_item_with(stack, [o[0] + r[0] + 5.0, o[1] + r[1] + 5.0], None);
                if stack.count() > 1 {
                    let n = stack.count().to_string();
                    let w = draw.text_width(&n);
                    draw.text(&n, at(r[0] + 22.0 - w, r[1] + 14.0), 0xFFFF_FFFF, true);
                }
            }
            let e = l.encode;
            let edst = [o[0] + e[0], o[1] + e[1], 16.0, 16.0];
            if !plain {
                // 2.4.2: RS 2's pattern type tabs, the chosen one lit (2.6.0: all four).
                for (i, icon_id) in PATTERN_TYPE_ICONS.iter().enumerate() {
                    let m = l.mode;
                    let mdst = [o[0] + m[0], o[1] + m[1] + i as f32 * 19.0, 18.0, 18.0];
                    let on = i as i32 == pm;
                    let tex = if on { RS_SIDE_BUTTON_ON } else { RS_SIDE_BUTTON };
                    if !draw.sprite(tex, [0.0, 0.0, 18.0, 18.0], mdst, None) {
                        draw.fill(mdst, if on { 0xFF8F_A8D8 } else { 0xFFA8_A8A8 });
                    }
                    if let Some(k) = Identifier::parse(icon_id).ok().and_then(|i| host.item_key(&i)) {
                        draw.item(k, [mdst[0] + 1.0, mdst[1] + 1.0], 16.0);
                    }
                }
            }
            if plain {
            } else if !draw.sprite("refined_storage_horizon:gui/rs/create_pattern", [0.0, 0.0, 16.0, 16.0], edst, None) {
                draw.fill(edst, 0xFF00_0000);
                draw.fill([edst[0] + 1.0, edst[1] + 1.0, 14.0, 14.0], 0xFFA8_A8A8);
                draw.text("↓", [edst[0] + 5.0, edst[1] + 4.0], 0xFF20_2020, false);
            }
            let c = clear_rect_for(&l, pm);
            if !draw.sprite("refined_storage_horizon:gui/rs/clear", [0.0, 0.0, 7.0, 7.0], [o[0] + c[0], o[1] + c[1], 7.0, 7.0], None) {
                draw.text("x", at(c[0], c[1]), 0xFF40_4040, false);
            }
        }
        // 1.40.0: RS 2's «Inventario» label only (the autocrafting line is in the Monitor).
        draw.text(tr!("rsh.inventory"), at(MX + 7.0, l.inv_label_y), 0xFF40_4040, false);
        // 1.22.0: no network/battery label here (RS's Grid has none); the grid greys out instead.
    });
}

/// The grid cell under `at` (relative to the screen), as an index into the visible page.
fn cell_at(l: &Layout, at: [f32; 2]) -> Option<usize> {
    let x = at[0] - l.grid[0];
    let y = at[1] - l.grid[1];
    if x < 0.0 || y < 0.0 {
        return None;
    }
    let (c, r) = ((x / CELL) as usize, (y / CELL) as usize);
    if c >= COLS || r >= l.rows {
        return None;
    }
    Some(r * COLS + c)
}

fn client_click(host: &dyn ClientHost, block: &str, data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    set_plain(block);
    let plain = plain_craft();
    let kind = kind_of_block(block);
    let pm = if kind == Kind::Crafting && !plain { pmode_of(get(data, D_FLAGS)) } else { PM_CRAFT };
    let proc = pm == PM_PROC;
    let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
    with_client(|s| {
        let l = layout(kind, s.size);
        for (i, b) in side_list(block, kind).iter().enumerate() {
            if !inside(side_rect_for(block, i), at) {
                continue;
            }
            s.focused = false;
            return match b {
                Side::View => {
                    s.view = if right { (s.view + 3) % 4 } else { (s.view + 1) % 4 };
                    s.scroll = 0;
                    None
                }
                Side::Resource => {
                    s.rtype = if right { (s.rtype + 2) % 3 } else { (s.rtype + 1) % 3 };
                    s.scroll = 0;
                    None
                }
                Side::Sort => {
                    s.sort = if right { (s.sort + 3) % 4 } else { (s.sort + 1) % 4 };
                    s.scroll = 0;
                    None
                }
                Side::Direction => {
                    s.reverse = !s.reverse;
                    s.scroll = 0;
                    None
                }
                Side::SearchMode => {
                    s.autofocus = !s.autofocus;
                    s.focused = s.autofocus;
                    None
                }
                Side::Size => {
                    s.size = if right { (s.size + 3) % 4 } else { (s.size + 1) % 4 };
                    s.scroll = 0;
                    // The server opens the menu again, so the screen takes the new size.
                    Some(B_REOPEN)
                }
                Side::Import => Some(B_IMPORT),
                Side::Export => Some(B_EXPORT),
                Side::FilterMode => Some(if right { B_FILTER_EXACT } else { B_FILTER_MODE }),
                Side::Redstone => Some(crate::rscfg::with_right(crate::rscfg::B_RS, right)),
            };
        }

        if kind == Kind::Crafting && !plain {
            if inside(l.mode, at) {
                s.focused = false;
                // Only another tab changes the type (2.6.0: one of four, 19 px apart).
                let tab = (((at[1] - l.mode[1]) / 19.0) as i32).clamp(0, 3);
                return if tab != pm { Some(B_PMODE + tab) } else { None };
            }
            if pm == PM_STONE {
                let lr = stone_list_rect(&l);
                if inside(lr, at) {
                    s.focused = false;
                    let c = ((at[0] - lr[0]) / 16.0) as usize;
                    let r = ((at[1] - lr[1]) / 18.0) as usize;
                    let i = (s.stone_scroll + r) * STONE_COLS + c.min(STONE_COLS - 1);
                    return (i < s.stone.len() && (i as i32) < STONE_MAX).then_some(B_STONE_SEL + i as i32);
                }
                let sc = stone_scroll_rect(&l);
                if inside(sc, at) {
                    s.focused = false;
                    let ms = stone_max_scroll(s.stone.len());
                    let f = ((at[1] - sc[1]) / sc[3]).clamp(0.0, 1.0);
                    s.stone_scroll = (f * ms as f32).round() as usize;
                    return None;
                }
            }
            if proc {
                let p = l.proc_out;
                if at[0] >= p[0] && at[0] < p[0] + 3.0 * CELL && at[1] >= p[1] && at[1] < p[1] + 3.0 * CELL {
                    s.focused = false;
                    let i = ((at[1] - p[1]) / CELL) as i32 * 3 + ((at[0] - p[0]) / CELL) as i32;
                    return Some(if right { B_PROC_CLR + i } else { B_PROC_SET + i });
                }
            }
        }
        if kind == Kind::Crafting {
            if !plain && inside(l.encode, at) {
                s.focused = false;
                return Some(B_ENCODE);
            }
            if inside(clear_rect_for(&l, pm), at) {
                s.focused = false;
                return Some(B_CLEAR);
            }
            if pm == PM_CRAFT && inside(l.output, at) {
                s.focused = false;
                return Some(if shift { B_CRAFT_MAX } else { B_CRAFT });
            }
        }
        if inside(l.search, at) {
            s.focused = true;
            if right {
                s.search.clear();
                s.scroll = 0;
            }
            return None;
        }
        s.focused = false;
        if inside(l.scroll, at) {
            let ms = max_scroll(visible(s).len(), l.rows);
            let f = ((at[1] - l.scroll[1]) / l.scroll[3]).clamp(0.0, 1.0);
            s.scroll = (f * ms as f32).round() as usize;
            return None;
        }
        let cell = cell_at(&l, at)?;
        let vis = visible(s);
        let entry = vis.get(s.scroll * COLS + cell).map(|&i| &s.entries[i]);
        let index = entry.map_or(EMPTY_CELL, |e| e.index);
        // 1.46.0: a fluid: the click goes with the bucket on the cursor.
        if let Some(e) = entry
            && e.fluid.is_some()
        {
            return Some(FLUID_FLAG | (e.index as i32 & 0xFFFF));
        }
        // 1.14.0: a crafting request: what only a pattern makes (count 0), or Ctrl + click on
        // anything a pattern makes. Left 1, right 16, shift 64. Carrying an item still stores it.
        // 1.46.0: Alt + click asks for crafting too (RS 2's alternative to Ctrl on some keyboards).
        let ctrl = host.is_key_down("key.keyboard.left.control")
            || host.is_key_down("key.keyboard.right.control")
            || host.is_key_down("key.keyboard.left.alt")
            || host.is_key_down("key.keyboard.right.alt");
        if let Some(e) = entry
            && e.craft
            && (e.count == 0 || ctrl)
        {
            // 1.43.0: RS 2 opens its autocrafting preview: amount, resources, Start.
            s.focused = false;
            s.dlg = Some(CraftDlg {
                key: e.key.clone(),
                stack: e.stack.clone(),
                name: e.name.clone(),
                amount: if shift { "64".into() } else { "1".into() },
                notify: false,
                asked: String::new(),
                edited_at: 0,
                send_mode: 0,
                tag: String::new(),
                state: -1,
                rows: Vec::new(),
                tree: Vec::new(),
                tree_view: false,
                scroll: 0,
                origin: [0.0, 0.0],
            });
            return None;
        }
        let mode = if shift { MODE_SHIFT } else if right { MODE_HALF } else { MODE_STACK };
        Some(grid_button(s.version, mode, index))
    })
}

fn client_tooltip(_host: &dyn ClientHost, block: &str, data: &[i32], at: [f32; 2]) -> Vec<String> {
    if dialog_open() {
        return Vec::new();
    }
    set_plain(block);
    let kind = kind_of_block(block);
    let flags = get(data, D_FLAGS);
    with_client(|s| {
        let l = layout(kind, s.size);
        for (i, b) in side_list(block, kind).iter().enumerate() {
            if !inside(side_rect_for(block, i), at) {
                continue;
            }
            return match b {
                Side::Redstone => {
                    let mut v = crate::rscfg::redstone_tip((flags >> F_RS_SHIFT) & 3);
                    if flags & F_RS_OFF != 0 {
                        v.push(format!("§c{}", tr!("rsh.grid_off_by_redstone")));
                    }
                    v
                }
                Side::View => vec![
                    tr!("rsh.view_type", [tr!("rsh.all"), tr!("rsh.not_autocraftable"), tr!("rsh.autocraftable"), tr!("rsh.view_stored")][(s.view as usize).min(3)]),
                    tr!("rsh.click_change_2").into(),
                ],
                Side::Resource => vec![
                    tr!("rsh.resource_type", [tr!("rsh.all"), tr!("rsh.item"), tr!("rsh.fluid")][(s.rtype as usize).min(2)]),
                    tr!("rsh.click_change_2").into(),
                ],
                Side::Sort => vec![tr!("rsh.sorting_type", sort_name(s.sort)), tr!("rsh.click_quantity_name_id_last_modified").into()],
                Side::Direction => vec![tr!("rsh.sorting_direction", direction_name(s.sort, s.reverse)), tr!("rsh.click_reverse").into()],
                Side::SearchMode => vec![
                    if s.autofocus { tr!("rsh.search_automatic").into() } else { tr!("rsh.search_normal").into() },
                    if s.autofocus { tr!("rsh.you_can_type_as_soon_as_it_opens").into() } else { tr!("rsh.click_the_search_bar_to_type").into() },
                    tr!("rsh.click_change").into(),
                ],
                Side::Size => vec![
                    tr!("rsh.size_rows", size_name(s.size), rows_for(kind, s.size)),
                    tr!("rsh.click_change_the_menu_reopens").into(),
                ],
                Side::Import => vec![
                    tr!("rsh.import", if flags & F_IMPORT != 0 { tr!("rsh.yes") } else { tr!("rsh.no") }),
                    tr!("rsh.puts_into_storage_what_the_inventories").into(),
                    tr!("rsh.next_to_the_grid_hold_if_it_passes_the_f").into(),
                ],
                Side::Export => vec![
                    tr!("rsh.export", if flags & F_EXPORT != 0 { tr!("rsh.yes") } else { tr!("rsh.no") }),
                    tr!("rsh.keeps_a_stack_of_each_filtered_item").into(),
                    tr!("rsh.in_the_inventories_next_to_the_grid").into(),
                ],
                Side::FilterMode => vec![
                    if flags & F_EXCEPT != 0 { tr!("rsh.filter_blacklist").into() } else { tr!("rsh.filter_whitelist").into() },
                    tr!("rsh.when_importing_only_all_but_the_list").into(),
                    crate::rscfg::exact_line(flags & F_EXACT != 0),
                    tr!("rsh.right_click_exact_fuzzy").into(),
                ],
            };
        }
        let ups = PanelUps::unpack(get(data, D_UPS_A), get(data, D_UPS_B));
        if false && inside(l.energy, at) {
            let power = flags & F_POWER != 0;
            return vec![
                if power { tr!("rsh.powered").into() } else { tr!("rsh.no_energy").into() },
                tr!("rsh.controller_k_fe", get(data, D_NET_K).max(0)),
                tr!("rsh.uses_s_idle_and_per_move", get(data, D_IDLE), ups.cost(COST_PLAYER)),
                tr!("rsh.disk_drives_and_blocks_joined_by_cable", get(data, D_SOURCES), get(data, D_RADIUS)),
                tr!("rsh.energy_comes_through_the_cable_from").into(),
                tr!("rsh.the_controller_one_per_network").into(),
            ];
        }
        if inside(l.status, at) && !s.status.is_empty() {
            return vec![tr!("rsh.autocrafting").into(), format!("§7{}", s.status)];
        }
        let plain = plain_craft();
        let pm = if kind == Kind::Crafting && !plain { pmode_of(flags) } else { PM_CRAFT };
        let proc = pm == PM_PROC;
        if kind == Kind::Crafting && !plain && inside(l.mode, at) {
            // 2.6.0: each tab names its own type, as RS 2's pattern type buttons.
            let tab = (((at[1] - l.mode[1]) / 19.0) as i32).clamp(0, 3);
            let name = match tab {
                PM_PROC => tr!("rsh.mode_processing"),
                PM_STONE => tr!("rsh.mode_stonecutter"),
                PM_SMITH => tr!("rsh.mode_smithing"),
                _ => tr!("rsh.mode_crafting"),
            };
            return vec![name.into(), if tab == pm { format!("§7{}", tr!("rsh.pattern_type_selected")) } else { tr!("rsh.click_to_change").into() }];
        }
        if kind == Kind::Crafting && pm == PM_STONE {
            let lr = stone_list_rect(&l);
            if inside(lr, at) {
                let c = ((at[0] - lr[0]) / 16.0) as usize;
                let r = ((at[1] - lr[1]) / 18.0) as usize;
                let i = (s.stone_scroll + r) * STONE_COLS + c.min(STONE_COLS - 1);
                if let Some(st) = s.stone.get(i) {
                    return vec![format!("{} ×{}", _host.hover_name(st), st.count()), format!("§7{}", tr!("rsh.stone_click_choose"))];
                }
                return vec![tr!("rsh.mode_stonecutter").into(), format!("§7{}", tr!("rsh.stone_put_input"))];
            }
            if inside(slot_rect(l.matrix_cell(STONE_IN)), at) {
                return Vec::new();
            }
        }
        if kind == Kind::Crafting && pm == PM_SMITH {
            let p = smith_out(&l);
            if inside(slot_rect(p), at) {
                return match &s.output {
                    Some((st, name)) => vec![format!("{name} ×{}", st.count())],
                    None => vec![tr!("rsh.result").into(), format!("§7{}", tr!("rsh.smith_put_inputs"))],
                };
            }
        }
        if kind == Kind::Crafting && proc {
            let p = l.proc_out;
            if at[0] >= p[0] && at[0] < p[0] + 3.0 * CELL && at[1] >= p[1] && at[1] < p[1] + 3.0 * CELL {
                return vec![tr!("rsh.output").into(), tr!("rsh.click_with_an_item_what_the_machine_give").into(), tr!("rsh.right_click_clear_2").into()];
            }
        }
        if kind == Kind::Crafting && !plain {
            if inside(l.encode, at) {
                return vec![tr!("rsh.encode_pattern").into()];
            }
            if inside(slot_rect(l.blank), at) {
                return vec![tr!("rsh.blank_pattern").into()];
            }
            if inside(slot_rect(l.encoded), at) {
                return vec![tr!("rsh.encoded_pattern").into(), tr!("rsh.put_it_in_an_autocrafter").into()];
            }
        }
        if kind == Kind::Storage && inside(filter_rect(&l), at) {
            return vec![
                tr!("rsh.cable_network").into(),
                tr!("rsh.disk_drives_and_blocks_joined_by_cable", get(data, D_SOURCES), get(data, D_RADIUS)),
                tr!("rsh.storage_is_only_the_disks_in_the_disk_dr").into(),
                tr!("rsh.for_chests_use_an_importer_exporter_or_i").into(),
            ];
        }
        if kind == Kind::Crafting {
            if inside(clear_rect_for(&l, pm), at) {
                return vec![tr!("rsh.clear_the_grid").into(), tr!("rsh.returns_the_items_to_storage").into()];
            }
            if pm == PM_CRAFT && inside(l.output, at) {
                let mut v = match &s.output {
                    Some((st, name)) => vec![format!("{name} ×{}", st.count())],
                    None => vec![tr!("rsh.result").into(), tr!("rsh.put_a_recipe_in_the_3x3_grid").into()],
                };
                v.push(tr!("rsh.click_craft_shift_as_many_as_possible").into());
                v.push(tr!("rsh.it_refills_itself_from_storage").into());
                return v;
            }
        }
        // 2.1.4: only the Rejilla portátil has a slot there (its disc).
        if crate::rs2::is_portable(block) && inside(slot_rect(PORTABLE_DISC), at) {
            return vec![tr!("rsh.portable_grid").into(), tr!("rsh.portable_disk_slot").into()];
        }
        if let Some(e) = portable_battery(data).filter(|_| crate::rs2::is_portable(block))
            && inside([PORTABLE_BAR[0], l.h - 81.0, PORTABLE_BAR[2], PORTABLE_BAR[3]], at)
        {
            return vec![tr!("rsh.battery_stored", thousands(e as u64), thousands(crate::bateria::CAPACITY as u64))];
        }
        if inside(l.search, at) {
            // 2.4.2: RS 2's search tooltip, word for word.
            return vec![
                tr!("rsh.search_rs2_title").into(),
                format!("§7{}", tr!("rsh.search_rs2_mod")),
                format!("§7{}", tr!("rsh.search_rs2_tag")),
                format!("§7{}", tr!("rsh.search_rs2_tooltip")),
            ];
        }
        let Some(cell) = cell_at(&l, at) else { return Vec::new() };
        let vis = visible(s);
        let Some(&i) = vis.get(s.scroll * COLS + cell) else { return Vec::new() };
        let e = &s.entries[i];
        if e.fluid.is_some() {
            return vec![
                e.name.clone(),
                tr!("rsh.mb_in_storage", crate::extras::thousands(e.count.min(u32::MAX as u64) as u32)),
                tr!("rsh.empty_bucket_takes_1000_mb_full_bucket_p").into(),
            ];
        }
        // 2.4.2: RS 2's lines: the name, «64 total», and «Click / CTRL + click to autocraft».
        let mut v = vec![e.name.clone()];
        if e.count > 0 {
            v.push(format!("§7{}", tr!("rsh.n_total", thousands(e.count))));
        }
        if e.craft {
            v.push(if e.count == 0 { format!("§6{}", tr!("rsh.click_to_autocraft")) } else { format!("§6{}", tr!("rsh.ctrl_click_to_autocraft")) });
        }
        v
    })
}

/// Search typing.
pub fn on_char(c: char) -> bool {
    with_client(|s| {
        let tick = s.tick;
        if let Some(d) = s.dlg.as_mut() {
            if c.is_ascii_digit() && d.amount.len() < 7 {
                if d.amount == "0" {
                    d.amount.clear();
                }
                d.amount.push(c);
                d.edited_at = tick;
            }
            return true;
        }
        if !s.focused {
            return false;
        }
        // 2.3.0: room for RS 2's longer queries.
        if !c.is_control() && s.search.chars().count() < 64 {
            s.history_at = None;
            s.search.push(c);
            s.scroll = 0;
        }
        true
    })
}

pub fn on_key(key: &str) -> bool {
    let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
    with_client(|s| {
        let tick = s.tick;
        if let Some(d) = s.dlg.as_mut() {
            match name {
                "escape" => s.dlg = None,
                "backspace" => {
                    d.amount.pop();
                    d.edited_at = tick;
                }
                "enter" | "keypad.enter" if d.state == 0 && d.tag == d.want() => d.send_mode = if d.notify { 3 } else { 1 },
                _ => {}
            }
            // Every key stays in the window (E would close the screen).
            return true;
        }
        if !s.focused {
            // 1.46.0: RS 2's «Enfocar la barra de búsqueda» (Tab).
            if name == "tab" {
                s.focused = true;
                return true;
            }
            return false;
        }
        match name {
            "enter" | "keypad.enter" => {
                // 2.3.0: RS 2 keeps the searches made in its history.
                remember_search(s);
                s.focused = false;
            }
            "escape" | "tab" => s.focused = false,
            "backspace" => {
                s.history_at = None;
                s.search.pop();
                s.scroll = 0;
            }
            // 2.3.0: RS 2's search history: Up goes back, Down forward.
            "up" | "down" if !s.history.is_empty() => {
                let last = s.history.len() - 1;
                let at = match (s.history_at, name) {
                    (None, "up") => Some(last),
                    (None, _) => None,
                    (Some(i), "up") => Some(i.saturating_sub(1)),
                    (Some(i), _) if i < last => Some(i + 1),
                    (Some(_), _) => None,
                };
                s.history_at = at;
                s.search = at.map(|i| s.history[i].clone()).unwrap_or_default();
                s.scroll = 0;
            }
            _ => {}
        }
        true
    })
}

/// 1.43.0: whether RS 2's autocrafting preview is open over the panel.
pub fn dialog_open() -> bool {
    with_client(|s| s.dlg.is_some())
}

/// Text at half size, as RS 2 writes the preview's numbers.
fn half_text(draw: &mut dyn DrawContext, label: &str, x: f32, y: f32, color: u32) {
    let ops = vec![mod_api::client::hud_layout::PoseOp::Translate(x, y), mod_api::client::hud_layout::PoseOp::Scale(0.5, 0.5)];
    let draws = [GuiDraw::Push(ops), GuiDraw::Text { text: Text::literal(label), x: 0, y: 0, color, shadow: false }, GuiDraw::Pop];
    if draw.gui_paint(&draws).is_err() {
        draw.text(label, [x, y], color, false);
    }
}

fn dlg_button(draw: &mut dyn DrawContext, r: [f32; 4], label: &str, enabled: bool, hover: bool) {
    let (x, y, w, h) = (r[0], r[1], r[2], r[3]);
    draw.fill([x, y, w, h], 0xFF00_0000);
    let face = if !enabled { 0xFF5A_5A5A } else if hover { 0xFF7E_88BF } else { 0xFF6F_6F6F };
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], face);
    if enabled {
        draw.fill([x + 1.0, y + 1.0, w - 2.0, 1.0], 0xFFAA_AAAA);
        draw.fill([x + 1.0, y + 1.0, 1.0, h - 2.0], 0xFFAA_AAAA);
        draw.fill([x + 1.0, y + h - 2.0, w - 2.0, 1.0], 0xFF38_3838);
        draw.fill([x + w - 2.0, y + 1.0, 1.0, h - 2.0], 0xFF38_3838);
    }
    let tw = draw.text_width(label);
    draw.text(label, [x + (w - tw) / 2.0, y + (h - 8.0) / 2.0], if enabled { 0xFFFF_FFFF } else { 0xFFA0_A0A0 }, true);
}

fn dlg_inc_label(n: i64) -> String {
    if n > 0 { format!("+{n}") } else { n.to_string() }
}

/// 1.43.0: RS 2's autocrafting preview, drawn over the panel and everything on it.
pub fn draw_dialog(draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    with_client(|s| {
        let tick = s.tick;
        let Some(d) = s.dlg.as_mut() else { return };
        let o = [
            (screen.rect[0] + (screen.rect[2] - DLG_W) / 2.0).round(),
            (screen.rect[1] + (screen.rect[3] - DLG_H) / 2.0).round().max(2.0),
        ];
        d.origin = o;
        let m = [screen.mouse[0] - o[0], screen.mouse[1] - o[1]];
        let r = |q: [f32; 4]| [o[0] + q[0], o[1] + q[1], q[2], q[3]];
        draw.fill([-4000.0, -4000.0, 12000.0, 12000.0], 0xA010_1010);
        if !draw.sprite(DLG_TEX, [0.0, 0.0, DLG_W, DLG_H], [o[0], o[1], DLG_W, DLG_H], None) {
            machine_frame(draw, o, DLG_W, DLG_H, "");
        }
        text_fit(draw, tr!("rsh.autocrafting_preview"), [o[0] + 7.0, o[1] + 7.0], DLG_W - 14.0, DARK_TEXT, false);
        // Amount: the field, its six buttons, the item and «Máx».
        if !draw.sprite(DLG_TEX, [DLG_FIELD[0], DLG_FIELD[1], DLG_FIELD[2], DLG_FIELD[3]], r(DLG_FIELD), None) {
            draw_inset(draw, r(DLG_FIELD), 0xFF8B_8B8B);
        }
        let caret = if (tick / 6).is_multiple_of(2) { "_" } else { "" };
        draw.text(&format!("{}{caret}", d.amount), [o[0] + DLG_FIELD[0] + 4.0, o[1] + DLG_FIELD[1] + 2.0], 0xFFFF_FFFF, true);
        for (x, y, n) in DLG_INC {
            let b = [x, y, DLG_BTN[0], DLG_BTN[1]];
            dlg_button(draw, r(b), &dlg_inc_label(n), true, inside(b, m));
        }
        draw.item_stack(&d.stack, [o[0] + DLG_SLOT[0] + 5.0, o[1] + DLG_SLOT[1] + 5.0], 16.0);
        dlg_button(draw, r(DLG_MAXB), tr!("rsh.max"), true, inside(DLG_MAXB, m));
        // The request on the left: its name and how it stands.
        text_fit(draw, &d.name, [o[0] + 7.0, o[1] + 26.0], 64.0, DARK_TEXT, false);
        let fresh = d.tag == d.want();
        let (line, color) = match (fresh, d.state) {
            (false, _) | (_, -1) => (tr!("rsh.calculating"), 0xFF60_6060),
            (_, 0) => (tr!("rsh.ready_to_craft"), 0xFF2E_7D32),
            (_, 1) => (tr!("rsh.missing_resources_2"), 0xFFB0_2020),
            (_, 2) => (tr!("rsh.no_pattern"), 0xFFB0_2020),
            _ => (tr!("rsh.request_too_large"), 0xFFB0_2020),
        };
        text_fit(draw, line, [o[0] + 7.0, o[1] + 52.0], 64.0, color, false);
        // The list: three resources a row, as RS 2's list view.
        if !draw.sprite(DLG_LIST_TEX, [0.0, 0.0, DLG_LIST[2], DLG_LIST[3]], r(DLG_LIST), None) {
            draw_inset(draw, r(DLG_LIST), 0xFFDA_DADA);
        }
        let total_rows = if d.tree_view { 0 } else { d.rows.len().div_ceil(3) };
        let ms = d.max_scroll();
        d.scroll = d.scroll.min(ms);
        let mut tip: Option<Vec<String>> = None;
        dlg_button(draw, r(DLG_STYLE), if d.tree_view { tr!("rsh.view_tree") } else { tr!("rsh.view_list") }, true, inside(DLG_STYLE, m));
        if d.tree_view {
            let x0 = o[0] + DLG_LIST[0] + 1.0;
            for vl in 0..DLG_TREE_LINES {
                let Some((depth, st, name, qty, kind)) = d.tree.get(d.scroll + vl) else { break };
                let y = o[1] + DLG_LIST[1] + 2.0 + vl as f32 * 20.0;
                let x = x0 + 3.0 + (*depth).min(10) as f32 * 10.0;
                if *depth > 0 {
                    draw.fill([x - 7.0, y + 8.0, 5.0, 1.0], 0xFF8B_8B8B);
                    draw.fill([x - 7.0, y - 3.0, 1.0, 12.0], 0xFF8B_8B8B);
                }
                let (bg, word, col) = match kind {
                    2 => (0x60F0_4040, tr!("rsh.missing_2"), 0xFFB0_2020),
                    1 => (0x4040_80F0, tr!("rsh.to_craft_2"), DARK_TEXT),
                    _ => (0, tr!("rsh.available_2"), 0xFF50_5050),
                };
                if bg != 0 {
                    draw.fill([x - 1.0, y - 1.0, (x0 + 227.0 - x).max(20.0), 18.0], bg);
                }
                draw.item_stack(st, [x, y], 16.0);
                let label = tr!("rsh.x", word, compact(*qty), name);
                text_fit(draw, &label, [x + 19.0, y + 4.0], (x0 + 225.0 - x - 19.0).max(10.0), col, false);
            }
        }
        for vr in 0..DLG_ROWS {
            let row = d.scroll + vr;
            if row >= total_rows {
                break;
            }
            let y = o[1] + DLG_LIST[1] + 1.0 + vr as f32 * 30.0;
            let x0 = o[0] + DLG_LIST[0] + 1.0;
            draw.sprite(DLG_ROW_TEX, [0.0, 0.0, 221.0, 30.0], [x0, y, 221.0, 30.0], None);
            for c in 0..3 {
                let Some((st, name, avail, craft, miss)) = d.rows.get(row * 3 + c) else { continue };
                let cx = x0 + c as f32 * 74.0;
                if *miss > 0 {
                    draw.fill([cx, y, 73.0, 29.0], 0x60F0_4040);
                } else if *craft > 0 {
                    draw.fill([cx, y, 73.0, 29.0], 0x4040_80F0);
                }
                let mut lines: Vec<(String, u32)> = Vec::new();
                if *miss > 0 {
                    lines.push((tr!("rsh.missing", compact(*miss)), 0xFFB0_2020));
                }
                if *avail > 0 {
                    lines.push((tr!("rsh.available", compact(*avail)), DARK_TEXT));
                }
                if *craft > 0 {
                    lines.push((tr!("rsh.to_craft", compact(*craft)), DARK_TEXT));
                }
                let ty = y + 15.0 - lines.len() as f32 * 3.5;
                for (i, (t, col)) in lines.iter().enumerate() {
                    half_text(draw, t, cx + 3.0, ty + i as f32 * 7.0, *col);
                }
                draw.item_stack(st, [cx + 54.0, y + 7.0], 16.0);
                if inside([cx - o[0], y - o[1], 73.0, 29.0], m) {
                    let mut t = vec![name.clone()];
                    t.extend(lines.iter().map(|(l, _)| format!("§7{l}")));
                    tip = Some(t);
                }
            }
        }
        let knob_y = if ms == 0 { 0.0 } else { (DLG_SCROLL[3] - 15.0) * d.scroll as f32 / ms as f32 };
        let knob = if ms == 0 { "minecraft:container/creative_inventory/scroller_disabled" } else { "minecraft:container/creative_inventory/scroller" };
        draw.sprite(knob, [0.0, 0.0, 12.0, 15.0], [o[0] + DLG_SCROLL[0], o[1] + DLG_SCROLL[1] + knob_y, 12.0, 15.0], None);
        // Notify, Cancel, Start.
        draw_inset(draw, r(DLG_NOTIFY), 0xFF8B_8B8B);
        if d.notify {
            draw.fill([o[0] + DLG_NOTIFY[0] + 2.0, o[1] + DLG_NOTIFY[1] + 2.0, 6.0, 6.0], 0xFFFF_FFFF);
        }
        draw.text(tr!("rsh.notify"), [o[0] + DLG_NOTIFY[0] + 13.0, o[1] + DLG_NOTIFY[1] + 1.0], DARK_TEXT, false);
        dlg_button(draw, r(DLG_CANCEL), tr!("rsh.cancel"), true, inside(DLG_CANCEL, m));
        let can = fresh && d.state == 0;
        dlg_button(draw, r(DLG_START), tr!("rsh.start"), can, can && inside(DLG_START, m));
        if inside(DLG_NOTIFY, m) || inside([DLG_NOTIFY[0], DLG_NOTIFY[1], 50.0, 10.0], m) {
            tip = Some(vec![tr!("rsh.notify").into(), tr!("rsh.tells_you_when_the_autocrafting_finishes").into()]);
        } else if inside(DLG_MAXB, m) {
            tip = Some(vec![tr!("rsh.max").into(), tr!("rsh.the_largest_amount_that_can_be_crafted").into(), tr!("rsh.with_what_is_in_storage").into()]);
        } else if inside(DLG_START, m) && !can && fresh && d.state == 1 {
            tip = Some(vec![tr!("rsh.missing_resources").into()]);
        }
        if let Some(t) = tip {
            let w = t.iter().map(|l| draw.text_width(l.trim_start_matches("§7").trim_start_matches("§c"))).fold(0.0f32, f32::max) + 8.0;
            let h = t.len() as f32 * 10.0 + 6.0;
            let x = screen.mouse[0] + 10.0;
            let y = screen.mouse[1] - 12.0;
            draw.fill([x, y, w, h], 0xF010_0010);
            draw.fill([x, y, w, 1.0], 0xFF50_00FF);
            draw.fill([x, y + h - 1.0, w, 1.0], 0xFF28_007F);
            for (i, l) in t.iter().enumerate() {
                let (txt, col) = if let Some(rest) = l.strip_prefix("§7") {
                    (rest, 0xFFAA_AAAA)
                } else if let Some(rest) = l.strip_prefix("§c") {
                    (rest, 0xFFFF_5555)
                } else {
                    (l.as_str(), 0xFFFF_FFFF)
                };
                draw.text(txt, [x + 4.0, y + 4.0 + i as f32 * 10.0], col, true);
            }
        }
    });
}

/// 1.43.0: a press while the preview is open: its buttons, nothing behind it.
pub fn dialog_press(screen: &ScreenView<'_>, button: i32) -> bool {
    with_client(|s| {
        let tick = s.tick;
        let Some(d) = s.dlg.as_mut() else { return false };
        if button != 0 && button != 1 {
            return true;
        }
        let m = [screen.mouse[0] - d.origin[0], screen.mouse[1] - d.origin[1]];
        for (x, y, n) in DLG_INC {
            if inside([x, y, DLG_BTN[0], DLG_BTN[1]], m) {
                let q = (d.amount.parse::<i64>().unwrap_or(0) + n).clamp(1, DLG_MAX as i64);
                d.amount = q.to_string();
                d.edited_at = tick;
                return true;
            }
        }
        if inside(DLG_FIELD, m) && button == 1 {
            d.amount.clear();
            d.edited_at = tick;
        } else if inside(DLG_MAXB, m) {
            d.send_mode = 2;
        } else if inside([DLG_NOTIFY[0], DLG_NOTIFY[1], 50.0, 10.0], m) {
            d.notify = !d.notify;
        } else if inside(DLG_CANCEL, m) {
            s.dlg = None;
        } else if inside(DLG_START, m) {
            if d.state == 0 && d.tag == d.want() {
                d.send_mode = if d.notify { 3 } else { 1 };
            }
        } else if inside(DLG_STYLE, m) {
            d.tree_view = !d.tree_view;
            d.scroll = 0;
        } else if inside(DLG_SCROLL, m) {
            let ms = d.max_scroll();
            let f = ((m[1] - DLG_SCROLL[1]) / DLG_SCROLL[3]).clamp(0.0, 1.0);
            d.scroll = (f * ms as f32).round() as usize;
        } else if !inside([0.0, 0.0, DLG_W, DLG_H], m) {
            s.dlg = None;
        }
        true
    })
}

/// Mouse wheel over the grid (or its scrollbar): scroll rows.
pub fn on_scroll(screen: &ScreenView<'_>, amount: f64) -> bool {
    let at = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
    let kind = screen_kind(screen);
    with_client(|s| {
        if let Some(d) = s.dlg.as_mut() {
            let ms = d.max_scroll();
            if amount > 0.0 {
                d.scroll = d.scroll.saturating_sub(1);
            } else if amount < 0.0 {
                d.scroll = (d.scroll + 1).min(ms);
            }
            return true;
        }
        let l = layout(kind, s.size);
        // 2.6.0: the stonecutter's result list scrolls under the mouse.
        if kind == Kind::Crafting && s.pmode == PM_STONE {
            let lr = stone_list_rect(&l);
            if inside([lr[0], lr[1], lr[2] + 14.0, lr[3]], at) {
                let ms = stone_max_scroll(s.stone.len());
                if amount > 0.0 {
                    s.stone_scroll = s.stone_scroll.saturating_sub(1);
                } else if amount < 0.0 {
                    s.stone_scroll = (s.stone_scroll + 1).min(ms);
                }
                return true;
            }
        }
        let gr = grid_rect(&l);
        if !inside([gr[0], gr[1], l.scroll[0] + l.scroll[2] - gr[0], gr[3]], at) {
            return false;
        }
        let ms = max_scroll(visible(s).len(), l.rows);
        if amount > 0.0 {
            s.scroll = s.scroll.saturating_sub(1);
        } else if amount < 0.0 {
            s.scroll = (s.scroll + 1).min(ms);
        }
        true
    })
}

/// The item tooltip lines of a panel.
pub fn tooltip(id: &str) -> Vec<String> {
    if id == DRIVE_BLOCK {
        return vec![
            tr!("rsh.holds_up_to_8_storage_disks").into(),
            tr!("rsh.the_disks_are_its_network_s_storage").into(),
            tr!("rsh.grids_joined_by_cable_store").into(),
            tr!("rsh.and_take_items_from_them").into(),
            tr!("rsh.right_click_open").into(),
        ];
    }
    let Some(t) = tier_of(id) else { return Vec::new() };
    let mut v = vec![
        tr!("rsh.shows_and_manages_the_disks_of_its_netwo").into(),
        tr!("rsh.joined_by_cable_to_a_controller").into(),
        tr!("rsh.range_upgrades_are_in_the_wireless").into(),
        tr!("rsh.within_blocks_of_a_wireless_transmitter", crate::rsnet::TRANSMITTER_RANGE as i64).into(),
        tr!("rsh.energy_from_the_controller").into(),
    ];
    if t > 1 {
        v.push(tr!("rsh.old_version_breaking_it_gives_the").into());
        v.push(tr!("rsh.grid_and_its_upgrades").into());
    }
    v
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn craft_button(version: u8, qty_code: u32, index: u32) -> i32 {
    CRAFT_FLAG | ((qty_code as i32 & 3) << 22) | ((version as i32 & 0x7F) << 15) | (index.min(EMPTY_CELL) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_tooltips_keep_whole_sentences() {
        let lines: Vec<String> = [
            "§7Puts into its network's disks what is",
            "§7in the inventory behind it (filter of up to 9)",
            "§e16 items/0.5 s · 6 per 16",
            "§8Join it with Cable",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let short = compact_lines(lines.clone(), false, false);
        assert!(short.iter().all(|l| !l.contains('…')), "{short:?}");
        assert_eq!(short.first().map(|l| l.starts_with("§7Puts")), Some(true));
        let text: String = short.iter().map(|l| split_codes(l).1).collect::<Vec<_>>().join(" ");
        assert!(text.contains("behind it (filter of up to 9)"), "{short:?}");
        assert!(short.iter().all(|l| visible_len(l) <= TIP_CHARS + 8), "{short:?}");
        assert_eq!(short.last().map(String::as_str), Some(tr!("rsh.shift_more")), "{short:?}");
        assert_eq!(compact_lines(lines.clone(), true, false), lines, "Shift shows everything");
        let joined = join_sentences(&["§7Items: 3/1024".into(), "§7Types: 1/64".into()]);
        assert_eq!(joined.len(), 2, "separate labels stay apart");
    }

    #[test]
    fn disc_room_and_plan() {
        // A disc that holds the item takes its free space at once.
        assert_eq!(disk_room(1024, 1000, 5, true, 0), 24);
        // Another one only on the second pass, and only under 64 types.
        assert_eq!(disk_room(1024, 0, 5, false, 0), 0);
        assert_eq!(disk_room(1024, 0, 5, false, 1), 1024);
        assert_eq!(disk_room(1024, 0, DISK_MAX_TYPES, false, 1), 0);
        assert_eq!(disk_room(0, 0, 0, true, 1), 0, "not a storage disc");
        assert_eq!(disk_room(1024, 2000, 1, true, 1), 0, "over capacity takes nothing");
        // 1k with the item (1000 used), empty 4k, full-of-types 16k.
        let discs = [(1024, 1000, 3, true), (4096, 0, 0, false), (16384, 0, 64, false)];
        let (put, left) = disk_plan(&discs, 100);
        assert_eq!(put, vec![24, 76, 0]);
        assert_eq!(left, 0);
        let (put, left) = disk_plan(&discs, 5000);
        assert_eq!(put, vec![24, 4096, 0]);
        assert_eq!(left, 880, "what the discs can't take is left over, never sent to a chest");
        assert_eq!(disk_capacity("refined_storage_horizon:disco_64k"), 65536);
        assert_eq!(disk_capacity("refined_storage_horizon:disco_patrones"), 0);
    }

    #[test]
    fn disks_1154() {
        assert_eq!(disk_capacity("refined_storage_horizon:disco_1k"), 1024);
        assert_eq!(disk_capacity("refined_storage_horizon:disco_4k"), 4096);
        assert_eq!(disk_capacity("refined_storage_horizon:disco_16k"), 16384);
        assert_eq!(disk_capacity("refined_storage_horizon:disco_64k"), 65536);
        assert_eq!(disk_capacity("refined_storage_horizon:disco_patrones"), 0, "a pattern disk stores no items");
        assert_eq!(disk_capacity("minecraft:chest"), 0);
        for v in [0u64, 1, 32767, 32768, 65536, 524_288] {
            let (h, l) = split15(v);
            assert!(h < 32768 && l < 32768);
            assert_eq!(join15(h, l), v);
        }
        assert_eq!(short_count(950), "950");
        assert_eq!(short_count(1200), "1,2k");
        assert_eq!(short_count(65536), "65k");
    }

    #[test]
    fn one_panel_and_its_upgrades() {
        assert_eq!(panel_tier(CRAFT_BLOCK), Some(1));
        assert!(is_network_block(crate::autocraft::BLOCK));
        assert!(is_network_block(DRIVE_BLOCK) && is_network_block(crate::autocraft::CONTROLLER));
        let none = PanelUps::default();
        assert_eq!(none.max_types(), 100_000, "RS 2 lists everything");
        // RS 2 panels have no upgrade slots: a hidden input, the portable grid's disc, the
        // crafting matrix and the patterns.
        assert_eq!(SLOTS, 2);
        assert_eq!(crate::rs2::PORTABLE_DISK, 1);
        assert_eq!(MATRIX, 1..10);
        assert_eq!((SLOT_BLANK, SLOT_ENCODED, CRAFT_SLOTS), (10, 11, 12));
        assert!(container().inputs.is_empty() && container_craft().inputs.is_empty(), "no hoppers into a grid");
    }

    #[test]
    fn craft_buttons_round_trip() {
        for (v, q, i) in [(0u8, 0u32, 0u32), (127, 2, 0x7FFF), (55, 1, 511)] {
            let id = craft_button(v, q, i);
            assert!(id > 0);
            assert_eq!(parse_craft(id), Some((v, q, i)));
            assert_eq!(parse_grid(id), None, "never read as a grid click");
            assert_eq!(parse_craft(grid_button(v, q, i)), None);
        }
        assert_eq!(parse_craft(B_ENCODE), None);
        assert_eq!([request_qty(0), request_qty(1), request_qty(2)], [1, 16, 64]);
    }

    #[test]
    fn pattern_types_2_6_0() {
        // The old processing flag still reads as processing; anything else unknown is crafting.
        let mut nbt = Compound::new();
        assert_eq!(pat_mode(&nbt), PM_CRAFT);
        for m in [PM_PROC, PM_STONE, PM_SMITH] {
            nbt.insert("modo_proc".into(), Tag::Int(m));
            assert_eq!(pat_mode(&nbt), m);
            assert_eq!(proc_mode(&nbt), m == PM_PROC);
        }
        nbt.insert("modo_proc".into(), Tag::Int(9));
        assert_eq!(pat_mode(&nbt), PM_CRAFT);
        assert_eq!(pmode_of(F_PROC), PM_PROC);
        assert_eq!(pmode_of(F_STONE | F_POWER), PM_STONE);
        assert_eq!(pmode_of(F_SMITH), PM_SMITH);
        assert_eq!(pmode_of(F_POWER), PM_CRAFT);
        // The cells each type uses.
        assert!(MATRIX.all(|i| mode_uses(PM_CRAFT, i) && mode_uses(PM_PROC, i)));
        assert_eq!(MATRIX.filter(|&i| mode_uses(PM_STONE, i)).collect::<Vec<_>>(), vec![STONE_IN]);
        assert_eq!(MATRIX.filter(|&i| mode_uses(PM_SMITH, i)).collect::<Vec<_>>(), SMITH_IN.to_vec());
        // Every flag fits a 16-bit data slot.
        let all = F_IMPORT | F_EXPORT | F_EXCEPT | F_POWER | F_TRUNC | F_PROC | (3 << F_RS_SHIFT) | F_RS_OFF | F_STONE | F_SMITH | F_EXACT;
        assert!(all < 1 << 15);
        assert_eq!(all.count_ones(), 12, "no two flags share a bit");
    }

    #[test]
    fn pattern_type_layout_2_6_0() {
        PLAIN_CRAFT.store(false, std::sync::atomic::Ordering::Relaxed);
        let l = layout(Kind::Crafting, 1);
        // The matrix's cells (each slot's hit box is 18 × 18 around its item corner).
        let cells: Vec<[f32; 4]> = MATRIX.map(|i| slot_rect(l.matrix_cell(i))).collect();
        let overlaps = |a: [f32; 4], b: [f32; 4]| a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
        // The stonecutter's list, its scroll bar and the clear buttons stay off the matrix
        // (its unused cells are still slots) and left of the pattern slots.
        for r in [stone_list_rect(&l), stone_scroll_rect(&l), clear_rect_for(&l, PM_STONE), clear_rect_for(&l, PM_SMITH), slot_rect(smith_out(&l))] {
            assert!(cells.iter().all(|c| !overlaps(*c, r)), "{r:?} over the matrix");
            assert!(r[0] + r[2] <= l.blank[0] - 1.0, "{r:?} over the pattern slots");
        }
        // The stonecutter input and the smithing cells sit on the sprites' frames.
        assert_eq!(l.matrix_cell(STONE_IN), [l.matrix[0], l.matrix[1] + CELL]);
        assert_eq!(smith_out(&l)[1], l.matrix_cell(SMITH_IN[0])[1]);
        // Four type tabs, 19 px apart, above the inventory label.
        assert_eq!(l.mode[3], 4.0 * 19.0 - 1.0);
        assert!(l.mode[1] + l.mode[3] <= l.inv_label_y);
    }

    #[test]
    fn grid_buttons_round_trip() {
        for (v, m, i) in [(0u8, 0u32, 0u32), (127, 2, 0x7FFF), (55, 1, 511)] {
            let id = grid_button(v, m, i);
            assert!(id > 0);
            assert_eq!(parse_grid(id), Some((v, m, i)));
        }
        assert_eq!(parse_grid(B_IMPORT), None);
        assert_eq!(parse_grid(4), None);
    }

    #[test]
    fn compact_counts() {
        assert_eq!(compact(0), "0");
        assert_eq!(compact(999), "999");
        assert_eq!(compact(1234), "1.2K");
        assert_eq!(compact(12_345), "12K");
        assert_eq!(compact(1_234_567), "1.2M");
        assert_eq!(compact(45_000_000), "45M");
    }

    #[test]
    fn storage_blocks() {
        assert!(is_storage_block("minecraft:chest"));
        assert!(is_storage_block("minecraft:trapped_chest"));
        assert!(is_storage_block("minecraft:barrel"));
        assert!(is_storage_block("minecraft:red_shulker_box"));
        assert!(is_storage_block("minecraft:hopper"));
        assert!(is_storage_block("storagedrawers:oak_full_drawers_1"));
        assert!(is_storage_block("create:item_vault_crate"));
        assert!(!is_storage_block("minecraft:ender_chest"));
        assert!(!is_storage_block("minecraft:furnace"));
        assert!(!is_storage_block("refined_storage_horizon:minero_1"));
        assert!(is_hopper("minecraft:hopper"));
    }

    #[test]
    fn double_chest_partner() {
        // A chest facing north: its left half has the right half to the east.
        assert_eq!(chest_partner([0, 0, 0], "left", "north"), Some([1, 0, 0]));
        assert_eq!(chest_partner([1, 0, 0], "right", "north"), Some([0, 0, 0]));
        assert_eq!(chest_partner([0, 0, 0], "left", "east"), Some([0, 0, 1]));
        assert_eq!(chest_partner([0, 0, 0], "single", "east"), None);
    }

    #[test]
    fn filter_rules() {
        let f = Filter::of_ids(vec!["minecraft:dirt".into()], false);
        assert!(f.imports("minecraft:dirt", false));
        assert!(!f.imports("minecraft:stone", false));
        // With export on: import only what isn't exported.
        assert!(!f.imports("minecraft:dirt", true));
        assert!(f.imports("minecraft:stone", true));
        let b = Filter::of_ids(vec!["minecraft:dirt".into()], true);
        assert!(!b.imports("minecraft:dirt", false));
        assert!(b.imports("minecraft:stone", false));
        assert!(Filter::default().imports("minecraft:stone", false));
        let mut ids: Vec<String> = Vec::new();
        for i in 1..=10 {
            toggle_filter(&mut ids, &format!("a:{i}"));
        }
        assert_eq!(ids.len(), 9);
        assert_eq!(ids[0], "a:2");
        toggle_filter(&mut ids, "a:3");
        assert_eq!(ids.len(), 8);
        assert!(!ids.contains(&"a:3".to_string()));
    }

    #[test]
    fn filter_exact_mode() {
        // An entry with its stack on file and one saved before 2.3.1 (no stack).
        let mut f = Filter::of_ids(vec!["minecraft:book".into(), "minecraft:dirt".into()], false);
        f.keys = vec!["{id:\"minecraft:book\",x:1}".into(), String::new()];
        // Fuzzy (the default, and every old save): only the item counts.
        assert!(f.passes("minecraft:book", Some("{id:\"minecraft:book\",x:2}")));
        assert!(!f.needs_key());
        f.exact = true;
        assert!(f.needs_key());
        assert!(f.passes("minecraft:book", Some("{id:\"minecraft:book\",x:1}")));
        assert!(!f.passes("minecraft:book", Some("{id:\"minecraft:book\",x:2}")));
        // No key known: by item. An old entry matches any stack of its item.
        assert!(f.passes("minecraft:book", None));
        assert!(f.passes("minecraft:dirt", Some("{id:\"minecraft:dirt\",y:1}")));
        let only = f.only(0);
        assert!(only.exact && only.ids == vec!["minecraft:book".to_string()] && only.keys.len() == 1);
        // Read from NBT: no exact key = fuzzy; a stack of another item is not lent to an entry.
        let mut nbt = Compound::new();
        nbt.insert(crate::FILTER_KEY.into(), Tag::String("minecraft:dirt".into()));
        let mut other = Compound::new();
        other.insert("id".into(), Tag::String("minecraft:stone".into()));
        nbt.insert(FILTER_STACKS_KEY.into(), Tag::List(vec![Tag::Compound(other)]));
        let r = Filter::read(&nbt);
        assert!(!r.exact && r.keys == vec![String::new()] && r.stacks[0].is_none());
    }

    #[test]
    fn take_amounts() {
        assert_eq!(take_amount(MODE_STACK, 64, 1000), 64);
        assert_eq!(take_amount(MODE_STACK, 64, 10), 10);
        assert_eq!(take_amount(MODE_HALF, 64, 1000), 32);
        assert_eq!(take_amount(MODE_HALF, 64, 5), 3);
        assert_eq!(take_amount(MODE_SHIFT, 16, 100), 16);
        assert_eq!(take_amount(MODE_STACK, 64, 0), 0);
    }

    #[test]
    fn snbt_text() {
        let mut c = Compound::new();
        c.insert("id".into(), Tag::String("minecraft:diamond_sword".into()));
        c.insert("count".into(), Tag::Int(1));
        let mut comps = Compound::new();
        comps.insert("minecraft:damage".into(), Tag::Int(5));
        comps.insert("minecraft:custom_name".into(), Tag::String("a \"b\"".into()));
        c.insert("components".into(), Tag::Compound(comps));
        let mut out = String::new();
        snbt_compound(&c, &mut out);
        assert_eq!(
            out,
            r#"{"components":{"minecraft:custom_name":"a \"b\"","minecraft:damage":5},"count":1,"id":"minecraft:diamond_sword"}"#
        );
        let mut o = String::new();
        snbt(&Tag::List(vec![Tag::Byte(1), Tag::Long(2)]), &mut o);
        assert_eq!(o, "[1b,2L]");
        let mut o = String::new();
        snbt(&Tag::Float(1.5f32.to_bits()), &mut o);
        assert_eq!(o, "1.5f");
        let mut o = String::new();
        snbt(&Tag::IntArray(vec![1, -2]), &mut o);
        assert_eq!(o, "[I;1,-2]");
    }

    /// Host test (`FakeHost`, the API's `testing` feature). 1.16.0: chests are never storage
    /// any more: even handed in as sources, nothing goes in, nothing is listed, nothing taken.
    #[test]
    #[ignore = "SDK 11cd443: FakeHost starts in the Packages phase and refuses block entity reads"]
    fn chests_are_never_storage() {
        use mod_api::prelude::ItemsHost;
        use mod_api::testing::FakeHost;
        let mut host = FakeHost::new();
        let ids = ["minecraft:cobblestone"].map(|s| Identifier::parse(s).unwrap());
        host.registries.resolve_items(ids).unwrap();
        host.level.set_block([2, 64, 0], "minecraft:chest");
        host.level.block_entity([2, 64, 0]).with_items(27);
        let key = |h: &FakeHost, id: &str| h.item_key(&Identifier::parse(id).unwrap()).unwrap();
        let cob = ItemStack::new(key(&host, "minecraft:cobblestone"), 50).unwrap();
        let level = host.level.level();
        let sources = vec![Source { pos: [2, 64, 0], kind: SRC_STORAGE }];
        assert!(level.capability(&mut host, &ITEMS, [2, 64, 0], None).is_some());
        let back = insert(&mut host, level, &sources, cob.clone()).expect("a chest takes nothing");
        assert_eq!(back.count(), 50);
        assert_eq!(host.level.block_entity_at([2, 64, 0]).unwrap().items.as_ref().unwrap().count("minecraft:cobblestone"), 0);
        // Something the player put in the chest by hand is not listed nor taken.
        host.level.block_entity([2, 64, 0]).items.as_mut().unwrap().slots[0] = Some(cob.clone());
        let level = host.level.level();
        assert!(aggregate(&mut host, level, &sources).is_empty());
        assert_eq!(extract(&mut host, level, &sources, &cob, 10), 0);
        assert!(find_proto(&mut host, level, &sources, cob.item()).is_none());
        assert_eq!(host.level.block_entity_at([2, 64, 0]).unwrap().items.as_ref().unwrap().count("minecraft:cobblestone"), 50, "untouched");
        let (list, truncated) = build_list(BTreeMap::new(), 64);
        assert!(list.is_empty() && !truncated);
    }

    /// 2.1.7: a shift-click on the player's inventory with a grid open goes to the network:
    /// the menu slot names the right inventory slot (27 main slots, then the hotbar), the
    /// grid's own slots keep the game's routing, and the slot keeps only what the network
    /// could not take.
    #[test]
    fn quick_move_from_inventory_into_network() {
        // Storage grid (2 slots), crafting grid (12 slots).
        for size in [SLOTS, CRAFT_SLOTS] {
            for own in 0..size {
                assert_eq!(quick_move_inventory_index(size, own), None, "grid slot {own} of {size}");
            }
            assert_eq!(quick_move_inventory_index(size, size), Some(9), "first main slot");
            assert_eq!(quick_move_inventory_index(size, size + 26), Some(35), "last main slot");
            assert_eq!(quick_move_inventory_index(size, size + 27), Some(0), "first hotbar slot");
            assert_eq!(quick_move_inventory_index(size, size + 35), Some(8), "last hotbar slot");
            assert_eq!(quick_move_inventory_index(size, size + 36), None, "past the menu");
        }
        // The whole stack stored: the slot ends empty.
        assert_eq!(quick_move_outcome(64, 0), QuickMove::All);
        // The network full halfway: the rest stays in the slot.
        assert_eq!(quick_move_outcome(64, 20), QuickMove::Rest(20));
        // The network took nothing: the stack stays.
        assert_eq!(quick_move_outcome(64, 64), QuickMove::Nothing);
        assert_eq!(quick_move_outcome(1, 0), QuickMove::All);
        // Shift held while clicking the grid with a carried stack: the whole stack, as a left
        // click; the grid's shift-click to the inventory is still a full stack.
        let id = grid_button(5, MODE_SHIFT, 42);
        assert_eq!(parse_grid(id), Some((5, MODE_SHIFT, 42)));
        assert_eq!(take_amount(MODE_SHIFT, 64, 100), 64);
    }

    #[test]
    fn versions_ignore_counts_but_not_items() {
        let a = version_of(["x", "y"]);
        assert_eq!(a, version_of(["x", "y"]));
        assert!(a < 128);
        // Very likely different (7 bits); these two are checked.
        assert_ne!(version_of(["minecraft:dirt"]), version_of(["minecraft:stone"]));
    }
}
