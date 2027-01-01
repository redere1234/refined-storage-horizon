//! 1.15.0: autocrafting, as Refined Storage does it — expanded.
//!
//! - **Patrón** (`patron`): a blank pattern. In the Rejilla de Fabricación, put one in the pattern
//!   slot, a recipe in the 3×3 matrix, and press «Codificar»: the recipe (each cell's item and
//!   the result) is written in a **Patrón codificado** (`patron_codificado`, in its
//!   `minecraft:custom_data`). A crafting table turns an encoded pattern back into a blank one.
//! - **Patrón de Procesado**: for external machines (fundidor, triturador, criador…).
//! - **Disco de Patrones**: holds up to 64 encoded patterns.
//! - **Almacén de Patrones**: exposes disks to nearby autocrafters.
//! - **Monitor de autofabricación**: view and cancel jobs from nearby storage panels.
//! - **Procesadores** (básico → mejorado → avanzado) as crafting materials.
//! - **Nuevas mejoras**: prioridad, lote, profundidad de sub-recetas.
//! - **Autofabricador**: a block with 9 pattern slots, electric (no battery: it draws from its
//!   cable network, 2 every second and 20 per craft). A Rejilla with an autocrafter
//!   in its radius shows what the patterns make in its grid (with a «+» when there are none
//!   stored) and a click asks for them: the panel plans the request against what storage holds
//!   (with Mejora de crafteo + Mejora de profundidad, also the ingredients other patterns make,
//!   up to 24 levels deep), then crafts it step by step with the storage's items and puts the
//!   result in storage.
//!
//! Jobs live in memory and in the panel's NBT (1.15.4: read back after a restart once the
//! patterns they use are heard again).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Mutex;

use mod_api::*;

use crate::almacen::{self, Key, Source, with};

pub const BLOCK: &str = "refined_storage_horizon:autocrafteador";
pub const ENTITY: &str = "autocrafteador";
pub const MENU: &str = "refined_storage_horizon:autocrafteador";
pub const PATTERN_BLANK: &str = "refined_storage_horizon:patron";
pub const PATTERN_ENCODED: &str = "refined_storage_horizon:patron_codificado";
pub const PATTERN_PROCESSING: &str = "refined_storage_horizon:patron_procesado";
pub const DISK: &str = "refined_storage_horizon:disco_patrones";
pub const MONITOR: &str = "refined_storage_horizon:monitor_crafteo";
pub const CONTROLLER: &str = "refined_storage_horizon:controlador_red";
pub const CONTROLLER_ENTITY: &str = "controlador_red";
pub const CONTROLLER_MENU: &str = "refined_storage_horizon:controlador_red";
pub const SLOTS: usize = 9;
/// 1.19.0: the Crafter screen's status band, and its height.
/// 2.4.2: no status band: RS 2's Autocrafter has the inventory right under the patterns.
const CR_BAND: f32 = 0.0;
const CR_H: f32 = 137.0 + CR_BAND;
/// 2.1.5: the side buttons live in 0..22 of the screen so their clicks land inside it; the
/// panel itself starts here.
const CR_X: f32 = 24.0;
/// Electricity per craft and every second being on.
pub const COST_CRAFT: u32 = 20;
pub const IDLE_COST: u32 = 2;
/// Most crafts one request may plan, and jobs waiting per panel.
/// 1.15.0: much larger for RS-like scale.
pub const MAX_CRAFTS: u64 = 16384;
pub const MAX_JOBS: usize = 32;
pub const MAX_DEPTH: u32 = 24;
const PAT_KEY: &str = "ayudantes_patron";
const DISK_KEY: &str = "ayudantes_disco_patrones";

pub fn container() -> ModContainer {
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: vec![],
        outputs: vec![],
        menu: Some(MENU.into()), ..Default::default() }
}

// ------------------------------------------------------------------------ patterns

/// An encoded pattern, read on the server.
#[derive(Clone)]
pub struct Pattern {
    /// The 9 cells (one item each, or none).
    pub inputs: Vec<Option<ItemStack>>,
    pub in_keys: Vec<Option<String>>,
    /// The result, with its count.
    pub output: ItemStack,
    pub out_key: String,
    /// 1.15.0: processing pattern (external machine: fundidor, triturador…).
    pub is_processing: bool,
    /// 2.6.0: RS 2's stonecutter ([`SPECIAL_STONECUTTER`]) and smithing table
    /// ([`SPECIAL_SMITHING`]) patterns; 0 for crafting and processing ones.
    pub special: u8,
}

/// 2.6.0: the pattern types RS 2's Pattern Grid adds to crafting and processing.
pub const SPECIAL_STONECUTTER: u8 = 2;
pub const SPECIAL_SMITHING: u8 = 3;
/// Where a pattern says its type (absent: crafting, or processing with `proc`).
const K_SPECIAL: &str = "tipo";

fn special_name(special: u8) -> Option<&'static str> {
    match special {
        SPECIAL_STONECUTTER => Some("stonecutter"),
        SPECIAL_SMITHING => Some("smithing_table"),
        _ => None,
    }
}

fn special_of(pat: &Compound) -> u8 {
    match pat.get(&K_SPECIAL.into()) {
        Some(Tag::String(s)) => match s.to_string_lossy().as_str() {
            "stonecutter" => SPECIAL_STONECUTTER,
            "smithing_table" => SPECIAL_SMITHING,
            _ => 0,
        },
        _ => 0,
    }
}

impl Pattern {
    /// The result as a stack of one.
    pub fn proto_out(&self) -> ItemStack {
        almacen::keep_count(self.output.clone(), 1).unwrap_or_else(|| self.output.clone())
    }

    /// What one craft takes, added up by item.
    pub fn needs(&self) -> Vec<(String, u64)> {
        let mut m: BTreeMap<String, u64> = BTreeMap::new();
        for k in self.in_keys.iter().flatten() {
            *m.entry(k.clone()).or_default() += 1;
        }
        m.into_iter().collect()
    }
}

pub(crate) fn custom_data(stack: &ItemStack) -> Option<Compound> {
    match stack.components()?.as_nbt().get(&"minecraft:custom_data".into())? {
        Tag::Compound(c) => Some(c.clone()),
        _ => None,
    }
}

/// 1.15.4: whether a pattern item already holds a recipe.
pub(crate) fn has_pattern(stack: &ItemStack) -> bool {
    pattern_nbt(stack).is_some()
}

/// The encoded pattern for `inputs` (9 cells, stacks of one) making `output`.
pub fn encode_pattern(host: &dyn Host, inputs: &[Option<ItemStack>], output: &ItemStack) -> Option<ItemStack> {
    encode_pattern_ex(host, inputs, output, false)
}

/// Encode a processing pattern (external machine).
pub fn encode_processing_pattern(host: &dyn Host, inputs: &[Option<ItemStack>], output: &ItemStack) -> Option<ItemStack> {
    encode_pattern_ex(host, inputs, output, true)
}

/// 2.6.0: a stonecutter or smithing table pattern (`special`), on the crafting pattern item.
pub fn encode_special_pattern(host: &dyn Host, inputs: &[Option<ItemStack>], output: &ItemStack, special: u8) -> Option<ItemStack> {
    encode_pattern_full(host, inputs, output, false, special)
}

fn encode_pattern_ex(host: &dyn Host, inputs: &[Option<ItemStack>], output: &ItemStack, processing: bool) -> Option<ItemStack> {
    encode_pattern_full(host, inputs, output, processing, 0)
}

fn encode_pattern_full(host: &dyn Host, inputs: &[Option<ItemStack>], output: &ItemStack, processing: bool, special: u8) -> Option<ItemStack> {
    let mut list = Vec::new();
    for cell in inputs.iter().take(9) {
        let c = match cell {
            Some(st) => st.to_nbt(host)?,
            None => Compound::new(),
        };
        list.push(Tag::Compound(c));
    }
    while list.len() < 9 {
        list.push(Tag::Compound(Compound::new()));
    }
    let mut pat = Compound::new();
    pat.insert("in".into(), Tag::List(list));
    pat.insert("out".into(), Tag::Compound(output.to_nbt(host)?));
    if processing {
        pat.insert("proc".into(), Tag::Byte(1));
    }
    if let Some(name) = special_name(special) {
        pat.insert(K_SPECIAL.into(), Tag::String(name.into()));
    }
    let mut data = Compound::new();
    data.insert(PAT_KEY.into(), Tag::Compound(pat));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let id = if processing { PATTERN_PROCESSING } else { PATTERN_ENCODED };
    let item = host.item_key(&Identifier::parse(id).ok()?)?;
    let mut st = ItemStack::new(item, 1)?;
    st.apply_components(&patch).ok()?;
    Some(st)
}

/// The pattern's compounds: (9 cells, result).
fn pattern_nbt(stack: &ItemStack) -> Option<(Vec<Compound>, Compound)> {
    let data = custom_data(stack)?;
    let Some(Tag::Compound(pat)) = data.get(&PAT_KEY.into()) else { return None };
    let Some(Tag::List(cells)) = pat.get(&"in".into()) else { return None };
    let Some(Tag::Compound(out)) = pat.get(&"out".into()) else { return None };
    let cells = cells.iter().map(|t| if let Tag::Compound(c) = t { c.clone() } else { Compound::new() }).collect();
    Some((cells, out.clone()))
}

/// 1.38.5: as in RS 2, holding Shift a pattern is drawn as the item it makes.
pub struct PatternIcon;

#[mod_api::horizon_part]
impl ItemPart for PatternIcon {
    fn item_decorations(&self, host: &dyn ClientHost, event: &mut ItemDecorationsEvent<'_>) {
        if !(host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift")) {
            return;
        }
        let Some((_, out)) = pattern_nbt(event.stack) else { return };
        let Some(output) = ItemStack::from_nbt(host, &out) else { return };
        let Ok(id) = Identifier::parse(&output.item().id(host)) else { return };
        let Some(key) = host.item_key(&id) else { return };
        let (x, y) = (event.x, event.y);
        // Over the pattern's own picture: the slot colour, then the result.
        event.draw.fill([x, y, 16.0, 16.0], 0xFF8B_8B8B);
        event.draw.item(key, [x, y], 16.0);
    }
}

pub fn read_pattern(host: &dyn Host, stack: &ItemStack) -> Option<Pattern> {
    // 1.15.4: processing patterns (their own item) are patterns too (before, the autocrafter
    // and the pattern disks ignored them).
    let id = stack.item().id(host);
    if id != PATTERN_ENCODED && id != PATTERN_PROCESSING {
        return None;
    }
    let (cells, out) = pattern_nbt(stack)?;
    let output = ItemStack::from_nbt(host, &out)?;
    let out_key = almacen::stack_key(host, &output)?;
    let mut inputs = Vec::with_capacity(9);
    let mut in_keys = Vec::with_capacity(9);
    for c in cells.iter().take(9) {
        if c.is_empty() {
            inputs.push(None);
            in_keys.push(None);
            continue;
        }
        let st = ItemStack::from_nbt(host, c)?;
        in_keys.push(Some(almacen::stack_key(host, &st)?));
        inputs.push(almacen::keep_count(st, 1));
    }
    while inputs.len() < 9 {
        inputs.push(None);
        in_keys.push(None);
    }
    if in_keys.iter().all(Option::is_none) {
        return None;
    }
    let is_processing = custom_data(stack)
        .and_then(|d| d.get(&PAT_KEY.into()).cloned())
        .and_then(|t| match t {
            Tag::Compound(c) => c.get(&"proc".into()).map(|_| true),
            _ => None,
        })
        .unwrap_or(false);
    let special = custom_data(stack)
        .and_then(|d| d.get(&PAT_KEY.into()).cloned())
        .map(|t| match t {
            Tag::Compound(c) => special_of(&c),
            _ => 0,
        })
        .unwrap_or(0);
    Some(Pattern { inputs, in_keys, output, out_key, is_processing, special })
}

fn compound_snbt(c: &Compound) -> String {
    let mut out = String::new();
    almacen::snbt_compound(c, &mut out);
    out
}

fn short_id(id: &str) -> String {
    id.strip_prefix("minecraft:").unwrap_or(id).to_string()
}

/// Tooltip lines of the patterns and the autocrafter.
pub fn tooltip(host: &dyn ClientHost, stack: &ItemStack, id: &str) -> Vec<String> {
    let id = crate::rsnet::canon(id);
    match id {
        PATTERN_BLANK => vec![
            tr!("rsh.encode_it_in_the_crafting_grid").into(),
            tr!("rsh.recipe_in_the_3x3_grid_encode").into(),
        ],
        PATTERN_ENCODED | PATTERN_PROCESSING if pattern_nbt(stack).is_some() => {
            let Some((cells, out)) = pattern_nbt(stack) else { return vec![tr!("rsh.empty_pattern").into()] };
            let mut v = Vec::new();
            // 2.6.0: RS 2 names the stonecutter and smithing table patterns' type.
            let special = custom_data(stack)
                .and_then(|d| d.get(&PAT_KEY.into()).cloned())
                .map(|t| if let Tag::Compound(c) = t { special_of(&c) } else { 0 })
                .unwrap_or(0);
            match special {
                SPECIAL_STONECUTTER => v.push(format!("§7{}", tr!("rsh.pattern_type_stonecutter"))),
                SPECIAL_SMITHING => v.push(format!("§7{}", tr!("rsh.pattern_type_smithing"))),
                _ => {}
            }
            match host.item_from_snbt(&compound_snbt(&out)) {
                Some(st) => v.push(tr!("rsh.makes_x", host.hover_name(&st), st.count())),
                None => v.push(tr!("rsh.unknown_result").into()),
            }
            let mut need: BTreeMap<String, u32> = BTreeMap::new();
            for c in cells.iter().filter(|c| !c.is_empty()) {
                let name = host.item_from_snbt(&compound_snbt(c)).map(|s| host.hover_name(&s)).unwrap_or_else(|| "?".into());
                *need.entry(name).or_default() += 1;
            }
            for (name, n) in need {
                v.push(tr!("rsh.x_2", n, name));
            }
            v.push(tr!("rsh.put_it_in_an_autocrafter_2").into());
            v
        }
        PATTERN_PROCESSING => vec![
            tr!("rsh.blank_processing_pattern_machines").into(),
            tr!("rsh.in_the_crafting_grid_put_it_in_the_patte").into(),
            tr!("rsh.slot_the_ore_in_the_grid_and_encode").into(),
            tr!("rsh.the_machine_furnace_etc_that_the").into(),
            tr!("rsh.autocrafter_holding_it_faces_does_the_wo").into(),
        ],
        MONITOR => vec![
            tr!("rsh.shows_the_crafting_queue_of_the_grids").into(),
            tr!("rsh.on_its_network_joined_by_cable").into(),
            tr!("rsh.right_click_open_x_cancels_a_job").into(),
            tr!("rsh.shift_right_click_cancel_all").into(),
        ],
        BLOCK => vec![
            tr!("rsh.holds_up_to_9_encoded_patterns").into(),
            tr!("rsh.the_grids_on_its_network_cable_ask_it").into(),
            tr!("rsh.for_crafts_using_the_items_in_the_disks").into(),
            tr!("rsh.controller_energy_s_per_craft", IDLE_COST, COST_CRAFT),
            tr!("rsh.global_queue_up_to_jobs_crafts", MAX_JOBS, MAX_CRAFTS),
        ],
        id if id.ends_with(":controlador_red") => vec![
            tr!("rsh.core_of_the_storage_crafting_network").into(),
            tr!("rsh.stores_fe_from_any_energy_mod", crate::energia::CONTROLLER_CAPACITY),
            tr!("rsh.and_shares_it_through_the_cable").into(),
            tr!("rsh.s_plus_what_each_block_uses", CONTROLLER_IDLE),
            tr!("rsh.several_per_network_share_the_cost").into(),
        ],
        _ if almacen::disk_capacity(id) > 0 => {
            storage_disk_tooltip(stack, id)
        }
        _ if crate::fluidos::is_fluid_disk(id) => fluid_disk_tooltip(stack, id),
        crate::rsextra::WRENCH => vec![tr!("rsh.wrench_tip").into()],
        _ => Vec::new(),
    }
}

fn storage_disk_tooltip(stack: &ItemStack, id: &str) -> Vec<String> {
    let cap = almacen::disk_capacity(id);
    let (types, items) = almacen::disk_usage(stack);
    // The creative disc shows «unlimited» rather than its internal cap.
    let cap_text = if cap >= almacen::DISK_CREATIVE { tr!("rsh.unlimited").to_string() } else { cap.to_string() };
    vec![
        tr!("rsh.items_2", items, cap_text),
        tr!("rsh.types_2", types, almacen::disk_max_types(cap)),
        tr!("rsh.put_it_in_a_disk_drive").into(),
        tr!("rsh.it_is_the_network_s_only_storage_1_16").into(),
    ]
}

/// Tooltip of a fluid disc: buckets stored, liquids and where it goes.
fn fluid_disk_tooltip(stack: &ItemStack, id: &str) -> Vec<String> {
    let cap = crate::fluidos::fluid_capacity(id);
    let e = crate::fluidos::entries(stack);
    let stored: u64 = e.iter().map(|(_, n)| *n).sum::<u64>() / 1000;
    let cap_text = if cap >= crate::fluidos::FLUID_CREATIVE { tr!("rsh.unlimited").to_string() } else { (cap / 1000).to_string() };
    vec![
        tr!("rsh.fluid_disk_buckets", stored, cap_text),
        tr!("rsh.fluid_disk_liquids", e.len(), crate::fluidos::FLUID_TYPES),
        tr!("rsh.put_it_in_a_disk_drive").into(),
    ]
}


// ------------------------------------------------------------------------ registry

#[derive(Clone)]
struct CrafterInfo {
    patterns: Vec<Pattern>,
    time: i64,
    powered: bool,
    /// 1.43.0: RS 2's lock mode (LOCK_*), priority and «visible to the manager».
    lock: i32,
    prio: i32,
    visible: bool,
}

// 1.43.0: RS 2's autocrafter settings.
pub const K_LOCK: &str = "ac_bloqueo";
pub const K_HIDDEN: &str = "ac_oculto";
pub const K_NAME: &str = "ac_nombre";
pub const LOCK_NEVER: i32 = 0;
pub const LOCK_PULSE: i32 = 1;
pub const LOCK_EMPTY: i32 = 2;
pub const LOCK_HIGH: i32 = 4;
pub const LOCK_LOW: i32 = 5;
pub const B_LOCK: i32 = 920;
pub const B_VISIBLE: i32 = 921;
const NAME_MAX: usize = 20;
/// Autocrafters a redstone pulse unlocks (LOCK_PULSE), and the signal each saw last.
static PULSE_LOCKED: Mutex<Option<HashMap<Key, bool>>> = Mutex::new(None);
static LAST_SIGNAL: Mutex<Option<HashMap<Key, bool>>> = Mutex::new(None);
/// Names typed in an autocrafter's screen, waiting for its tick: pos → (dimension, name).
static NAMES: Mutex<Option<HashMap<[i32; 3], (String, String)>>> = Mutex::new(None);

pub fn is_autocrafter_id(id: &str) -> bool {
    id == BLOCK || id.starts_with("refined_storage_horizon:autocrafteador_")
}

/// 1.43.0: RS 2's chain: an autocrafter facing another one hands its patterns to it, and the
/// last of the line (the head) is the one touching the machine.
pub fn chain_head(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> [i32; 3] {
    let mut at = pos;
    for _ in 0..16 {
        let Some(off) = level.block_property(host, at, "facing").and_then(|f| crate::logic::facing_offset(&f)) else { break };
        let next = [at[0] + off[0], at[1] + off[1], at[2] + off[2]];
        let id = level.block(host, next).map(|b| b.id(host)).unwrap_or_default();
        if !is_autocrafter_id(&id) || next == pos {
            break;
        }
        at = next;
    }
    at
}

/// 1.43.0: whether another autocrafter faces this one (it is a chain's head or link).
fn faced_by_crafter(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    almacen::SIDES.iter().any(|o| {
        let p = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
        let id = level.block(host, p).map(|b| b.id(host)).unwrap_or_default();
        is_autocrafter_id(&id)
            && level
                .block_property(host, p, "facing")
                .and_then(|f| crate::logic::facing_offset(&f))
                .is_some_and(|f| [p[0] + f[0], p[1] + f[1], p[2] + f[2]] == pos)
    })
}

fn crafter_info(key: &Key) -> Option<CrafterInfo> {
    with(&CRAFTERS, |m| m.get(key).cloned())
}

/// 1.43.0: why the head of `crafter`'s chain may not feed its machine now, by its lock mode.
fn lock_reason(host: &mut dyn ServerHost, level: LevelRef, crafter: &Key) -> Option<&'static str> {
    let head = chain_head(&*host, level, crafter.1);
    let hkey: Key = (crafter.0.clone(), head);
    let lock = crafter_info(&hkey).or_else(|| crafter_info(crafter)).map_or(LOCK_NEVER, |i| i.lock);
    match lock {
        LOCK_PULSE if with(&PULSE_LOCKED, |m| m.get(&hkey).copied().unwrap_or(false)) => Some(trs!("rsh.locked_until_a_redstone_pulse")),
        LOCK_EMPTY => {
            let (mpos, kind) = find_processing_machine(host, level, &crafter.0, head, 1)?;
            (!machine_empty(host, level, mpos, kind)).then_some(trs!("rsh.locked_until_the_machine_is_empty"))
        }
        LOCK_HIGH if !level.has_neighbor_signal(&*host, head) => Some(trs!("rsh.locked_until_a_high_signal")),
        LOCK_LOW if level.has_neighbor_signal(&*host, head) => Some(trs!("rsh.locked_until_a_low_signal")),
        _ => None,
    }
}

fn machine_empty(host: &mut dyn ServerHost, level: LevelRef, mpos: [i32; 3], kind: &str) -> bool {
    if kind == GENERIC {
        let Some(cap) = level.capability(host, &ITEMS, mpos, None) else { return true };
        return (0..cap.size(host)).all(|i| cap.amount(host, i) == 0);
    }
    machine_finished(host, level, mpos)
}

/// 1.43.0: the name typed in an autocrafter's screen (client → server).
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct NameRequest {
    pub name: String,
}

static NAME_UP: Mutex<Option<ToServer<NameRequest>>> = Mutex::new(None);

pub fn set_name_token(up: ToServer<NameRequest>) {
    if let Ok(mut g) = NAME_UP.lock() {
        *g = Some(up);
    }
}

pub fn serve_name(req: NameRequest, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    // 2.6.1: never an error (Horizon disconnects the player for one).
    let Ok(player) = cx.player() else { return Ok(()) };
    let Ok(host) = cx.server_host() else { return Ok(()) };
    if let Some(menu) = player.container_menu(&*host)
        && let Some(Some(kind)) = menu.kind(&*host)
        && kind != MENU
    {
        return Ok(());
    }
    let Some((dim, pos)) = with(&almacen::OPEN, |m| m.get(&player.uuid()).cloned()) else { return Ok(()) };
    let name: String = req.name.chars().filter(|c| !c.is_control() && (*c as u32) < 0x8000).take(NAME_MAX).collect();
    with(&NAMES, |m| {
        m.insert(pos, (dim, name.trim().to_string()));
    });
    Ok(())
}

/// The client's name editor (the autocrafter screen's «Editar»).
static EDITING: Mutex<Option<Option<String>>> = Mutex::new(None);

pub fn stop_editing() {
    with(&EDITING, |e| *e = None);
}


pub fn edit_char(c: char) -> bool {
    with(&EDITING, |e| {
        let Some(buf) = e.as_mut() else { return false };
        if !c.is_control() && (c as u32) < 0x8000 && buf.chars().count() < NAME_MAX {
            buf.push(c);
        }
        true
    })
}

/// Enter sends the name, Escape drops it; every key stays in the editor.
static NAME_OUT: Mutex<Option<Option<String>>> = Mutex::new(None);

/// Client tick: sends the name Enter confirmed.
pub fn flush_name(host: &mut dyn ClientHost) {
    let Some(n) = with(&NAME_OUT, |o| o.take()) else { return };
    let token = NAME_UP.lock().ok().and_then(|g| g.clone());
    if let Some(t) = token {
        let _ = t.send(host, &NameRequest { name: n });
    }
}

pub fn edit_key(key: &str) -> bool {
    let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
    let done = with(&EDITING, |e| {
        let Some(buf) = e.as_mut() else { return None };
        match name {
            "backspace" => {
                buf.pop();
                Some(None)
            }
            "escape" => {
                *e = None;
                Some(None)
            }
            "enter" | "keypad.enter" => {
                let b = buf.clone();
                *e = None;
                Some(Some(b))
            }
            _ => Some(None),
        }
    });
    match done {
        None => false,
        Some(Some(n)) => {
            with(&NAME_OUT, |o| *o = Some(n));
            true
        }
        Some(None) => true,
    }
}

fn pack_name(name: &str) -> Vec<i32> {
    let mut v: Vec<i32> = name.chars().take(NAME_MAX).map(|c| (c as u32 & 0x7FFF) as i32).collect();
    v.resize(NAME_MAX, 0);
    v
}

fn unpack_name(d: &[i32]) -> String {
    d.iter().take_while(|&&c| c > 0).filter_map(|&c| char::from_u32(c as u32)).collect()
}

/// 1.43.0: an autocrafter's name as RS 2 shows it: the one typed, and the machine its chain
/// feeds (its item id, named on the client).
pub fn crafter_label(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> (String, Option<String>) {
    let typed = host.block_entity(level, pos).and_then(|e| e.data_slots(host)).map(|d| unpack_name(d.get(29..).unwrap_or(&[]))).unwrap_or_default();
    let head = chain_head(host, level, pos);
    let faced = level
        .block_property(host, head, "facing")
        .and_then(|f| crate::logic::facing_offset(&f))
        .map(|o| [head[0] + o[0], head[1] + o[1], head[2] + o[2]])
        .and_then(|p| level.block(host, p).map(|b| b.id(host)))
        .filter(|id| !id.ends_with(":air") && !almacen::is_network_block(id));
    (typed, faced)
}

/// 1.43.0: the settings the manager reads: (visible, free pattern slots).
pub fn crafter_visible(key: &Key) -> bool {
    crafter_info(key).is_none_or(|i| i.visible)
}

static CRAFTERS: Mutex<Option<HashMap<Key, CrafterInfo>>> = Mutex::new(None);

/// 1.16.0: the patterns of the powered autocrafters of a network (heard from in the last 5
/// seconds), then those of its Pattern Storages. One pattern per result: the first found.
pub fn net_patterns(net: &crate::rsnet::Net, now: i64) -> Vec<(Key, Pattern)> {
    let mut out: Vec<(Key, Pattern)> = Vec::new();
    let crafters: Vec<(Key, Vec<Pattern>)> = with(&CRAFTERS, |m| {
        m.retain(|_, i| (now - i.time).abs() <= 400);
        let mut v: Vec<(Key, Vec<Pattern>, i32)> = m
            .iter()
            .filter(|(k, i)| almacen::same_dim(&k.0, &net.dim) && i.powered && (now - i.time).abs() <= 100 && net.shape.crafters.binary_search(&k.1).is_ok())
            .map(|(k, i)| (k.clone(), i.patterns.clone(), i.prio))
            .collect();
        // 1.43.0: RS 2: the autocrafter of highest priority is used first.
        v.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.1.cmp(&b.0.1)));
        v.into_iter().map(|(k, p, _)| (k, p)).collect()
    });
    for (k, pats) in crafters {
        for p in pats {
            // 2.0.0 fix: only an identical pattern (same result and same ingredients) is
            // skipped; another recipe for the same item stays, so the planner can try it
            // (oak or birch planks), as RS 2 does. Before, only the first pattern per item
            // ever reached the planner.
            if !out.iter().any(|(_, q)| q.out_key == p.out_key && q.in_keys == p.in_keys && q.is_processing == p.is_processing && q.special == p.special) {
                out.push((k.clone(), p));
            }
        }
    }
    out
}

/// 1.16.0: every pattern the mod knows of (autocrafters and pattern storages, any network),
/// the ones at `pos` first: for jobs read back after a restart.
fn known_patterns(dim: &str, pos: [i32; 3], now: i64) -> Vec<(Key, Pattern)> {
    let mut all: Vec<(bool, Key, Pattern)> = with(&CRAFTERS, |m| {
        m.iter()
            .filter(|(k, i)| almacen::same_dim(&k.0, dim) && (now - i.time).abs() <= 400)
            .flat_map(|(k, i)| i.patterns.iter().map(move |p| (k.1 != pos, k.clone(), p.clone())))
            .collect()
    });
    all.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.1.cmp(&b.1.1)));
    all.into_iter().map(|(_, k, p)| (k, p)).collect()
}

// ------------------------------------------------------------------------ planning

/// A pattern as the planner sees it: item keys only.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub output: String,
    pub out_count: u64,
    pub inputs: Vec<(String, u64)>,
}

struct Planner<'a> {
    recipes: &'a [Recipe],
    stock: HashMap<String, u64>,
    steps: Vec<(usize, u64)>,
    missing: BTreeMap<String, u64>,
    crafts: u64,
    max: u64,
    open: Vec<usize>,
    /// 1.43.0: what each ingredient takes from storage (RS 2's preview «Disponible»).
    used: BTreeMap<String, u64>,
    /// 1.44.0: RS 2's tree view: (depth, key, amount, 0 storage / 1 crafted / 2 missing).
    tree: Vec<(u32, String, u64, u8)>,
}

impl Planner<'_> {
    fn craft(&mut self, r: usize, times: u64, depth_left: u32) {
        self.crafts = self.crafts.saturating_add(times);
        if self.crafts > self.max {
            return;
        }
        self.open.push(r);
        for (k, c) in self.recipes[r].inputs.clone() {
            self.need(&k, c.saturating_mul(times), depth_left);
        }
        self.open.pop();
        self.steps.push((r, times));
    }

    fn need(&mut self, key: &str, qty: u64, depth_left: u32) {
        let have = self.stock.get(key).copied().unwrap_or(0);
        let take = have.min(qty);
        let depth = self.open.len() as u32;
        if take > 0 {
            self.stock.insert(key.to_string(), have - take);
            *self.used.entry(key.to_string()).or_default() += take;
            self.tree.push((depth, key.to_string(), take, 0));
        }
        let rest = qty - take;
        if rest == 0 {
            return;
        }
        if depth_left > 0 {
            // 1.31.2: as in RS 2, every pattern that makes the item is tried in turn (oak or
            // birch planks…); the first one that completes with what storage holds wins, else
            // the first one is kept so the message lists what it lacks.
            let candidates: Vec<usize> = (0..self.recipes.len()).filter(|&i| self.recipes[i].output == key && !self.open.contains(&i)).collect();
            let mut fallback = None;
            for &r in &candidates {
                let saved = (self.stock.clone(), self.steps.len(), self.missing.clone(), self.crafts, self.used.clone(), self.tree.len());
                let out = self.recipes[r].out_count.max(1);
                let times = rest.div_ceil(out);
                self.tree.push((depth, key.to_string(), times * out, 1));
                self.craft(r, times, depth_left - 1);
                if self.missing == saved.2 && self.crafts <= self.max {
                    *self.stock.entry(key.to_string()).or_default() += times * out - rest;
                    return;
                }
                if fallback.is_none() {
                    fallback = Some(r);
                }
                self.stock = saved.0;
                self.steps.truncate(saved.1);
                self.missing = saved.2;
                self.crafts = saved.3;
                self.used = saved.4;
                self.tree.truncate(saved.5);
            }
            if let Some(r) = fallback {
                let out = self.recipes[r].out_count.max(1);
                let times = rest.div_ceil(out);
                self.tree.push((depth, key.to_string(), times * out, 1));
                self.craft(r, times, depth_left - 1);
                *self.stock.entry(key.to_string()).or_default() += times * out - rest;
                return;
            }
        }
        *self.missing.entry(key.to_string()).or_default() += rest;
        self.tree.push((depth, key.to_string(), rest, 2));
    }
}

/// Why a plan failed.
#[derive(Clone, Debug, PartialEq)]
pub enum PlanError {
    NoRecipe,
    TooBig,
    Missing(Vec<(String, u64)>),
}

/// Plans `qty` of `target` with what `stock` holds: the crafts to make, in order (ingredients
/// first) as (recipe, times). Ingredients come from storage first; one that storage lacks is
/// crafted by its own recipe when `depth` allows (each level down costs one), never through a
/// recipe already open above it (no loops).
pub fn plan(target: &str, qty: u64, stock: &HashMap<String, u64>, recipes: &[Recipe], depth: u32, max_crafts: u64) -> Result<Vec<(usize, u64)>, PlanError> {
    let p = best_top(target, qty, stock, recipes, depth, max_crafts, false).ok_or(PlanError::NoRecipe)?;
    if p.crafts > max_crafts {
        return Err(PlanError::TooBig);
    }
    if !p.missing.is_empty() {
        return Err(PlanError::Missing(p.missing.into_iter().collect()));
    }
    Ok(p.steps)
}

/// 2.0.0: the requested item itself may have several patterns too: each is planned in turn
/// and the first that completes wins; with none complete, the first one (to list what it
/// lacks), as RS 2 does.
fn best_top<'a>(target: &str, qty: u64, stock: &HashMap<String, u64>, recipes: &'a [Recipe], depth: u32, max_crafts: u64, tree: bool) -> Option<Planner<'a>> {
    let mut first: Option<Planner<'a>> = None;
    for r in (0..recipes.len()).filter(|&i| recipes[i].output == target) {
        let mut p = Planner { recipes, stock: stock.clone(), steps: Vec::new(), missing: BTreeMap::new(), crafts: 0, max: max_crafts, open: Vec::new(), used: BTreeMap::new(), tree: Vec::new() };
        let times = qty.max(1).div_ceil(recipes[r].out_count.max(1));
        if tree {
            p.tree.push((0, target.to_string(), times * recipes[r].out_count.max(1), 1));
        }
        p.craft(r, times, depth);
        if p.missing.is_empty() && p.crafts <= max_crafts {
            return Some(p);
        }
        if first.is_none() {
            first = Some(p);
        }
    }
    first
}

/// 1.43.0: RS 2's autocrafting preview of `qty` × `target`: one row per resource as
/// (key, taken from storage, crafted, missing), missing ones first, and its state:
/// 0 ready, 1 missing resources, 2 no pattern, 3 too large.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub state: u8,
    pub rows: Vec<(String, u64, u64, u64)>,
    /// 1.44.0: the tree view's lines.
    pub tree: Vec<(u32, String, u64, u8)>,
}

pub fn preview(target: &str, qty: u64, stock: &HashMap<String, u64>, recipes: &[Recipe], depth: u32, max_crafts: u64) -> Preview {
    let Some(p) = best_top(target, qty, stock, recipes, depth, max_crafts, true) else { return Preview { state: 2, rows: Vec::new(), tree: Vec::new() } };
    if p.crafts > max_crafts {
        return Preview { state: 3, rows: Vec::new(), tree: Vec::new() };
    }
    let mut made: BTreeMap<String, u64> = BTreeMap::new();
    for &(ri, t) in &p.steps {
        *made.entry(recipes[ri].output.clone()).or_default() += t * recipes[ri].out_count.max(1);
    }
    let mut keys: Vec<String> = p.used.keys().chain(made.keys()).chain(p.missing.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    let mut rows: Vec<(String, u64, u64, u64)> = keys
        .into_iter()
        .map(|k| {
            let u = p.used.get(&k).copied().unwrap_or(0);
            let m = made.get(&k).copied().unwrap_or(0);
            let x = p.missing.get(&k).copied().unwrap_or(0);
            (k, u, m, x)
        })
        .collect();
    // RS 2: what is missing first, then what is crafted, then what storage gives; the
    // requested item leads its group.
    rows.sort_by_key(|r| (r.3 == 0, r.2 == 0, r.0 != target));
    Preview { state: if p.missing.is_empty() { 0 } else { 1 }, rows, tree: p.tree }
}

/// 1.43.0: RS 2's «Máx»: the most of `target` the storage and the patterns can make.
pub fn max_craftable(target: &str, stock: &HashMap<String, u64>, recipes: &[Recipe], depth: u32, max_crafts: u64) -> u64 {
    let ok = |q: u64| plan(target, q, stock, recipes, depth, max_crafts).is_ok();
    if !ok(1) {
        return 0;
    }
    let (mut lo, mut hi) = (1u64, 2u64);
    while hi <= 1_000_000 && ok(hi) {
        lo = hi;
        hi *= 2;
    }
    if hi > 1_000_000 {
        return lo;
    }
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if ok(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// The recipes the planner reads from a network's patterns.
pub fn recipes_of(pats: &[(Key, Pattern)]) -> Vec<Recipe> {
    pats.iter().map(|(_, p)| Recipe { output: p.out_key.clone(), out_count: p.output.count().max(1) as u64, inputs: p.needs() }).collect()
}

// ------------------------------------------------------------------------ jobs

struct Step {
    crafter: Key,
    pattern: Pattern,
    left: u64,
    /// 1.15.0: processing step waiting for a machine at this position.
    waiting_at: Option<[i32; 3]>,
    /// Game time when waiting started (0 = not waiting), and since the machine last gave
    /// something back.
    wait_since: i64,
    /// 1.15.4: how much of the result the machine already gave back for this craft.
    got: u32,
    /// 1.32.0: how many of the result storage held when the inputs went in (an Importador
    /// may bring the result back instead of the Autofabricador, as in RS 2).
    base: u64,
    /// 1.42.2: how many crafts went into the machine at once (RS 2 puts the whole order in).
    batch: u32,
}

/// 1.42.2: most crafts of a processing pattern put into the machine at once.
const MAX_BATCH: u64 = 64;

struct Job {
    player: u128,
    label: String,
    steps: VecDeque<Step>,
    total: u64,
    done: u64,
    /// 1.43.0: RS 2's «Avisar»: tell the player when it is done.
    notify: bool,
    /// 1.43.0: game time it started (the monitor's running time).
    started: i64,
}

static JOBS: Mutex<Option<HashMap<Key, VecDeque<Job>>>> = Mutex::new(None);

/// 1.15.4: how long (ticks) a processing step waits without the machine giving anything back
/// before the job is cancelled (fuel or electricity missing, wrong machine…).
const PROCESS_TIMEOUT: i64 = 1200;

pub const JOBS_NBT: &str = "ayudantes_jobs";

/// Save this panel's job queue into its block-entity NBT (persist across restarts).
pub fn save_jobs_to_nbt(panel: &Key, nbt: &mut Compound) {
    // 1.15.4: until the saved queue was read back (its patterns must be heard first), leave
    // it as it is (before, the first tick after a restart erased it).
    if !with(&LOADED, |l| l.contains_key(panel)) {
        return;
    }
    let list = with(&JOBS, |m| {
        let Some(q) = m.get(panel) else { return Vec::new() };
        q.iter().filter_map(|j| job_to_nbt(j)).collect::<Vec<Tag>>()
    });
    if list.is_empty() {
        nbt.remove(&JOBS_NBT.into());
    } else {
        nbt.insert(JOBS_NBT.into(), Tag::List(list));
    }
}

/// 2.4.1: a world that starts begins with no queues in memory, so each panel reads its saved
/// queue again (before, leaving a single-player world and coming back kept the old session's
/// «already read» marks and the saved jobs were never restored).
pub fn reset_world() {
    with(&JOBS, |m| m.clear());
    with(&LOADED, |l| l.clear());
    with(&FIRST_TRY, |m| m.clear());
}

/// Panels whose saved queue was read back (or had none), with when the first try was.
static LOADED: Mutex<Option<HashMap<Key, bool>>> = Mutex::new(None);
static FIRST_TRY: Mutex<Option<HashMap<Key, i64>>> = Mutex::new(None);
/// How long a panel waits after a restart for the patterns its saved jobs use (ticks).
const RESTORE_GRACE: i64 = 200;

/// Load jobs from panel NBT into memory (only if this panel has no live queue). 1.15.4: it
/// waits up to 10 s for the autocrafters / pattern storages to be heard (they tick too), so a
/// restart no longer drops the queue.
pub fn load_jobs_from_nbt(host: &dyn Host, panel: &Key, nbt: &Compound, now: i64) {
    if with(&LOADED, |l| l.contains_key(panel)) {
        return;
    }
    let live = with(&JOBS, |m| m.get(panel).is_some_and(|q| !q.is_empty()));
    let Some(Tag::List(list)) = nbt.get(&JOBS_NBT.into()) else {
        with(&LOADED, |l| l.insert(panel.clone(), true));
        return;
    };
    if live {
        with(&LOADED, |l| l.insert(panel.clone(), true));
        return;
    }
    let first = with(&FIRST_TRY, |m| *m.entry(panel.clone()).or_insert(now));
    let give_up = now - first >= RESTORE_GRACE || now < first;
    let mut q = VecDeque::new();
    let mut complete = true;
    for tag in list {
        let Tag::Compound(c) = tag else { continue };
        match job_from_nbt(host, c, now) {
            Some((job, all)) => {
                complete &= all;
                if !job.steps.is_empty() {
                    q.push_back(job);
                }
            }
            None => complete = false,
        }
    }
    if !complete && !give_up {
        return;
    }
    with(&JOBS, |m| {
        if !q.is_empty() {
            m.insert(panel.clone(), q);
        }
    });
    with(&LOADED, |l| l.insert(panel.clone(), true));
    with(&FIRST_TRY, |m| m.remove(panel));
}

fn job_to_nbt(j: &Job) -> Option<Tag> {
    let mut c = Compound::new();
    c.insert("label".into(), Tag::String(j.label.as_str().into()));
    c.insert("total".into(), Tag::Long(j.total as i64));
    c.insert("done".into(), Tag::Long(j.done as i64));
    c.insert("pu".into(), Tag::Long((j.player >> 64) as i64));
    c.insert("pl".into(), Tag::Long(j.player as i64));
    c.insert("avisar".into(), Tag::Byte(j.notify as i8));
    c.insert("inicio".into(), Tag::Long(j.started));
    let mut steps = Vec::new();
    for s in &j.steps {
        let mut sc = Compound::new();
        sc.insert("left".into(), Tag::Long(s.left as i64));
        sc.insert("cx".into(), Tag::Int(s.crafter.1[0]));
        sc.insert("cy".into(), Tag::Int(s.crafter.1[1]));
        sc.insert("cz".into(), Tag::Int(s.crafter.1[2]));
        sc.insert("cd".into(), Tag::String(s.crafter.0.as_str().into()));
        sc.insert("out".into(), Tag::String(s.pattern.out_key.as_str().into()));
        sc.insert("proc".into(), Tag::Byte(if s.pattern.is_processing { 1 } else { 0 }));
        if let Some(w) = s.waiting_at {
            sc.insert("wx".into(), Tag::Int(w[0]));
            sc.insert("wy".into(), Tag::Int(w[1]));
            sc.insert("wz".into(), Tag::Int(w[2]));
            sc.insert("ws".into(), Tag::Long(s.wait_since));
            sc.insert("lote".into(), Tag::Int(s.batch as i32));
        }
        // Full pattern: 9 input compounds + output compound (best-effort; may be empty offline).
        // Actual stacks are re-hydrated on load via Host.
        steps.push(Tag::Compound(sc));
    }
    c.insert("steps".into(), Tag::List(steps));
    Some(Tag::Compound(c))
}

fn job_from_nbt(host: &dyn Host, c: &Compound, now: i64) -> Option<(Job, bool)> {
    let label = match c.get(&"label".into()) {
        Some(Tag::String(s)) => s.to_string().ok()?,
        _ => return None,
    };
    let total = match c.get(&"total".into()) {
        Some(Tag::Long(v)) => *v as u64,
        _ => 0,
    };
    let done = match c.get(&"done".into()) {
        Some(Tag::Long(v)) => *v as u64,
        _ => 0,
    };
    let pu = match c.get(&"pu".into()) {
        Some(Tag::Long(v)) => *v as u128,
        _ => 0,
    };
    let pl = match c.get(&"pl".into()) {
        Some(Tag::Long(v)) => *v as u128,
        _ => 0,
    };
    let player = (pu << 64) | (pl & 0xffff_ffff_ffff_ffff);
    let mut steps = VecDeque::new();
    let mut all = true;
    if let Some(Tag::List(list)) = c.get(&"steps".into()) {
        for tag in list {
            let Tag::Compound(sc) = tag else { continue };
            let left = match sc.get(&"left".into()) {
                Some(Tag::Long(v)) => *v as u64,
                _ => 1,
            };
            let cx = match sc.get(&"cx".into()) { Some(Tag::Int(v)) => *v, _ => 0 };
            let cy = match sc.get(&"cy".into()) { Some(Tag::Int(v)) => *v, _ => 0 };
            let cz = match sc.get(&"cz".into()) { Some(Tag::Int(v)) => *v, _ => 0 };
            let cd = match sc.get(&"cd".into()) {
                Some(Tag::String(s)) => s.to_string().ok().unwrap_or_default(),
                _ => String::new(),
            };
            let out_key = match sc.get(&"out".into()) {
                Some(Tag::String(s)) => s.to_string().ok().unwrap_or_default(),
                _ => String::new(),
            };
            let is_processing = matches!(sc.get(&"proc".into()), Some(Tag::Byte(1)));
            let waiting_at = match (sc.get(&"wx".into()), sc.get(&"wy".into()), sc.get(&"wz".into())) {
                (Some(Tag::Int(x)), Some(Tag::Int(y)), Some(Tag::Int(z))) => Some([*x, *y, *z]),
                _ => None,
            };
            let wait_since = match sc.get(&"ws".into()) {
                Some(Tag::Long(v)) => *v,
                _ => 0,
            };
            let batch = match sc.get(&"lote".into()) {
                Some(Tag::Int(v)) if *v > 0 => *v as u32,
                _ => 1,
            };
            // Try to restore a live pattern from nearby autocrafters/storages by out_key.
            let Some((crafter, pattern)) = restore_pattern(host, &cd, [cx, cy, cz], &out_key, is_processing, now) else {
                all = false;
                continue;
            };
            steps.push_back(Step { crafter, pattern, left, waiting_at, wait_since: if waiting_at.is_some() { now } else { wait_since }, got: 0, base: u64::MAX, batch });
        }
    }
    let notify = matches!(c.get(&"avisar".into()), Some(Tag::Byte(1)));
    let started = match c.get(&"inicio".into()) {
        Some(Tag::Long(v)) => *v,
        _ => now,
    };
    Some((Job { player, label, steps, total, done, notify, started }, all))
}

/// Re-bind a saved step to a live pattern still present on an autocrafter / pattern storage
/// (1.15.4: with the real game time, and the crafter it now comes from).
fn restore_pattern(host: &dyn Host, dim: &str, pos: [i32; 3], out_key: &str, is_processing: bool, now: i64) -> Option<(Key, Pattern)> {
    let _ = host;
    let pats = known_patterns(dim, pos, now);
    pats.iter()
        .find(|(_, p)| p.out_key == out_key && p.is_processing == is_processing)
        .or_else(|| pats.iter().find(|(_, p)| p.out_key == out_key))
        .cloned()
}

pub fn has_jobs(panel: &Key) -> bool {
    with(&JOBS, |m| m.get(panel).is_some_and(|q| !q.is_empty()))
}

/// 2.1.1: whether a step's error only waits (for power or the machine): the job stays first.
fn waits(e: &str) -> bool {
    matches!(
        crate::lang::key_of(e).as_deref(),
        Some("rsh.network_has_no_energy" | "rsh.waiting_for_machine" | "rsh.waiting_for_machine_2" | "rsh.waiting_for_machine_it_is_full")
    )
}

/// «Fabricando X: 3/16 (+1 en cola)» for the running job.
pub fn progress(panel: &Key) -> Option<String> {
    with(&JOBS, |m| {
        let q = m.get(panel)?;
        let j = q.front()?;
        let more = if q.len() > 1 { trs!("rsh.queued_2", q.len() - 1) } else { String::new() };
        Some(trs!("rsh.crafting_2", j.label, j.done, j.total, more))
    })
}

fn name_of(host: &dyn Host, pats: &[(Key, Pattern)], key: &str) -> String {
    for (_, p) in pats {
        if p.out_key == key {
            return short_id(&p.output.item().id(host));
        }
        for (k, st) in p.in_keys.iter().zip(&p.inputs) {
            if k.as_deref() == Some(key)
                && let Some(st) = st
            {
                return short_id(&st.item().id(host));
            }
        }
    }
    "?".into()
}

/// Plans a request and queues it. The message for the player.
/// `priority` true → insert after the currently running job (high priority).
#[allow(clippy::too_many_arguments)]
pub fn start_job(
    host: &dyn Host,
    panel: &Key,
    player: u128,
    target: &str,
    qty: u64,
    stock: &HashMap<String, u64>,
    pats: Vec<(Key, Pattern)>,
    depth: u32,
    priority: bool,
    notify: bool,
    now: i64,
) -> String {
    if with(&JOBS, |m| m.get(panel).map_or(0, VecDeque::len)) >= MAX_JOBS {
        return trs!("rsh.crafting_queue_full", MAX_JOBS);
    }
    let recipes: Vec<Recipe> = pats.iter().map(|(_, p)| Recipe { output: p.out_key.clone(), out_count: p.output.count().max(1) as u64, inputs: p.needs() }).collect();
    let label = name_of(host, &pats, target);
    match plan(target, qty, stock, &recipes, depth, MAX_CRAFTS) {
        Err(PlanError::NoRecipe) => trs!("rsh.no_pattern_for_that_item").into(),
        Err(PlanError::TooBig) => trs!("rsh.too_many_crafts_max", MAX_CRAFTS),
        Err(PlanError::Missing(miss)) => {
            let list: Vec<String> = miss.iter().take(4).map(|(k, n)| format!("{n} × {}", name_of(host, &pats, k))).collect();
            trs!("rsh.missing_3", list.join(", "))
        }
        Ok(steps) => {
            let total: u64 = steps.iter().map(|s| s.1).sum();
            let made = steps.last().map_or(0, |&(r, t)| t * recipes[r].out_count);
            let steps: VecDeque<Step> = steps
                .into_iter()
                .map(|(r, t)| Step {
                    crafter: pats[r].0.clone(),
                    pattern: pats[r].1.clone(),
                    left: t,
                    waiting_at: None,
                    wait_since: 0,
                    got: 0,
                    base: u64::MAX,
                    batch: 1,
                })
                .collect();
            with(&JOBS, |m| {
                let q = m.entry(panel.clone()).or_default();
                let job = Job { player, label: label.clone(), steps, total, done: 0, notify, started: now };
                if priority && !q.is_empty() {
                    q.insert(1.min(q.len()), job);
                } else {
                    q.push_back(job);
                }
            });
            trs!("rsh.crafting_x_crafts", made, label, total)
        }
    }
}

/// Stores `stack` in the storage; what doesn't fit goes to the player who asked.
fn store(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], stack: ItemStack, player: u128) {
    if let Some(left) = almacen::insert(host, level, sources, stack)
        && let Some(p) = host.player(player)
    {
        let _ = p.give_stack(host, left);
    }
}

/// One craft of `step`: electricity from its autocrafter's network, the ingredients from
/// storage, the result (and remainders) back into storage.
/// Processing patterns also try to feed a nearby machine (fundidor / triturador / criador).
fn craft_one(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], step: &mut Step, player: u128, time: i64) -> Result<u64, String> {
    // 1.15.4: waiting on a processing machine: what it made is taken from its outputs into
    // storage (before, the result was created from nothing and the machine kept its own).
    if let Some(mpos) = step.waiting_at {
        let want = step.pattern.output.count().max(1) * step.batch.max(1);
        let proto = step.pattern.output.clone();
        let mut got = take_machine_output(host, level, mpos, &proto, want.saturating_sub(step.got));
        // 1.32.0: the result may come back by an Importador (RS 2): count what storage gained.
        if got == 0 && step.base != u64::MAX && (time - step.wait_since) % 10 == 0 {
            let now = stored_count(host, level, sources, &step.pattern.out_key);
            let need = u64::from(want.saturating_sub(step.got));
            if now >= step.base.saturating_add(need) {
                step.got = want;
            }
        }
        if got > 0 && step.got >= want {
            got = 0;
        }
        if got > 0 {
            step.got += got;
            step.wait_since = time;
            if let Some(st) = almacen::keep_count(proto, got) {
                store(host, level, sources, st, player);
            }
        }
        if step.got >= want {
            let n = u64::from(step.batch.max(1));
            step.waiting_at = None;
            step.wait_since = 0;
            step.got = 0;
            step.batch = 1;
            return Ok(n);
        }
        if time - step.wait_since >= PROCESS_TIMEOUT {
            step.waiting_at = None;
            return Err(trs!("rsh.the_machine_did_not_return", short_id(&step.pattern.output.item().id(&*host))));
        }
        return Err(trs!("rsh.waiting_for_machine").into());
    }

    // 1.43.0: RS 2's lock modes keep the machine from being fed.
    if step.pattern.is_processing
        && let Some(why) = lock_reason(host, level, &step.crafter)
    {
        return Err(trs!("rsh.waiting_for_machine_2", why));
    }
    if !crate::rsnet::draw_at(host, level, &step.crafter, time, COST_CRAFT) {
        return Err(trs!("rsh.network_has_no_energy").into());
    }
    // 1.42.2: a processing pattern puts the whole order (up to a stack) into the machine at
    // once, as RS 2 does; a crafting pattern still makes one at a time.
    let mut n: u64 = 1;
    if step.pattern.is_processing {
        n = step.left.clamp(1, MAX_BATCH);
        let stock = almacen::aggregate(host, level, sources);
        let mut per: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
        for p in step.pattern.inputs.iter().flatten() {
            if let Some(k) = almacen::stack_key(&*host, p) {
                *per.entry(k).or_default() += 1;
            }
        }
        for (k, need) in per {
            let have = stock.get(&k).map_or(0, |e| e.1);
            n = n.min(have / need.max(1));
        }
        n = n.max(1);
    }
    let mut taken: Vec<Option<ItemStack>> = vec![None; 9];
    for (i, cell) in step.pattern.inputs.iter().enumerate() {
        let Some(p) = cell else { continue };
        let got = almacen::extract(host, level, sources, p, n as u32);
        if got == n as u32 {
            taken[i] = almacen::keep_count(p.clone(), n as u32);
        } else {
            if let Some(part) = almacen::keep_count(p.clone(), got) {
                store(host, level, sources, part, player);
            }
            for st in taken.into_iter().flatten() {
                store(host, level, sources, st, player);
            }
            return Err(trs!("rsh.missing_from_storage", short_id(&p.item().id(&*host))));
        }
    }

    // --- Processing pattern: feed machine, then wait before crediting output ---
    if step.pattern.is_processing {
        // 1.16.0: the machine must touch the autocrafter (or pattern storage), as in RS.
        // 1.43.0: through a chain, the head's machine.
        let head = chain_head(&*host, level, step.crafter.1);
        let machine = find_processing_machine(host, level, &step.crafter.0, head, 1);
        let Some((mpos, kind)) = machine else {
            for st in taken.into_iter().flatten() {
                store(host, level, sources, st, player);
            }
            return Err(trs!("rsh.no_furnace_or_machine_next_to_the_autocr").into());
        };
        step.base = stored_count(host, level, sources, &step.pattern.out_key);
        // 1.42.2: how many of the `n` crafts the machine took (what it refused goes back).
        let fed_of = |cells: usize, refused: u32| -> u32 {
            if cells == 0 {
                return n as u32;
            }
            (n as u32).saturating_sub(refused.div_ceil(cells as u32))
        };
        let mut fed = n as u32;
        if kind == GENERIC {
            // 1.32.0: RS 2: any block with an inventory (furnace, smoker, another mod's machine).
            let side = generic_input_side(&*host, level, mpos, head);
            // 1.35.0: a furnace's fuel (a second item that burns, such as coal) goes in by
            // the side to its fuel slot; the ingredient by the top.
            let mid = level.block(&*host, mpos).map(|b| b.id(&*host)).unwrap_or_default();
            let (fuel, food): (Vec<Option<ItemStack>>, Vec<Option<ItemStack>>) = if is_furnace_like(&mid) {
                let first = taken.iter().flatten().next().map(|s| s.item());
                taken.iter().cloned().partition(|o| {
                    o.as_ref().is_some_and(|s| Some(s.item()) != first && host.item_burn_time(s.item()).unwrap_or(0) > 0)
                })
            } else {
                (Vec::new(), taken.clone())
            };
            let mut leftovers = insert_generic(host, level, mpos, side, &food);
            fed = fed_of(food.iter().flatten().count(), leftovers.iter().map(|s| s.count()).sum());
            if !fuel.is_empty() {
                leftovers.extend(insert_generic(host, level, mpos, Some(Direction::North), &fuel));
            }
            if fed == 0 || (leftovers.len() == taken.iter().flatten().count() && !leftovers.is_empty()) {
                for st in leftovers {
                    store(host, level, sources, st, player);
                }
                return Err(trs!("rsh.waiting_for_machine_it_is_full").into());
            }
            for st in leftovers {
                store(host, level, sources, st, player);
            }
        } else if let Some(entity) = host.block_entity(level, mpos) {
            let mut items: Vec<Option<ItemStack>> = (0..4).map(|i| crate::almacen::be_slot(&*host, entity, i)).collect();
            let before = items.clone();
            let mut leftovers: Vec<ItemStack> = Vec::new();
            for st in taken.iter().flatten() {
                if let Some(rest) = try_insert_machine_input(&mut items, st.clone()) {
                    leftovers.push(rest);
                }
            }
            for i in [2usize, 3] {
                if items[i].as_ref().map(|s| s.count()) != before[i].as_ref().map(|s| s.count()) {
                    crate::almacen::be_set(host, entity, i, items[i].clone());
                }
            }
            fed = fed_of(taken.iter().flatten().count(), leftovers.iter().map(|s| s.count()).sum());
            // 1.15.3: what did not fit goes back to storage instead of being lost.
            for st in leftovers {
                store(host, level, sources, st, player);
            }
            if fed == 0 {
                return Err(trs!("rsh.waiting_for_machine_it_is_full").into());
            }
        }
        step.batch = fed.max(1);
        step.waiting_at = Some(mpos);
        step.wait_since = time;
        let hkey: Key = (step.crafter.0.clone(), head);
        if crafter_info(&hkey).or_else(|| crafter_info(&step.crafter)).is_some_and(|i| i.lock == LOCK_PULSE) {
            with(&PULSE_LOCKED, |m| {
                m.insert(hkey, true);
            });
        }
        return Err(trs!("rsh.waiting_for_machine").into());
    }

    // --- 2.6.0: stonecutter and smithing table patterns (RS 2) ---
    if step.pattern.special == SPECIAL_STONECUTTER {
        let input = taken.iter().flatten().next().cloned();
        let made = input.and_then(|i| stonecutter_result(&*host, &i, &step.pattern.out_key));
        let Some(out) = made else {
            for st in taken.into_iter().flatten() {
                store(host, level, sources, st, player);
            }
            return Err(trs!("rsh.the_pattern_no_longer_matches_any_recipe").into());
        };
        store(host, level, sources, out, player);
        return Ok(1);
    }
    if step.pattern.special == SPECIAL_SMITHING {
        let input = smithing_input(&taken);
        let found = Identifier::parse("minecraft:smithing").ok().and_then(|id| level.recipe_for(&*host, &id, &input).ok().flatten());
        let ok = found.filter(|m| m.output.count() > 0 && almacen::stack_key(&*host, &m.output).as_deref() == Some(step.pattern.out_key.as_str()));
        let Some(m) = ok else {
            for st in taken.into_iter().flatten() {
                store(host, level, sources, st, player);
            }
            return Err(trs!("rsh.the_pattern_no_longer_matches_any_recipe").into());
        };
        store(host, level, sources, m.output, player);
        return Ok(1);
    }

    // --- Normal crafting pattern ---
    let input = RecipeInput::Crafting { width: 3, height: 3, slots: taken.clone() };
    let found = Identifier::parse("minecraft:crafting").ok().and_then(|id| level.recipe_for(&*host, &id, &input).ok().flatten());
    let ok = found.filter(|m| m.output.count() > 0 && almacen::stack_key(&*host, &m.output).as_deref() == Some(step.pattern.out_key.as_str()));
    let Some(m) = ok else {
        for st in taken.into_iter().flatten() {
            store(host, level, sources, st, player);
        }
        return Err(trs!("rsh.the_pattern_no_longer_matches_any_recipe").into());
    };
    store(host, level, sources, m.output, player);
    for r in m.remainders.into_iter().flatten().filter(|r| r.count() > 0) {
        store(host, level, sources, r, player);
    }
    Ok(1)
}

/// 2.6.0: the stonecutter's results for `input`, as RS 2's stonecutter pattern lists them: the
/// game's stonecutting recipes (data packs included) whose input fits, one per result, sorted by
/// the result's id so the list reads the same every time.
pub fn stonecutter_options(host: &dyn Host, input: &ItemStack) -> Vec<ItemStack> {
    let mut out: Vec<(String, ItemStack)> = Vec::new();
    for r in host.recipes_of_type("minecraft:stonecutting").iter() {
        let Some(RecipeRule::Stonecutting { input: ing, result }) = &r.rule else { continue };
        if result.count() == 0 || !ing.test(host, input) {
            continue;
        }
        let key = almacen::stack_key(host, result).unwrap_or_default();
        if out.iter().any(|(k, _)| *k == key) {
            continue;
        }
        out.push((key, result.clone()));
    }
    out.sort_by(|a, b| a.1.item().id(host).cmp(&b.1.item().id(host)).then(a.0.cmp(&b.0)));
    out.into_iter().map(|(_, st)| st).collect()
}

/// 2.6.0: what the stonecutter makes from `input` that is `out_key`.
pub fn stonecutter_result(host: &dyn Host, input: &ItemStack, out_key: &str) -> Option<ItemStack> {
    stonecutter_options(host, input).into_iter().find(|st| almacen::stack_key(host, st).as_deref() == Some(out_key))
}

/// 2.6.0: a smithing pattern's cells 3, 4 and 5 (template, base, addition) as the game's input.
pub fn smithing_input(cells: &[Option<ItemStack>]) -> RecipeInput {
    let g = |i: usize| cells.get(i).cloned().flatten().filter(|s| s.count() > 0).and_then(|s| almacen::keep_count(s, 1));
    RecipeInput::Smithing { template: g(3), base: g(4), addition: g(5) }
}

/// Machine kinds that processing patterns can use.
fn is_processing_machine_id(_id: &str) -> Option<&'static str> {
    // 2.0.0: the helper machines (fundidor, triturador, criador) are gone; every machine is a
    // generic one, fed and emptied through its item capability as in RS 2.
    None
}

/// 1.16.0: a processing machine touching `pos` (one of its six sides; `_reach` is kept for
/// the call sites). Before 1.16 it looked 8 blocks around.
fn find_processing_machine(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    _reach: i32,
) -> Option<([i32; 3], &'static str)> {
    let _ = dim;
    // 1.35.0: the block its top looks at first (RS 2), then the other sides.
    let front_first: Vec<[i32; 3]> = level
        .block_property(&*host, pos, "facing")
        .and_then(|f| crate::logic::facing_offset(&f))
        .into_iter()
        .chain(almacen::SIDES.iter().copied())
        .collect();
    for off in front_first {
        let p = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
        let Some(state) = level.block_state(&*host, p) else { continue };
        let id = state.block().id(&*host);
        if let Some(kind) = is_processing_machine_id(&id) {
            return Some((p, kind));
        }
    }
    // 1.32.0: as in RS 2, any other block with an inventory: the one in front first.
    let front = level
        .block_property(&*host, pos, "facing")
        .and_then(|f| crate::logic::facing_offset(&f))
        .map(|o| [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]);
    let mut order: Vec<[i32; 3]> = front.into_iter().collect();
    order.extend(almacen::SIDES.iter().map(|o| [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]));
    for p in order {
        let Some(state) = level.block_state(&*host, p) else { continue };
        let id = state.block().id(&*host);
        if generic_machine(&id) && level.capability(host, &ITEMS, p, None).is_some() {
            return Some((p, GENERIC));
        }
    }
    None
}

/// 1.32.0: kind of a processing target that is not one of our machines.
const GENERIC: &str = "generico";

/// Blocks an Autofabricador may feed as a machine: not the network, not plain storage.
fn generic_machine(id: &str) -> bool {
    if almacen::is_network_block(id) || id.starts_with("refined_storage_horizon:") {
        return false;
    }
    let short = id.trim_start_matches("minecraft:");
    !(matches!(short, "chest" | "trapped_chest" | "barrel" | "ender_chest" | "hopper" | "dropper" | "dispenser" | "chiseled_bookshelf" | "decorated_pot" | "crafter" | "lectern" | "jukebox")
        || short.ends_with("shulker_box"))
}

fn is_furnace_like(id: &str) -> bool {
    matches!(id.trim_start_matches("minecraft:"), "furnace" | "blast_furnace" | "smoker")
}

/// The face of `machine` the inputs go in by: a furnace always by the top (its ingredient slot,
/// wherever the Autofabricador touches it), anything else by the face touching the Autofabricador.
fn generic_input_side(host: &dyn Host, level: LevelRef, machine: [i32; 3], crafter: [i32; 3]) -> Option<Direction> {
    let id = level.block(host, machine).map(|b| b.id(host)).unwrap_or_default();
    if is_furnace_like(&id) {
        return Some(Direction::Up);
    }
    let d = [crafter[0] - machine[0], crafter[1] - machine[1], crafter[2] - machine[2]];
    Some(match d {
        [0, -1, 0] => Direction::Down,
        [0, 1, 0] => Direction::Up,
        [0, 0, -1] => Direction::North,
        [0, 0, 1] => Direction::South,
        [-1, 0, 0] => Direction::West,
        [1, 0, 0] => Direction::East,
        _ => return None,
    })
}

/// Puts `taken` into the machine through its `side`; what did not fit.
fn insert_generic(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Option<Direction>, taken: &[Option<ItemStack>]) -> Vec<ItemStack> {
    let mut rest = Vec::new();
    let cap = level.capability(host, &ITEMS, pos, side).or_else(|| level.capability(host, &ITEMS, pos, None));
    let Some(cap) = cap else {
        return taken.iter().flatten().cloned().collect();
    };
    for st in taken.iter().flatten() {
        let res = ItemResource::of(st);
        let mut left = st.count();
        let size = cap.size(host);
        for i in 0..size {
            if left == 0 {
                break;
            }
            let put = host.transaction(|h, tx| Ok::<u32, ()>(cap.insert(h, tx, i, &res, left))).unwrap_or(0).min(left);
            left -= put;
        }
        if left > 0
            && let Some(back) = almacen::keep_count(st.clone(), left)
        {
            rest.push(back);
        }
    }
    rest
}

/// How many of `key` storage holds.
fn stored_count(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], key: &str) -> u64 {
    almacen::aggregate(host, level, sources).get(key).map_or(0, |e| e.1)
}

/// Put a stack into input slots 2 or 3 of a helper. 1.15.3: returns what did not fit
/// (before, a partial fit lost the rest of the stack).
fn try_insert_machine_input(items: &mut [Option<ItemStack>], stack: ItemStack) -> Option<ItemStack> {
    let mut rest = stack;
    for slot in [2usize, 3] {
        if slot >= items.len() || rest.count() == 0 {
            continue;
        }
        match &mut items[slot] {
            None => {
                items[slot] = Some(rest);
                return None;
            }
            Some(existing) if existing.is_stackable_with(&rest) && existing.count() < 64 => {
                let space = 64u32.saturating_sub(existing.count());
                let add = rest.count().min(space);
                if add > 0 && existing.grow(add).is_ok() {
                    let left = rest.count() - add;
                    if left == 0 {
                        return None;
                    }
                    let _ = rest.set_count(left);
                }
            }
            _ => {}
        }
    }
    Some(rest)
}

/// 1.15.4: takes up to `want` of `proto` from a helper's output slots; how many.
fn take_machine_output(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], proto: &ItemStack, want: u32) -> u32 {
    if want == 0 {
        return 0;
    }
    let Some(cap) = level.capability(host, &ITEMS, pos, None) else { return 0 };
    let res = ItemResource::of(proto);
    let size = cap.size(host);
    let mut got = 0u32;
    let id = level.block(&*host, pos).map(|b| b.id(&*host)).unwrap_or_default();
    // 1.32.0: our helpers give back from their output slots; any other machine from any slot
    // holding the result (a furnace's result slot).
    let slots: Vec<usize> = if is_furnace_like(&id) {
        vec![2].into_iter().filter(|&s| s < size).collect()
    } else {
        (0..size).collect()
    };
    for i in slots {
        if got >= want {
            break;
        }
        let Some(r) = cap.resource(host, i) else { continue };
        if !r.matches(proto) {
            continue;
        }
        let n = want - got;
        got += host.transaction(|h, tx| Ok::<u32, ()>(cap.extract(h, tx, i, &res, n))).unwrap_or(0).min(n);
    }
    got
}

#[allow(dead_code)]
/// True when the machine has no items left in input slots 2/3 (finished or empty).
fn machine_finished(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(entity) = host.block_entity(level, pos) else { return true };
    for slot in [2usize, 3] {
        if let Some(st) = crate::almacen::be_slot(&*host, entity, slot) {
            if st.count() > 0 {
                return false;
            }
        }
    }
    true
}


/// Runs up to `budget` crafts of the panel's first job. A message when the job ended
/// (done or failed).
pub fn run_jobs(host: &mut dyn ServerHost, level: LevelRef, panel: &Key, sources: &[Source], budget: u32, time: i64) -> Option<String> {
    let mut job = with(&JOBS, |m| m.get_mut(panel).and_then(VecDeque::pop_front))?;
    let mut msg = None;
    for _ in 0..budget {
        let Some(step) = job.steps.front_mut() else { break };
        match craft_one(host, level, sources, step, job.player, time) {
            Ok(k) => {
                let k = k.min(step.left).max(1);
                step.left -= k;
                job.done += k;
                if step.left == 0 {
                    job.steps.pop_front();
                }
            }
            Err(e) if waits(&e) => {
                // Wait for power or machine: the job stays first in line.
                msg = Some(trs!("rsh.paused", e));
                break;
            }
            Err(e) => {
                let m = trs!("rsh.cancelled_2", job.label, e);
                return Some(m);
            }
        }
    }
    if job.steps.is_empty() {
        let m = trs!("rsh.done_x", job.label, job.done);
        // 1.43.0: RS 2's «Avisar» on the request: a note to whoever asked.
        if job.notify
            && let Some(p) = host.player(job.player)
        {
            let _ = p.action_bar(host, crate::lang::text_of(&trs!("rsh.autocrafting_finished", job.label)));
        }
        return Some(m);
    }
    with(&JOBS, |m| m.entry(panel.clone()).or_default().push_front(job));
    msg
}

// ------------------------------------------------------------------------ the block

pub struct Autocrafter;

#[mod_api::horizon_part]
impl BlockPart for Autocrafter {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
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
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        crate::rsnet::orient(level, event).map(Some)
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Autocrafter {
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
        let phase = (pos[0] * 11 + pos[2] * 5 + pos[1]).rem_euclid(20) as i64;
        let key: Key = (dim.clone(), pos);
        let net_changed = crate::energia::changed(&dim, pos);
        // 1.43.0: a pulse unlocks (RS 2's «until a redstone pulse»), seen every tick.
        let lock = almacen::read_int(&event.entity.nbt, K_LOCK).clamp(0, 5);
        if lock == LOCK_PULSE {
            let sig = level.has_neighbor_signal(&*host, pos);
            let before = with(&LAST_SIGNAL, |m| m.insert(key.clone(), sig)).unwrap_or(false);
            if sig && !before {
                with(&PULSE_LOCKED, |m| {
                    m.remove(&key);
                });
            }
        }
        let renamed = with(&NAMES, |m| match m.get(&pos) {
            Some((d, _)) if almacen::same_dim(d, &dim) => m.remove(&pos).map(|x| x.1),
            _ => None,
        });
        if let Some(n) = &renamed {
            if n.is_empty() {
                event.entity.nbt.remove(&K_NAME.into());
            } else {
                event.entity.nbt.insert(K_NAME.into(), Tag::String(n.as_str().into()));
            }
        }
        // 2.6.6: what RS 3.5's Priority screen set for this Autocrafter.
        let applied = crate::rsui::apply_settings(&dim, pos, &mut event.entity.nbt);
        if !net_changed && renamed.is_none() && !applied && (time + phase).rem_euclid(20) != 0 {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        if event.entity.items.len() < SLOTS {
            event.entity.items.resize(SLOTS, None);
        }
        // 1.16.0: electricity through the network's controller (Cable).
        let powered = crate::rsnet::draw_at(host, level, &key, time, IDLE_COST);
        crate::rsnet::show_active(host, level, pos, powered);
        let patterns: Vec<Pattern> = event.entity.items.iter().flatten().filter_map(|st| read_pattern(&*host, st)).collect();
        let n = patterns.len() as i32;
        let prio = almacen::read_int(&event.entity.nbt, crate::rscfg::K_PRIO);
        let visible = almacen::read_int(&event.entity.nbt, K_HIDDEN) == 0;
        with(&CRAFTERS, |m| {
            m.insert(key.clone(), CrafterInfo { patterns, time, powered, lock, prio, visible });
        });
        // 1.38.5: as in RS 2, the screen is titled with the block its top looks at (Horno…).
        let faced = level
            .block_property(&*host, pos, "facing")
            .and_then(|f| crate::logic::facing_offset(&f))
            .map(|o| [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]])
            .and_then(|p| level.block(&*host, p).map(|b| b.id(&*host)))
            .filter(|id| !id.ends_with(":air") && !almacen::is_network_block(id));
        // 24 data slots (menu/autocrafteador.json): 0 patterns, 1 power, 4.. the faced block.
        let mut data = vec![n, powered as i32, 0, 0];
        data.extend(crate::menu::pack_id(faced.as_deref()));
        // 1.43.0 (menu: 49 slots): 24 lock, 25 priority, 26 visible, 27 locked now, 28 chain
        // (0 none, 1 link, 2 head), 29.. the name typed.
        let head = chain_head(&*host, level, pos);
        let chain = if head != pos { 1 } else if faced_by_crafter(&*host, level, pos) { 2 } else { 0 };
        let locked = lock_reason(host, level, &key).is_some();
        data.extend([lock, prio, visible as i32, locked as i32, chain]);
        let name = match event.entity.nbt.get(&K_NAME.into()) {
            Some(Tag::String(s)) => s.to_string().unwrap_or_default(),
            _ => String::new(),
        };
        data.extend(pack_name(&name));
        if event.entity.data != data {
            event.entity.data = data;
        } else if !applied && renamed.is_none() {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: CR_X + 176.0,
            height: CR_H,
            slots: crate::slots_of((0..SLOTS).map(|i| Some([CR_X + 8.0 + i as f32 * 18.0, 20.0])).collect()),
            inventory_y: 55.0 + CR_BAND,
            inventory_x: CR_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None, ..Default::default() })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = [event.origin[0] + CR_X, event.origin[1]];
        let data = event.data;
        let get = |i: usize| data.get(i).copied().unwrap_or(0);
        let typed = unpack_name(data.get(29..).unwrap_or(&[]));
        let title = if !typed.is_empty() {
            typed
        } else {
            let mut tmp = vec![0; crate::menu::DATA_FILTER_ID];
            tmp.extend_from_slice(data.get(4..).unwrap_or(&[]));
            crate::menu::unpack_id(&tmp)
                .and_then(|id| Identifier::parse(&id).ok())
                .and_then(|i| host.item_key(&i))
                .and_then(|k| ItemStack::new(k, 1))
                .map(|st| host.hover_name(&st))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| tr!("rsh.autocrafter").to_string())
        };
        let draw = &mut *event.draw;
        // 1.43.0: RS 2's side buttons: lock mode, priority, visible to the manager.
        crate::rscfg::button(draw, o, AC_LOCK, 23 + get(24).clamp(0, 5) as u8);
        crate::rscfg::button(draw, o, AC_PRIO, crate::rscfg::IC_PRIO);
        crate::rscfg::button(draw, o, AC_VISIBLE, if get(26) != 0 { 29 } else { 30 });
        // 1.19.0: Refined Storage's Crafter screen (textures/gui/rs/crafter.png, MIT): the nine
        // patterns in a row at (8, 20), a band for the status, the inventory under it.
        let tex = "refined_storage_horizon:gui/rs/crafter";
        if draw.sprite(tex, [0.0, 0.0, 176.0, 38.0], [o[0], o[1], 176.0, 38.0], None) {
            draw.sprite(tex, [0.0, 39.0, 176.0, 1.0], [o[0], o[1] + 38.0, 176.0, CR_BAND], None);
            draw.sprite(tex, [0.0, 38.0, 176.0, 99.0], [o[0], o[1] + 38.0 + CR_BAND, 176.0, 99.0], None);
        } else {
            almacen::draw_panel_bg(draw, o[0], o[1], 176.0, CR_H);
            for i in 0..SLOTS {
                almacen::draw_slot(draw, o[0] + 8.0 + i as f32 * 18.0, o[1] + 20.0);
            }
            for r in 0..3 {
                for c in 0..9 {
                    almacen::draw_slot(draw, o[0] + 8.0 + c as f32 * 18.0, o[1] + 55.0 + CR_BAND + r as f32 * 18.0);
                }
            }
            for c in 0..9 {
                almacen::draw_slot(draw, o[0] + 8.0 + c as f32 * 18.0, o[1] + 113.0 + CR_BAND);
            }
        }
        // 2.4.2: RS 2's header: the name, «Edit» right after it, the chain state at the right.
        let chain = if get(1) == 0 {
            (tr!("rsh.no_energy_2"), 0xFFC0_3030)
        } else if get(27) != 0 {
            (tr!("rsh.locked"), 0xFFC0_3030)
        } else {
            (match get(28) {
                1 => tr!("rsh.chained"),
                2 => tr!("rsh.chain_head"),
                _ => tr!("rsh.not_chained"),
            }, 0xFF40_4040)
        };
        let cw = draw.text_width(chain.0);
        draw.text(chain.0, [o[0] + 169.0 - cw, o[1] + 6.0], chain.1, false);
        let ew = draw.text_width(tr!("rsh.edit"));
        let bw = ew + 6.0;
        let edit = with(&EDITING, |e| e.clone());
        let name_room = (169.0 - cw - 6.0 - bw - 7.0).max(20.0);
        let name_end = match edit {
            Some(buf) => {
                draw.fill([o[0] + 6.0, o[1] + 4.0, name_room + 2.0, 12.0], 0xFF00_0000);
                almacen::text_fit(draw, &format!("{buf}_"), [o[0] + 8.0, o[1] + 6.0], name_room - 2.0, 0xFFFF_FFFF, false);
                7.0 + name_room + 3.0
            }
            None => {
                almacen::text_fit(draw, &title, [o[0] + 7.0, o[1] + 6.0], name_room, 0xFF40_4040, false);
                7.0 + draw.text_width(&title).min(name_room) + 3.0
            }
        };
        let r = [name_end, 4.0, bw, 13.0];
        if let Ok(mut a) = AC_EDIT_AT.lock() {
            *a = r;
        }
        draw.fill([o[0] + r[0], o[1] + r[1], r[2], r[3]], 0xFF00_0000);
        draw.fill([o[0] + r[0] + 1.0, o[1] + r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF6F_6F6F);
        draw.text(tr!("rsh.edit"), [o[0] + r[0] + 3.0, o[1] + r[1] + 3.0], 0xFFFF_FFFF, true);
        draw.text(tr!("rsh.inventory"), [o[0] + 8.0, o[1] + 43.0 + CR_BAND], 0xFF40_4040, false);
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [event.at[0] - CR_X, event.at[1]];
        if almacen::inside_rect(ac_edit(), at) {
            let current = unpack_name(event.data.get(29..).unwrap_or(&[]));
            with(&EDITING, |e| *e = Some(current));
            return None;
        }
        with(&EDITING, |e| *e = None);
        if almacen::inside_rect(AC_LOCK, at) {
            return Some(crate::rscfg::with_right(B_LOCK, event.right));
        }
        if almacen::inside_rect(AC_VISIBLE, at) {
            return Some(B_VISIBLE);
        }
        if almacen::inside_rect(AC_PRIO, at) {
            // 2.6.6: RS 3.5's priority button opens the Priority screen.
            crate::rsui::open_priority(MENU, crate::rsui::PRIO_SINGLE, event.data.get(25).copied().unwrap_or(0));
            return None;
        }
        None
    }

    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let id = event.context.id;
        let nbt = &mut event.entity.nbt;
        match id {
            B_LOCK | 970 => {
                let now = almacen::read_int(nbt, K_LOCK).rem_euclid(6);
                let next = if id == B_LOCK { (now + 1) % 6 } else { (now + 5) % 6 };
                nbt.insert(K_LOCK.into(), Tag::Int(next));
                with(&PULSE_LOCKED, |m| {
                    m.retain(|k, _| k.1 != event.context.pos);
                });
            }
            B_VISIBLE => {
                let now = almacen::read_int(nbt, K_HIDDEN);
                nbt.insert(K_HIDDEN.into(), Tag::Int(if now != 0 { 0 } else { 1 }));
            }
            _ => {
                let _ = crate::rscfg::handle(id, nbt);
            }
        }
    }

    fn screen_tooltip(&self, _host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let start = event.lines.len();
        let data = event.data.to_vec();
        let g = |i: usize| data.get(i).copied().unwrap_or(0);
        let at = [event.at[0] - CR_X, event.at[1]];
        if almacen::inside_rect(AC_LOCK, at) {
            event.lines.push(tr!("rsh.lock_mode").into());
            event.lines.push(format!("§7{}", lock_names()[g(24).clamp(0, 5) as usize]));
            if g(27) != 0 {
                event.lines.push(tr!("rsh.this_autocrafter_is_locked_right_now").into());
            }
            return;
        }
        if almacen::inside_rect(AC_VISIBLE, at) {
            event.lines.push(tr!("rsh.visible_in_the_autocrafter_manager").into());
            event.lines.push(if g(26) != 0 { tr!("rsh.yes_2").into() } else { tr!("rsh.no_2").into() });
            event.lines.push(tr!("rsh.when_on_you_manage_it_from_the_manager").into());
            return;
        }
        if almacen::inside_rect(AC_PRIO, at) {
            // 2.6.6: RS 3.5's `AutocrafterPrioritySideButtonWidget`: title, value, help.
            event.lines.push(tr!("rsh.priority_title").into());
            event.lines.push(format!("§7{}", g(25)));
            event.lines.push(format!("§8{}", tr!("rsh.prio_autocrafter_help")));
            return;
        }
        if almacen::inside_rect(ac_edit(), at) {
            event.lines.push(tr!("rsh.edit_name").into());
            event.lines.push(tr!("rsh.type_and_press_enter_empty_the_machine_s").into());
            return;
        }
        if at[1] >= 36.0 && at[1] < 52.0 && at[0] < 100.0 && g(28) != 0 {
            event.lines.push(if g(28) == 2 { tr!("rsh.chain_head").into() } else { tr!("rsh.chained").into() });
            event.lines.push(if g(28) == 2 { tr!("rsh.this_autocrafter_is_the_head_of_the_chai").into() } else { tr!("rsh.this_autocrafter_is_part_of_a_chain").into() });
            return;
        }
        #[allow(clippy::redundant_closure_call)]
        (|| {
        if at[1] >= 19.0 && at[1] < 52.0 && at[0] < 170.0 {
            event.lines.push(tr!("rsh.encoded_patterns_up_to_9").into());
            event.lines.push(tr!("rsh.encode_them_in_the_crafting_grid").into());
            event.lines.push(tr!("rsh.grids_with_this_block").into());
            event.lines.push(tr!("rsh.in_their_radius_show_what_they_make").into());
            event.lines.push(tr!("rsh.and_craft_it_when_clicked").into());
            event.lines.push(tr!("rsh.s_per_craft_by_cable", IDLE_COST, COST_CRAFT));
        }
    })();
        crate::almacen::compact_tip(_host, &mut event.lines, start);
    }
}

pub fn our_screen(screen: &ScreenView<'_>) -> bool {
    screen.menu == Some(MENU) || screen.menu == Some(MONITOR_MENU)
}

// 2.6.6: RS 3.5's order and place (`addSideButton`, x = −20, y = 6 + 20i): lock mode,
// priority, visible to the Autocrafter Manager.
const AC_LOCK: [f32; 4] = [-20.0, 6.0, 18.0, 18.0];
const AC_PRIO: [f32; 4] = [-20.0, 26.0, 18.0, 18.0];
const AC_VISIBLE: [f32; 4] = [-20.0, 46.0, 18.0, 18.0];
/// 2.4.2: RS 2 puts «Edit» right after the name; where it is drawn is kept for the clicks.
static AC_EDIT_AT: Mutex<[f32; 4]> = Mutex::new([136.0, 4.0, 34.0, 13.0]);
fn ac_edit() -> [f32; 4] {
    AC_EDIT_AT.lock().map(|r| *r).unwrap_or([136.0, 4.0, 34.0, 13.0])
}
fn lock_names() -> [&'static str; 6] {
    [
    tr!("rsh.never"),
    tr!("rsh.lock_until_a_redstone_pulse_is_received"),
    tr!("rsh.lock_until_the_connected_machine_is_empt"),
    tr!("rsh.lock_until_all_results_are_received"),
    tr!("rsh.lock_until_a_high_redstone_signal"),
    tr!("rsh.lock_until_a_low_redstone_signal"),
    ]
}

// ------------------------------------------------------------------------ 1.15.0: jobs control (Monitor)

/// Cancel the job at `index` (0 = running) on a panel. Returns a status message.
pub fn cancel_job(panel: &Key, index: usize) -> String {
    with(&JOBS, |m| {
        let Some(q) = m.get_mut(panel) else {
            return trs!("rsh.no_jobs_on_this_grid").into();
        };
        if index >= q.len() {
            return trs!("rsh.invalid_index_0", q.len().saturating_sub(1));
        }
        let job = q.remove(index).expect("index checked");
        trs!("rsh.cancelled", job.label, job.done, job.total)
    })
}

/// Cancel every job on a panel.
pub fn cancel_all(panel: &Key) -> String {
    with(&JOBS, |m| {
        let Some(q) = m.get_mut(panel) else {
            return trs!("rsh.no_jobs_on_this_grid").into();
        };
        let n = q.len();
        q.clear();
        trs!("rsh.cancelled_jobs", n)
    })
}

// ------------------------------------------------------------------------ 1.15.0: Pattern Disks

const DISK_CAP: usize = 64;

/// Read all encoded patterns stored in a Pattern Disk item.
pub fn read_disk_patterns(host: &dyn Host, stack: &ItemStack) -> Vec<Pattern> {
    let Some(data) = custom_data(stack) else { return Vec::new() };
    let Some(Tag::List(list)) = data.get(&DISK_KEY.into()) else { return Vec::new() };
    let mut out = Vec::new();
    for tag in list {
        let Tag::Compound(c) = tag else { continue };
        // Rebuild a temporary stack-like NBT so read_pattern works.
        let mut wrap = Compound::new();
        let mut cd = Compound::new();
        cd.insert(PAT_KEY.into(), Tag::Compound(c.clone()));
        wrap.insert("minecraft:custom_data".into(), Tag::Compound(cd));
        // We only need the pattern body; fabricate a minimal stack via encode reverse.
        if let Some(p) = pattern_from_compound(host, c) {
            out.push(p);
        }
    }
    out
}

fn pattern_from_compound(host: &dyn Host, c: &Compound) -> Option<Pattern> {
    let Tag::List(ins) = c.get(&"in".into())? else { return None };
    let Tag::Compound(out_c) = c.get(&"out".into())? else { return None };
    let output = ItemStack::from_nbt(host, out_c)?;
    let out_key = almacen::stack_key(host, &output)?;
    let mut inputs = Vec::new();
    let mut in_keys = Vec::new();
    for tag in ins.iter().take(9) {
        match tag {
            Tag::Compound(cell) if !cell.is_empty() => {
                let st = ItemStack::from_nbt(host, cell)?;
                in_keys.push(Some(almacen::stack_key(host, &st)?));
                inputs.push(almacen::keep_count(st, 1));
            }
            _ => {
                inputs.push(None);
                in_keys.push(None);
            }
        }
    }
    while inputs.len() < 9 {
        inputs.push(None);
        in_keys.push(None);
    }
    Some(Pattern { inputs, in_keys, output, out_key, is_processing: c.get(&"proc".into()).is_some(), special: special_of(c) })
}

/// Write a list of patterns into a blank (or existing) disk. Returns the new stack.
pub fn write_disk_patterns(host: &dyn Host, mut disk: ItemStack, patterns: &[Pattern]) -> Option<ItemStack> {
    let mut list = Vec::new();
    for p in patterns.iter().take(DISK_CAP) {
        let mut pat = Compound::new();
        let mut cells = Vec::new();
        for cell in p.inputs.iter().take(9) {
            cells.push(match cell {
                Some(st) => Tag::Compound(st.to_nbt(host)?),
                None => Tag::Compound(Compound::new()),
            });
        }
        while cells.len() < 9 {
            cells.push(Tag::Compound(Compound::new()));
        }
        pat.insert("in".into(), Tag::List(cells));
        pat.insert("out".into(), Tag::Compound(p.output.to_nbt(host)?));
        if p.is_processing {
            pat.insert("proc".into(), Tag::Byte(1));
        }
        if let Some(name) = special_name(p.special) {
            pat.insert(K_SPECIAL.into(), Tag::String(name.into()));
        }
        list.push(Tag::Compound(pat));
    }
    let mut data = custom_data(&disk).unwrap_or_default();
    data.insert(DISK_KEY.into(), Tag::List(list));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    disk.apply_components(&patch).ok()?;
    Some(disk)
}

/// Add one encoded pattern to a disk (if space). Returns updated disk or None if full/invalid.
pub fn disk_add_pattern(host: &dyn Host, disk: ItemStack, pattern_stack: &ItemStack) -> Option<ItemStack> {
    let mut current = read_disk_patterns(host, &disk);
    if current.len() >= DISK_CAP {
        return None;
    }
    let p = read_pattern(host, pattern_stack)?;
    current.push(p);
    write_disk_patterns(host, disk, &current)
}

// ------------------------------------------------------------------------ 1.15.0: Pattern struct extension + processing

// Note: Pattern gained `is_processing`. Existing code that constructs Pattern must set it.

// ------------------------------------------------------------------------ 1.15.0: Monitor & Pattern Storage blocks

pub const MONITOR_MENU: &str = "refined_storage_horizon:monitor_crafteo";
pub const MONITOR_ENTITY: &str = "monitor_crafteo";
/// How far the Monitor sees panels without a Controller.

pub fn monitor_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: vec![],
        outputs: vec![],
        menu: Some(MONITOR_MENU.into()), ..Default::default() }
}

pub fn controller_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: vec![],
        outputs: vec![],
        menu: Some(CONTROLLER_MENU.into()), ..Default::default() }
}

/// Patterns contributed by Pattern Storage blocks (disks inside) near a position.

pub struct JobRow {
    pub panel: Key,
    pub index: usize,
    pub out_key: String,
    pub out: Option<ItemStack>,
    pub done: u64,
    pub total: u64,
    /// 0 running, 1 queued, 2 waiting on a machine.
    pub state: u8,
    /// 1.43.0: game time it started (RS 2's running time).
    pub started: i64,
    /// 1.44.0: what is left of it, step by step: (key, result, crafts left, 0 crafting /
    /// 1 processing / 2 scheduled), as RS 2's monitor lists a task's resources.
    pub steps: Vec<(String, ItemStack, u64, u8)>,
}

/// Every job of the given panels (1.16.0: the panels of a network), panel by panel.
pub fn job_rows(dim: &str, panels: &[[i32; 3]]) -> Vec<JobRow> {
    let mut rows = with(&JOBS, |m| {
        let mut keys: Vec<&Key> = m
            .iter()
            .filter(|(k, q)| !q.is_empty() && almacen::same_dim(&k.0, dim) && panels.binary_search(&k.1).is_ok())
            .map(|(k, _)| k)
            .collect();
        keys.sort_by(|a, b| a.1.cmp(&b.1));
        let mut rows = Vec::new();
        for k in keys {
            for (i, j) in m[k].iter().enumerate() {
                let last = j.steps.back();
                rows.push(JobRow {
                    panel: k.clone(),
                    index: i,
                    out_key: last.map(|s| s.pattern.out_key.clone()).unwrap_or_default(),
                    out: last.map(|s| s.pattern.proto_out()),
                    done: j.done,
                    total: j.total,
                    state: if i > 0 {
                        1
                    } else if j.steps.front().is_some_and(|s| s.waiting_at.is_some()) {
                        2
                    } else {
                        0
                    },
                    started: j.started,
                    steps: j
                        .steps
                        .iter()
                        .enumerate()
                        .map(|(si, st)| {
                            let state = if si > 0 || i > 0 {
                                2
                            } else if st.waiting_at.is_some() {
                                1
                            } else {
                                0
                            };
                            (st.pattern.out_key.clone(), st.pattern.proto_out(), st.left, state)
                        })
                        .collect(),
                });
            }
        }
        rows
    });
    rows.truncate(256);
    rows
}

/// 1.16.0: the panels a Monitor at `pos` watches: those of its network.
fn monitor_panels(host: &dyn Host, level: LevelRef, dim: &str, pos: [i32; 3], now: i64) -> (Vec<[i32; 3]>, bool) {
    let net = crate::rsnet::network(host, level, dim, pos, now);
    (net.shape.panels.clone(), crate::rsnet::active(&net, now))
}

/// Publishes the Monitor's list (jobs as the panel's list payload: each job's result and what
/// is left; the status text carries «done/total/state» per job, separated by «|»).
/// 1.44.0: the task each Monitor shows the resources of (RS 2's selected task).
static MON_SEL: Mutex<Option<HashMap<Key, usize>>> = Mutex::new(None);

fn mon_selected(key: &Key, rows: &[JobRow]) -> Option<usize> {
    // 2.4.2: as in RS 2, a task is always selected while there is one (the first by default).
    if rows.is_empty() {
        return None;
    }
    with(&MON_SEL, |m| {
        let s = m.get(key).copied().unwrap_or(0);
        if s >= rows.len() {
            m.remove(key);
            return Some(0);
        }
        Some(s)
    })
}

fn publish_monitor(host: &dyn Host, key: &Key, rows: &[JobRow], now: i64) {
    let mut items = Vec::new();
    let mut status = Vec::new();
    let mut detail = Vec::new();
    for r in rows {
        let Some(proto) = r.out.clone() else { continue };
        let _ = host;
        items.push(almacen::Listed { key: r.out_key.clone(), proto, count: r.total.saturating_sub(r.done), craft: false });
        status.push(format!("{}/{}/{}/{}", r.done, r.total, r.state, if r.state == 1 { 0 } else { (now - r.started).max(0) / 20 }));
    }
    // Every job keeps one item even without a result, so the detail's indexes start after them.
    if let Some(sel) = mon_selected(key, rows)
        && items.len() == rows.len()
    {
        for (k, proto, left, state) in rows[sel].steps.iter().take(64) {
            items.push(almacen::Listed { key: k.clone(), proto: proto.clone(), count: *left, craft: false });
            detail.push(format!("{left}/{state}"));
        }
    }
    let status = vec![format!("{}#{}", status.join("|"), detail.join("|"))];
    let version = almacen::version_of(status.iter().map(String::as_str));
    let listing = almacen::Listing { version, power: true, items, filter: Vec::new(), output: String::new(), status: status.concat() };
    with(&almacen::LISTINGS, |m| {
        m.insert(key.clone(), listing);
    });
}

pub struct Monitor;
#[mod_api::horizon_part]
impl BlockPart for Monitor {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
    fn state_for_placement(&self, _level: &dyn LevelHost, _event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        None
    }

    /// Remembers which monitor the player opens (its list comes by the panel's payload);
    /// the furnace template opens the menu. Shift + right click cancels everything.
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        if event.click.side != LogicalSide::Server {
            return None;
        }
        if let Some(no) = crate::rs2::guard_open(host, event.click) {
            return Some(no);
        }
        let pos = event.click.pos;
        let dim = event.click.dimension.key().id().to_string();
        let Some(player) = host.player(event.click.player) else {
            return None;
        };
        let sneaking = player.entity().is_shift_key_down(&*host).unwrap_or(false);
        if sneaking {
            let Some(level) = player.level(&*host) else { return None };
            let now = level.game_time(&*host).unwrap_or(0);
            let (panels, _) = monitor_panels(&*host, level, &dim, pos, now);
            let n = cancel_rows(&job_rows(&dim, &panels));
            let msg = if n == 0 { trs!("rsh.no_jobs_to_cancel").to_string() } else { trs!("rsh.cancelled_job_s_2", n) };
            let _ = player.action_bar(host, crate::lang::text_of(&&msg));
            return Some(InteractionResult::Success);
        }
        with(&almacen::OPEN, |m| {
            m.insert(event.click.player, (dim, pos));
        });
        None
    }
}

/// Cancels every job of the rows' panels; how many.
fn cancel_rows(rows: &[JobRow]) -> usize {
    let mut panels: Vec<Key> = rows.iter().map(|r| r.panel.clone()).collect();
    panels.dedup();
    for p in &panels {
        let _ = cancel_all(p);
    }
    rows.len()
}

/// Monitor buttons: 1 cancel all; 100 + n cancel job n of the list.
pub const MB_CANCEL_ALL: i32 = 1;
#[allow(dead_code)]
pub const MB_PAGE_UP: i32 = 2;
#[allow(dead_code)]
pub const MB_PAGE_DOWN: i32 = 3;
pub const MB_CANCEL: i32 = 100;
pub const MB_BACK: i32 = 4;
pub const MB_SELECT: i32 = 1000;
/// Jobs shown per page.
// 2.4.2: RS 2's Autocrafting Monitor layout (textures/gui/autocrafting_monitor.png).
const RM_MX: f32 = 87.0;
const RM_W: f32 = RM_MX + 254.0;
const RM_H: f32 = 231.0;
const RM_LEFT: [f32; 4] = [0.0, 0.0, 88.0, 182.0];
const RM_LIST: [f32; 4] = [6.0, 6.0, 66.0, 170.0];
const RM_LSCROLL: [f32; 4] = [73.0, 6.0, 12.0, 170.0];
const RM_TASK_H: f32 = 22.0;
const RM_TASKS: usize = 7;
const RM_RSCROLL: [f32; 4] = [234.0, 19.0, 14.0, 181.0];
const RM_CELL_W: f32 = 73.67;
const RM_CELL_H: f32 = 30.0;
const RM_CELL_ROWS: usize = 6;
const RM_CANCEL: [f32; 4] = [6.0, 203.0, 47.0, 20.0];
const RM_CANCEL_ALL: [f32; 4] = [57.0, 203.0, 63.0, 20.0];

static MON_CELLS: Mutex<usize> = Mutex::new(0);
fn mon_cell_scroll() -> usize {
    *MON_CELLS.lock().unwrap_or_else(|e| e.into_inner())
}
fn set_mon_cell_scroll(v: usize) {
    *MON_CELLS.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// RS 2's scroll bar: the dark track and the light handle.
fn scrollbar(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], top: usize, total: usize, shown: usize) {
    let (x, y) = (o[0] + r[0], o[1] + r[1]);
    draw.fill([x, y, r[2], r[3]], 0xFF8B_8B8B);
    let room = r[3] - 15.0;
    let frac = if total > shown { top as f32 / (total - shown) as f32 } else { 0.0 };
    let hy = y + 1.0 + room * frac.clamp(0.0, 1.0);
    let on = total > shown;
    draw.fill([x + 1.0, hy, r[2] - 2.0, 13.0], if on { 0xFFC6_C6C6 } else { 0xFFA0_A0A0 });
    draw.fill([x + 1.0, hy, r[2] - 2.0, 1.0], 0xFFFF_FFFF);
    draw.fill([x + 1.0, hy + 12.0, r[2] - 2.0, 1.0], 0xFF55_5555);
    for k in 0..4 {
        draw.fill([x + 3.0, hy + 4.0 + k as f32 * 2.0, r[2] - 6.0, 1.0], 0xFF55_5555);
    }
}

#[allow(dead_code)]
pub const MON_ROWS: usize = 5;
#[allow(dead_code)]
pub const MON_W: f32 = 176.0;
#[allow(dead_code)]
pub const MON_LIST: [f32; 4] = [7.0, 17.0, 162.0, 94.0];
#[allow(dead_code)]
pub const MON_ALL: [f32; 4] = [8.0, 115.0, 84.0, 14.0];
#[allow(dead_code)]
pub const MON_UP: [f32; 4] = [128.0, 115.0, 18.0, 14.0];
#[allow(dead_code)]
pub const MON_DOWN: [f32; 4] = [150.0, 115.0, 18.0, 14.0];
#[allow(dead_code)]
pub const MON_INV_Y: f32 = 144.0;
#[allow(dead_code)]
pub const MON_H: f32 = MON_INV_Y + 58.0 + 18.0 + 7.0;

#[allow(dead_code)]
fn mon_row_y(i: usize) -> f32 {
    MON_LIST[1] + 2.0 + i as f32 * 18.0
}

#[allow(dead_code)]
fn mon_x_rect(i: usize) -> [f32; 4] {
    [MON_LIST[0] + MON_LIST[2] - 16.0, mon_row_y(i) + 3.0, 12.0, 12.0]
}

static MON_PAGE: Mutex<usize> = Mutex::new(0);

fn mon_page() -> usize {
    *MON_PAGE.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_mon_page(p: usize) {
    *MON_PAGE.lock().unwrap_or_else(|e| e.into_inner()) = p;
}

fn button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], label: &str, color: u32) {
    let (x, y) = (o[0] + r[0], o[1] + r[1]);
    draw.fill([x, y, r[2], r[3]], 0xFF00_0000);
    draw.fill([x + 1.0, y + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFFEE_EEEE);
    draw.fill([x + 2.0, y + 2.0, r[2] - 3.0, r[3] - 3.0], 0xFF55_5555);
    draw.fill([x + 2.0, y + 2.0, r[2] - 4.0, r[3] - 4.0], color);
    let w = draw.text_width(label);
    draw.text(label, [x + (r[2] - w) / 2.0, y + (r[3] - 8.0) / 2.0], 0xFFFF_FFFF, true);
}

/// 1.43.0: each job's running time in seconds, in the order of [`monitor_rows_client`].
#[allow(dead_code)]
fn monitor_times_client() -> Vec<u64> {
    let (entries, status) = almacen::client_rows();
    let status = status.split('#').next().unwrap_or("").to_string();
    let parts: Vec<&str> = if status.is_empty() { Vec::new() } else { status.split('|').collect() };
    entries
        .iter()
        .filter_map(|(_, _, index)| parts.get(*index as usize))
        .filter(|p| p.split('/').count() >= 3)
        .map(|p| p.split('/').nth(3).and_then(|x| x.parse().ok()).unwrap_or(0))
        .collect()
}

/// 1.44.0: the selected task's steps (result, name, crafts left, state).
fn monitor_detail_client() -> Vec<(ItemStack, String, u64, u8)> {
    let (entries, status) = almacen::client_rows();
    let mut halves = status.splitn(2, '#');
    let jobs = halves.next().unwrap_or("");
    let njobs = if jobs.is_empty() { 0 } else { jobs.split('|').count() };
    let parts: Vec<&str> = halves.next().unwrap_or("").split('|').filter(|x| !x.is_empty()).collect();
    let mut out = Vec::new();
    for (stack, name, index) in entries {
        let Some(i) = (index as usize).checked_sub(njobs) else { continue };
        let Some(p) = parts.get(i) else { continue };
        let f: Vec<u64> = p.split('/').map(|x| x.parse().unwrap_or(0)).collect();
        out.push((stack, name, f.first().copied().unwrap_or(0), f.get(1).copied().unwrap_or(2) as u8));
    }
    out
}

fn monitor_rows_client() -> Vec<(ItemStack, String, u64, u64, u8)> {
    let (entries, status) = almacen::client_rows();
    let status = status.split('#').next().unwrap_or("").to_string();
    let parts: Vec<&str> = if status.is_empty() { Vec::new() } else { status.split('|').collect() };
    let mut out = Vec::new();
    for (stack, name, index) in entries {
        let Some(p) = parts.get(index as usize) else { continue };
        let f: Vec<u64> = p.split('/').map(|x| x.parse().unwrap_or(0)).collect();
        if f.len() < 3 {
            continue;
        }
        out.push((stack, name, f[0], f[1], f[2] as u8));
    }
    out
}

#[mod_api::horizon_part]
impl BlockEntityPart for Monitor {
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let pos = event.context.pos;
        let Some(player) = host.player(event.context.player) else { return };
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let Some(level) = player.level(&*host) else { return };
        let now = level.game_time(&*host).unwrap_or(0);
        // 2.3.0: a Wireless Autocrafting Monitor checks its transmitter's reach live, as the
        // Wireless Grid: out of reach it stays open but cancels nothing (RS 2: inactive).
        let who = event.context.player;
        let wireless = with(&crate::almacen::WIRELESS, |m| m.get(&who).copied()) == Some(pos);
        if wireless && !crate::almacen::in_reach(host, who, &(dim.clone(), pos), now) {
            let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.no_transmitter_in_range")));
            return;
        }
        let (panels, _) = monitor_panels(&*host, level, &dim, pos, now);
        let rows = job_rows(&dim, &panels);
        let id = event.context.id;
        let key: Key = (host.dimension().to_string(), pos);
        if id == MB_BACK {
            with(&MON_SEL, |m| m.retain(|k, _| k.1 != pos));
            publish_monitor(&*host, &key, &rows, now);
            return;
        }
        if (MB_SELECT..MB_SELECT + 256).contains(&id) {
            let i = (id - MB_SELECT) as usize;
            if i < rows.len() {
                with(&MON_SEL, |m| {
                    m.retain(|k, _| k.1 != pos);
                    m.insert(key.clone(), i);
                });
            }
            publish_monitor(&*host, &key, &rows, now);
            return;
        }
        let msg = if id == MB_CANCEL_ALL {
            let n = cancel_rows(&rows);
            if n == 0 { trs!("rsh.no_jobs").to_string() } else { trs!("rsh.cancelled_job_s", n) }
        } else if id >= MB_CANCEL {
            match rows.get((id - MB_CANCEL) as usize) {
                Some(row) => cancel_job(&row.panel, row.index),
                None => trs!("rsh.that_job_has_already_finished").into(),
            }
        } else {
            return;
        };
        let rows = job_rows(&dim, &panels);
        publish_monitor(&*host, &key, &rows, now);
        let _ = dim;
        let _ = (player, msg);
    }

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
        let phase = (pos[0] * 5 + pos[2] * 3 + pos[1]).rem_euclid(2) as i64;
        if (time + phase).rem_euclid(2) != 0 {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let (panels, active) = monitor_panels(&*host, level, &dim, pos, time);
        crate::rsnet::show_active(host, level, pos, active);
        let rows = job_rows(&dim, &panels);
        publish_monitor(&*host, &(dim.clone(), pos), &rows, time);
        // Data slots (menu/monitor_crafteo.json, 8): jobs, crafts left (≤ 32767), network
        // active, panels on the network.
        let left: u64 = rows.iter().map(|j| j.total.saturating_sub(j.done)).sum();
        let sel = mon_selected(&(dim.clone(), pos), &rows).map_or(0, |s| s as i32 + 1);
        let data = vec![rows.len() as i32, left.min(32767) as i32, active as i32, panels.len().min(32767) as i32, sel, 0, 0, 0];
        if event.entity.data != data {
            event.entity.data = data;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    /// 2.4.2: RS 2's Autocrafting Monitor: the task list on the left, the selected task's
    /// resources as cells on the right, «Cancel» and «Cancel all» under them; no inventory.
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: RM_W,
            height: RM_H,
            slots: vec![None],
            // RS 2 shows no inventory: it is left far below the screen.
            inventory_y: 4000.0,
            inventory_x: 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None, ..Default::default() })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let _ = almacen::client_touch();
        let o = event.origin;
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        let rows = monitor_rows_client();
        let sel = (g(4) > 0).then(|| (g(4) - 1) as usize);
        // Left: the task list (RS 2 draws it as its own panel beside the monitor).
        almacen::machine_frame(draw, o, RM_LEFT[2], RM_LEFT[3], "");
        let ll = RM_LIST;
        almacen::draw_inset(draw, [o[0] + ll[0], o[1] + ll[1], ll[2], ll[3]], 0xFFDB_DBDB);
        let lt = mon_page().min(rows.len().saturating_sub(RM_TASKS));
        scrollbar(draw, o, RM_LSCROLL, lt, rows.len(), RM_TASKS);
        for (i, (stack, name, done, total, _state)) in rows.iter().skip(lt).take(RM_TASKS).enumerate() {
            let y = o[1] + ll[1] + 1.0 + i as f32 * RM_TASK_H;
            let x = o[0] + ll[0] + 1.0;
            let chosen = sel == Some(lt + i);
            if chosen {
                draw.fill([x, y, ll[2] - 2.0, RM_TASK_H], 0xFF2B_2B2B);
            }
            let _ = draw.item_stack(stack, [x + 2.0, y + 3.0], 16.0);
            let col = if chosen { 0xFFFF_FFFF } else { 0xFF40_4040 };
            let mut label = name.clone();
            while label.chars().count() > 2 && draw.text_width(&label) * 0.6 > ll[2] - 24.0 {
                label.pop();
            }
            draw.text_scaled(&label, [x + 21.0, y + 5.0], col, false, 0.6);
            let pct = if *total == 0 { 0 } else { (*done * 100 / *total).min(100) };
            draw.text_scaled(&format!("{pct}%"), [x + 21.0, y + 11.0], col, false, 0.6);
        }
        // Right: RS 2's monitor texture, its title and the resource cells.
        let mx = o[0] + RM_MX;
        if !draw.sprite("refined_storage_horizon:gui/rs/autocrafting_monitor", [0.0, 0.0, 254.0, 231.0], [mx, o[1], 254.0, 231.0], None) {
            almacen::machine_frame(draw, [mx, o[1]], 254.0, 231.0, "");
            almacen::draw_inset(draw, [mx + 7.0, o[1] + 19.0, 222.0, 181.0], 0xFFDB_DBDB);
        }
        almacen::text_fit(draw, tr!("rsh.autocrafting_monitor"), [mx + 8.0, o[1] + 7.0], 220.0, 0xFF40_4040, false);
        let steps = if sel.is_some() { monitor_detail_client() } else { Vec::new() };
        let cells_top = steps.len().div_ceil(3);
        let ct = mon_cell_scroll().min(cells_top.saturating_sub(RM_CELL_ROWS));
        scrollbar(draw, [mx, o[1]], RM_RSCROLL, ct, cells_top, RM_CELL_ROWS);
        if rows.is_empty() {
            let msg = if g(2) != 0 { tr!("rsh.no_crafting_jobs") } else { tr!("rsh.network_without_controller_energy") };
            draw.text(msg, [mx + 12.0, o[1] + 24.0], 0xFF60_6060, false);
        }
        for (k, (stack, _name, left, state)) in steps.iter().skip(ct * 3).take(RM_CELL_ROWS * 3).enumerate() {
            let cx = mx + 8.0 + (k % 3) as f32 * RM_CELL_W;
            let cy = o[1] + 20.0 + (k / 3) as f32 * RM_CELL_H;
            let bg = match state {
                1 => 0xFFDA_EAF6,
                2 => 0xFFE9_E5C9,
                _ => 0,
            };
            if bg != 0 {
                draw.fill([cx, cy, RM_CELL_W - 1.0, RM_CELL_H - 1.0], bg);
            }
            draw.fill([cx + RM_CELL_W - 1.0, cy, 1.0, RM_CELL_H], 0xFF8B_8B8B);
            draw.fill([cx, cy + RM_CELL_H - 1.0, RM_CELL_W, 1.0], 0xFF8B_8B8B);
            let _ = draw.item_stack(stack, [cx + 2.0, cy + 7.0], 16.0);
            let what = match state {
                0 => tr!("rsh.mon_crafting", left),
                1 => tr!("rsh.mon_processing", left),
                _ => tr!("rsh.mon_scheduled", left),
            };
            draw.text_scaled(&what, [cx + 21.0, cy + 9.0], 0xFF40_4040, false, 0.6);
        }
        let has = sel.is_some();
        button(draw, [mx, o[1]], RM_CANCEL, tr!("rsh.cancel"), if has { 0xFF6F_6F6F } else { 0xFF9A_9A9A });
        button(draw, [mx, o[1]], RM_CANCEL_ALL, tr!("rsh.cancel_all"), if rows.is_empty() { 0xFF9A_9A9A } else { 0xFF6F_6F6F });
        let _ = host;
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = event.at;
        let rows = monitor_rows_client();
        let sel = event.data.get(4).copied().unwrap_or(0);
        let rel = [at[0] - RM_MX, at[1]];
        if almacen::inside_rect(RM_CANCEL, rel) {
            return (sel > 0).then(|| MB_CANCEL + sel - 1);
        }
        if almacen::inside_rect(RM_CANCEL_ALL, rel) {
            return Some(MB_CANCEL_ALL);
        }
        // The scroll bars: the upper half goes up, the lower half down.
        let r = RM_LSCROLL;
        if almacen::inside_rect(r, at) {
            let top = mon_page().min(rows.len().saturating_sub(RM_TASKS));
            set_mon_page(if at[1] < r[1] + r[3] / 2.0 { top.saturating_sub(1) } else { (top + 1).min(rows.len().saturating_sub(RM_TASKS)) });
            return None;
        }
        let r = RM_RSCROLL;
        if almacen::inside_rect(r, rel) {
            let n = monitor_detail_client().len().div_ceil(3).saturating_sub(RM_CELL_ROWS);
            let top = mon_cell_scroll().min(n);
            set_mon_cell_scroll(if rel[1] < r[1] + r[3] / 2.0 { top.saturating_sub(1) } else { (top + 1).min(n) });
            return None;
        }
        let ll = RM_LIST;
        if at[0] >= ll[0] && at[0] < ll[0] + ll[2] && at[1] >= ll[1] && at[1] < ll[1] + ll[3] {
            let lt = mon_page().min(rows.len().saturating_sub(RM_TASKS));
            let i = ((at[1] - ll[1] - 1.0) / RM_TASK_H).floor().max(0.0) as usize + lt;
            if i < rows.len() {
                set_mon_cell_scroll(0);
                return Some(MB_SELECT + i as i32);
            }
        }
        None
    }

    fn screen_tooltip(&self, _host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let at = event.at;
        let rows = monitor_rows_client();
        let ll = RM_LIST;
        if at[0] >= ll[0] && at[0] < ll[0] + ll[2] && at[1] >= ll[1] && at[1] < ll[1] + ll[3] {
            let lt = mon_page().min(rows.len().saturating_sub(RM_TASKS));
            let i = ((at[1] - ll[1] - 1.0) / RM_TASK_H).floor().max(0.0) as usize + lt;
            if let Some((_, name, done, total, _)) = rows.get(i) {
                event.lines.push(name.clone());
                event.lines.push(format!("§7{}", tr!("rsh.crafts", done, total)));
            }
            return;
        }
        let rel = [at[0] - RM_MX, at[1]];
        if event.data.get(4).copied().unwrap_or(0) > 0 && rel[0] >= 8.0 && rel[1] >= 20.0 {
            let steps = monitor_detail_client();
            let ct = mon_cell_scroll().min(steps.len().div_ceil(3).saturating_sub(RM_CELL_ROWS));
            let col = ((rel[0] - 8.0) / RM_CELL_W).floor() as usize;
            let row = ((rel[1] - 20.0) / RM_CELL_H).floor() as usize;
            if col < 3 && row < RM_CELL_ROWS
                && let Some((_, name, _, _)) = steps.get((ct + row) * 3 + col)
            {
                event.lines.push(name.clone());
            }
        }
    }
}

// ------------------------------------------------------------------------ 1.15.1 / 1.15.4: Controller

#[derive(Clone, Copy)]
struct CtrlInfo {
    time: i64,
    powered: bool,
}

static CONTROLLERS: Mutex<Option<HashMap<Key, CtrlInfo>>> = Mutex::new(None);

/// Electricity the controller takes every second.
pub const CONTROLLER_IDLE: u32 = 8;

pub fn register_controller(key: Key, time: i64, powered: bool) {
    with(&CONTROLLERS, |m| {
        m.insert(key, CtrlInfo { time, powered });
        m.retain(|_, i| (time - i.time).abs() <= 200);
    });
}

/// 1.16.0: whether the controller at `pos` has electricity (heard from in the last 3 s).
pub fn controller_powered(dim: &str, pos: [i32; 3], now: i64) -> bool {
    with(&CONTROLLERS, |m| m.iter().any(|(k, i)| k.1 == pos && i.powered && almacen::same_dim(&k.0, dim) && (now - i.time).abs() <= 60))
}

pub struct Controller;

/// 2.4.2: Controllers being broken → the energy their item takes.
static CTRL_CARRY: Mutex<Option<HashMap<[i32; 3], u64>>> = Mutex::new(None);
const K_ITEM_ENERGY: &str = "rs_energia";
/// 2.4.2: the Controller items (registration), to find the Controller among a break's drops.
pub static CTRL_ITEMS: Mutex<Vec<ItemKey>> = Mutex::new(Vec::new());

/// 2.4.2: a Controller's drop carries its energy (`block_drops`).
pub fn controller_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    let Some(block) = level.state_block(event.state) else { return };
    if !is_controller_id(block) {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let Some(energy) = with(&CTRL_CARRY, |m| m.remove(&pos)) else { return };
    for d in event.drops.iter_mut() {
        if !CTRL_ITEMS.lock().map(|v| v.contains(&d.stack.item())).unwrap_or(false) {
            continue;
        }
        let mut data = custom_data(&d.stack).unwrap_or_default();
        if energy == 0 {
            data.remove(&K_ITEM_ENERGY.into());
        } else {
            data.insert(K_ITEM_ENERGY.into(), Tag::Int(energy.min(i32::MAX as u64) as i32));
        }
        let mut patch = Compound::new();
        patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
        let mut st = d.stack.clone();
        if st.apply_components(&patch).is_ok() {
            d.stack = st;
        }
        break;
    }
}

fn is_controller_id(id: &str) -> bool {
    let n = id.strip_prefix("refined_storage_horizon:").unwrap_or("");
    n.starts_with("controlador_red") || n.starts_with("controlador_creativo")
}

/// 2.4.2: the Controller item: the energy bar under it (RS 2) and its energy back in the block.
pub struct ControllerItem;

#[mod_api::horizon_part]
impl ItemPart for ControllerItem {
    fn item_bar(&self, host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let id = event.stack.item().id(host);
        let frac = if id.contains("controlador_creativo") {
            1.0
        } else {
            let e = custom_data(event.stack)
                .and_then(|d| match d.get(&K_ITEM_ENERGY.into()) {
                    Some(Tag::Int(v)) => Some((*v).max(0) as f64),
                    Some(Tag::Long(v)) => Some((*v).max(0) as f64),
                    _ => None,
                })
                .unwrap_or(0.0);
            (e / crate::energia::CONTROLLER_CAPACITY as f64).clamp(0.0, 1.0)
        };
        let width = (frac * 13.0).round() as i32;
        // Vanilla's bar colour: red when empty through green when full.
        let hue = (frac / 3.0) as f32;
        *event.bar = Some((width, hsv_rgb(hue)));
    }

    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(Tag::Int(energy)) = custom_data(event.stack).and_then(|d| d.get(&K_ITEM_ENERGY.into()).cloned()) else { return };
        let dim = event.placer.and_then(|p| p.dimension(&*host)).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let Some(level) = host.level(&dim) else { return };
        let Some(entity) = host.block_entity(level, event.pos) else { return };
        let mut c = Compound::new();
        c.insert("energy".into(), Tag::Int(energy.clamp(0, crate::energia::CONTROLLER_CAPACITY)));
        let _ = entity.merge_data(host, c);
        crate::energia::bump();
    }
}

/// 2.6.0: vanilla's bar colour for a fill `frac` (red empty through green full).
pub fn bar_colour(frac: f64) -> u32 {
    hsv_rgb((frac.clamp(0.0, 1.0) / 3.0) as f32)
}

fn hsv_rgb(h: f32) -> u32 {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let x = 1.0 - (h6 % 2.0 - 1.0).abs();
    let (r, g, b) = match h6 as i32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    (((r * 255.0) as u32) << 16) | (((g * 255.0) as u32) << 8) | ((b * 255.0) as u32)
}

#[mod_api::horizon_part]
impl BlockPart for Controller {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        if let Some(keep) = crate::rs2::guard_break(host, event.player, event.pos) {
            return Some(keep);
        }
        // 2.4.2: as in RS 2, the Controller's item keeps the energy it had.
        if event.will_harvest
            && let Some(player) = host.player(event.player)
        {
            let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
            if let Some(level) = host.level(&dim)
                && let Some(entity) = host.block_entity(level, event.pos)
            {
                let nbt = entity.data(&*host).unwrap_or_default();
                with(&CTRL_CARRY, |m| {
                    if m.len() > 64 {
                        m.clear();
                    }
                    m.insert(event.pos, crate::energia::stored(&nbt));
                });
            }
        }
        None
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

/// Controller data slots (menu/controlador_red.json, 8).
pub const CD_POWER: usize = 0;
pub const CD_STORED_K: usize = 1;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_PANELS: usize = 2;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_DRIVES: usize = 3;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_CRAFTERS: usize = 4;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_STORAGES: usize = 5;
pub const CD_JOBS: usize = 6;
/// 1.16.0: blocks on the network (was the radius); CD_POWER is 2 with two controllers.
pub const CD_DEVICES: usize = 7;
/// 1.19.0: what the generators and batteries can hold (k), and the network's use per second.
pub const CD_CAP_K: usize = 8;
pub const CD_USE: usize = 9;
/// 1.41.0: more kinds for the screen (each with its own usage).
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_MONITORS: usize = 10;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_PORTS: usize = 11;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_EXTERNALS: usize = 12;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_TRANSMITTERS: usize = 13;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_SECURITY: usize = 14;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_LINKS: usize = 15;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_OTHERS: usize = 16;
#[allow(dead_code)] // slot kept in the menu layout
pub const CD_CONTROLLERS: usize = 17;
/// 1.19.0: Refined Storage's Controller screen (textures/gui/rs/controller.png, MIT): the energy
/// bar on the left, the four info cells, the inventory at y 99.
const CT_W: f32 = 176.0;
/// 2.5.0: RS 3.5.0's Controller screen is 189 high, the inventory at 107 (label at 94).
const CT_H: f32 = 189.0;
const CT_INV_Y: f32 = 107.0;
/// The side buttons' column left of the screen.
const CT_X: f32 = 24.0;
const CT_RS_BTN: [f32; 4] = [-20.0, 6.0, 18.0, 18.0];
const CT_FILL: &str = "refined_storage_horizon:gui/rs/progress_vertical";
const CT_FRAME: &str = "refined_storage_horizon:gui/rs/progress_container";
/// 2.5.0: redstone mode, RS 3.5.0 usage per tick and whether the Controller spends it.
pub const CD_RS: usize = 18;
pub const CD_RS_TICK: usize = 19;
pub const CD_RS_MODE: usize = 20;
// 1.25.1: RS's own controller screen (the one the user showed): the energy bar on the left,
// a 2 × 2 grid of device cells (name, icon, count) and the scrollbar on the right.
const CT_BAR: [f32; 4] = [79.0, 19.0, 18.0, 72.0];

/// RS 2's progress bar container (a 3 × 3 nine-slice sprite).
pub(crate) fn progress_container(draw: &mut dyn DrawContext, r: [f32; 4]) {
    let ok = draw.sprite(CT_FRAME, [0.0, 0.0, 1.0, 1.0], [r[0], r[1], 1.0, 1.0], None);
    if ok {
        draw.sprite(CT_FRAME, [1.0, 0.0, 1.0, 1.0], [r[0] + 1.0, r[1], r[2] - 2.0, 1.0], None);
        draw.sprite(CT_FRAME, [2.0, 0.0, 1.0, 1.0], [r[0] + r[2] - 1.0, r[1], 1.0, 1.0], None);
        draw.sprite(CT_FRAME, [0.0, 1.0, 1.0, 1.0], [r[0], r[1] + 1.0, 1.0, r[3] - 2.0], None);
        draw.sprite(CT_FRAME, [1.0, 1.0, 1.0, 1.0], [r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], None);
        draw.sprite(CT_FRAME, [2.0, 1.0, 1.0, 1.0], [r[0] + r[2] - 1.0, r[1] + 1.0, 1.0, r[3] - 2.0], None);
        draw.sprite(CT_FRAME, [0.0, 2.0, 1.0, 1.0], [r[0], r[1] + r[3] - 1.0, 1.0, 1.0], None);
        draw.sprite(CT_FRAME, [1.0, 2.0, 1.0, 1.0], [r[0] + 1.0, r[1] + r[3] - 1.0, r[2] - 2.0, 1.0], None);
        draw.sprite(CT_FRAME, [2.0, 2.0, 1.0, 1.0], [r[0] + r[2] - 1.0, r[1] + r[3] - 1.0, 1.0, 1.0], None);
    } else {
        almacen::draw_inset(draw, r, 0xFF8B_8B8B);
    }
}

/// 2.5.0: RS 3.5.0's Controller screen has no device cells (the Network Monitor lists the
/// devices), so the mouse wheel has nothing to scroll there.
pub fn controller_scroll(_screen: &ScreenView<'_>, _amount: f64, _n: usize) -> bool {
    false
}

static CT_COUNT: Mutex<usize> = Mutex::new(0);
pub fn controller_count() -> usize {
    *CT_COUNT.lock().unwrap()
}
const CT_TEX: &str = "refined_storage_horizon:gui/rs/controller";

#[mod_api::horizon_part]
impl BlockEntityPart for Controller {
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
        let key: Key = (dim.clone(), pos);
        let net_changed = crate::energia::changed(&dim, pos);
        let phase = (pos[0] * 13 + pos[2] * 7 + pos[1]).rem_euclid(20) as i64;
        if !net_changed && (time + phase).rem_euclid(20) != 0 {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        // 1.16.0: the network is what the Cable joins to this controller.
        let net = crate::rsnet::network(&*host, level, &dim, pos, time);
        let shape = &net.shape;
        // 1.27.0: several controllers may share a network (RS 2): they split its upkeep.
        let alone = true;
        let creative = level
            .block(&*host, pos)
            .is_some_and(|b| crate::rsnet::canon(&b.id(&*host)) == crate::rs2::CREATIVE_CONTROLLER);
        let sharing = shape.controllers.len().max(1) as u32;
        // 1.41.0: each kind of block has its own usage (RS 2), no longer 1/s for all.
        let legacy_cost = (CONTROLLER_IDLE + shape.upkeep()).div_ceil(sharing);
        // 2.5.0: RS 3.5.0's energy usage per tick of every device (Options > Mods > «RS 2
        // energy usage»); the controller pays a second's worth (× 20) at a time.
        let rs_mode = crate::nmonitor::rs_energy(&*host);
        let rs_tick = crate::nmonitor::network_usage_rs(&*host, level, &net, time);
        let cost = if rs_mode { (rs_tick.saturating_mul(20).min(u32::MAX as u64) as u32).div_ceil(sharing) } else { legacy_cost };
        // 2.5.0: RS 2's redstone mode: an inactive controller gives the network no energy.
        let rs_ok = crate::rscfg::redstone_ok(&*host, level, pos, &event.entity.nbt);
        // RS 2: the controller's own buffer pays the network's upkeep (filled by other mods).
        let free = creative || !crate::energia::required(&*host);
        let before = crate::energia::stored(&event.entity.nbt);
        let drew = rs_ok && (free || crate::energia::draw(&mut event.entity.nbt, cost));
        // The draw edits the saved buffer: the tick must then be applied, never discarded.
        let spent = crate::energia::stored(&event.entity.nbt) != before;
        // 1.22.0: a missed draw only switches the network off after 3 checks in a row.
        let misses = match event.entity.nbt.get(&"fallos_energia".into()) { Some(Tag::Int(n)) => *n, _ => 0 };
        let new_misses = if drew { 0 } else { (misses + 1).min(10) };
        let spent = spent || new_misses != misses;
        let misses = new_misses;
        event.entity.nbt.insert("fallos_energia".into(), Tag::Int(misses));
        let stored = crate::energia::stored(&event.entity.nbt);
        let capacity = crate::energia::CONTROLLER_CAPACITY as u64;
        let powered = alone && rs_ok && (drew || misses < 3 && stored > 0);
        register_controller(key.clone(), time, powered);
        crate::rsnet::show_active(host, level, pos, powered);
        let (stored_k, cap_k) = if free {
            let k = (crate::rsnet::CREATIVE_ENERGY / 1000).min(32767) as i32;
            (k, k)
        } else {
            ((stored / 1000).min(32767) as i32, (capacity / 1000).min(32767) as i32)
        };
        let jobs = job_rows(&dim, &shape.panels).len();
        let n = |v: usize| v.min(32767) as i32;
        // 1.21.0: red or orange like RS's controller when its energy runs low.
        let look = if free { 0 } else { crate::visual::controller_level_steady(crate::visual::get(&event.entity.nbt), powered, stored, capacity) };
        let look_changed = crate::visual::set(host, pos, &mut event.entity.nbt, look);
        // RS 2: the controller's front shows its energy: nearly off (red), nearly on (orange).
        for (prop, on) in [("bajo", look == 1 || look == 2), ("rojo", look == 1)] {
            let want = if on { "true" } else { "false" };
            if level.block_property(&*host, pos, prop).is_some_and(|v| v != want) {
                host.set_block_property(pos, prop, want);
            }
        }
        let data = vec![
            if alone { powered as i32 } else { 2 },
            stored_k,
            n(shape.panels.len()),
            n(shape.drives.len()),
            n(shape.crafters.len()),
            n(shape.storages.len()),
            n(jobs),
            n(shape.devices()),
            cap_k,
            cost.min(32767) as i32,
            n(shape.monitors.len()),
            n(shape.ports.len()),
            n(shape.externals.len()),
            n(shape.transmitters.len()),
            n(shape.security.len()),
            n(shape.emitters.len() + shape.receivers.len()),
            n(shape.others.len()),
            n(shape.controllers.len()),
            crate::almacen::read_int(&event.entity.nbt, crate::rscfg::K_RS).clamp(0, 2),
            rs_tick.min(32767) as i32,
            rs_mode as i32,
        ];
        if event.entity.data != data {
            event.entity.data = data;
        } else if !look_changed && !spent {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        crate::visual::update_tag(&event.entity.nbt)
    }

    fn block_entity_submit(&self, _host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        crate::visual::draw_controller(event);
    }

    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        // 2.5.0: RS 2's redstone mode side button.
        let _ = crate::rscfg::handle(event.context.id, &mut event.entity.nbt);
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        // 2.5.0: RS 3.5.0's Controller screen (176 × 189, inventory at 107), with the side
        // buttons left of it.
        Some(Screen {
            width: CT_X + CT_W,
            height: CT_H,
            slots: vec![None],
            inventory_y: CT_INV_Y,
            inventory_x: CT_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None, ..Default::default() })
    }

    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = [event.origin[0] + CT_X, event.origin[1]];
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        crate::rscfg::button(draw, o, CT_RS_BTN, crate::rscfg::IC_RS[g(CD_RS).clamp(0, 2) as usize]);
        if !draw.sprite(CT_TEX, [0.0, 0.0, CT_W, CT_H], [o[0], o[1], CT_W, CT_H], None) {
            almacen::machine_frame(draw, o, CT_W, CT_H, "");
            for r in 0..3 {
                for c in 0..9 {
                    almacen::draw_slot(draw, o[0] + 8.0 + c as f32 * 18.0, o[1] + CT_INV_Y + r as f32 * 18.0);
                }
            }
            for c in 0..9 {
                almacen::draw_slot(draw, o[0] + 8.0 + c as f32 * 18.0, o[1] + CT_INV_Y + 58.0);
            }
        }
        let title = if crate::rsnet::canon(event.block) == crate::rs2::CREATIVE_CONTROLLER { tr!("rsh.creative_controller") } else { tr!("rsh.controller") };
        almacen::text_fit(draw, title, [o[0] + 8.0, o[1] + 6.0], CT_W - 16.0, 0xFF40_4040, false);
        // RS 2's ProgressBarWidget (18 × 72 at 79, 19): its container and the vertical fill.
        let stored = g(CD_STORED_K).max(0) as f32;
        let cap = (g(CD_CAP_K).max(0) as f32).max(stored).max(1.0);
        let bar = [o[0] + CT_BAR[0], o[1] + CT_BAR[1], CT_BAR[2], CT_BAR[3]];
        progress_container(draw, bar);
        let h = ((CT_BAR[3] - 2.0) * stored / cap).floor().clamp(0.0, CT_BAR[3] - 2.0);
        if h > 0.0 {
            let dst = [bar[0] + 1.0, bar[1] + bar[3] - 1.0 - h, bar[2] - 2.0, h];
            if !draw.sprite(CT_FILL, [0.0, CT_BAR[3] - 2.0 - h, 16.0, h], dst, None) {
                draw.fill(dst, 0xFF1B_B4C8);
            }
        }
        draw.text(tr!("rsh.inventory"), [o[0] + 8.0, o[1] + 94.0], 0xFF40_4040, false);
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [event.at[0] - CT_X, event.at[1]];
        if almacen::inside_rect(CT_RS_BTN, at) {
            return Some(crate::rscfg::with_right(crate::rscfg::B_RS, event.right));
        }
        None
    }

    fn screen_tooltip(&self, _host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let start = event.lines.len();
        let at = [event.at[0] - CT_X, event.at[1]];
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        if almacen::inside_rect(CT_RS_BTN, at) {
            let mut v = crate::rscfg::redstone_tip(g(CD_RS));
            v.push(format!("§8{}", tr!("rsh.controller_redstone_help")));
            event.lines.extend(v);
            return;
        }
        if almacen::inside_rect(CT_BAR, at) {
            let stored = g(CD_STORED_K).max(0) as u64 * 1000;
            let cap = g(CD_CAP_K).max(0) as u64 * 1000;
            let pct = if cap == 0 { 0 } else { stored * 100 / cap };
            event.lines.push(tr!("rsh.stored_of", almacen::thousands(stored), almacen::thousands(cap), pct));
            if d.len() > CD_RS_TICK && g(CD_RS_MODE) != 0 {
                event.lines.push(format!("§7{}", tr!("rsh.nm_usage_per_tick", g(CD_RS_TICK))));
            } else {
                event.lines.push(format!("§7{}", tr!("rsh.usage_s", g(CD_USE))));
            }
            event.lines.push(format!("§7{}", tr!("rsh.nm_devices", g(CD_DEVICES))));
            event.lines.push(match g(CD_POWER) {
                1 => tr!("rsh.network_active").to_string(),
                2 => tr!("rsh.more_than_one_controller").to_string(),
                _ => tr!("rsh.no_energy").to_string(),
            });
            if g(CD_JOBS) > 0 {
                event.lines.push(tr!("rsh.crafting_jobs", g(CD_JOBS)));
            }
            event.lines.push(format!("§8{}", tr!("rsh.controller_monitor_hint")));
        }
        crate::almacen::compact_tip(_host, &mut event.lines, start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(out: &str, n: u64, ins: &[(&str, u64)]) -> Recipe {
        Recipe { output: out.into(), out_count: n, inputs: ins.iter().map(|(k, c)| (k.to_string(), *c)).collect() }
    }

    fn stock(v: &[(&str, u64)]) -> HashMap<String, u64> {
        v.iter().map(|(k, n)| (k.to_string(), *n)).collect()
    }

    #[test]
    fn plans_direct_recipes() {
        // 4 planks from 1 log.
        let rs = vec![r("planks", 4, &[("log", 1)])];
        assert_eq!(plan("planks", 10, &stock(&[("log", 5)]), &rs, 0, 100), Ok(vec![(0, 3)]));
        assert_eq!(plan("planks", 1, &stock(&[("log", 5)]), &rs, 0, 100), Ok(vec![(0, 1)]));
        assert_eq!(plan("planks", 20, &stock(&[("log", 2)]), &rs, 0, 100), Err(PlanError::Missing(vec![("log".into(), 3)])));
        assert_eq!(plan("stick", 1, &stock(&[]), &rs, 0, 100), Err(PlanError::NoRecipe));
    }

    #[test]
    fn tries_every_pattern_of_the_requested_item() {
        // 2.0.0: two patterns make planks; only birch logs are stored, so the second is used.
        let rs = vec![r("planks", 4, &[("oak_log", 1)]), r("planks", 4, &[("birch_log", 1)])];
        assert_eq!(plan("planks", 4, &stock(&[("birch_log", 1)]), &rs, 0, 100), Ok(vec![(1, 1)]));
        // With neither, the first pattern names what is missing.
        assert_eq!(plan("planks", 4, &stock(&[]), &rs, 0, 100), Err(PlanError::Missing(vec![("oak_log".into(), 1)])));
        assert_eq!(preview("planks", 4, &stock(&[("birch_log", 1)]), &rs, 0, 100).state, 0);
    }

    #[test]
    fn plans_sub_recipes_only_with_depth() {
        let rs = vec![
            r("torch", 4, &[("coal", 1), ("stick", 1)]),
            r("stick", 4, &[("planks", 2)]),
            r("planks", 4, &[("log", 1)]),
        ];
        let s = stock(&[("coal", 10), ("log", 1)]);
        // Without depth the missing stick is reported.
        assert_eq!(plan("torch", 8, &s, &rs, 0, 100), Err(PlanError::Missing(vec![("stick".into(), 2)])));
        // With depth: planks, then sticks, then torches; ingredients first.
        assert_eq!(plan("torch", 8, &s, &rs, 8, 100), Ok(vec![(2, 1), (1, 1), (0, 2)]));
        // Depth 1 reaches sticks but not planks.
        assert_eq!(plan("torch", 8, &s, &rs, 1, 100), Err(PlanError::Missing(vec![("planks".into(), 2)])));
        // Stored sticks are used before crafting more.
        let s2 = stock(&[("coal", 10), ("stick", 1), ("log", 1)]);
        assert_eq!(plan("torch", 8, &s2, &rs, 8, 100), Ok(vec![(2, 1), (1, 1), (0, 2)]));
        let s3 = stock(&[("coal", 10), ("stick", 2)]);
        assert_eq!(plan("torch", 8, &s3, &rs, 8, 100), Ok(vec![(0, 2)]));
    }

    #[test]
    fn leftovers_and_limits() {
        // Two different parents share the 4 sticks one craft makes.
        let rs = vec![r("ladder", 3, &[("stick", 7)]), r("stick", 4, &[("planks", 2)])];
        assert_eq!(plan("ladder", 3, &stock(&[("planks", 4)]), &rs, 8, 100), Ok(vec![(1, 2), (0, 1)]));
        // A loop (a ⇄ b) never recurses forever.
        let lp = vec![r("a", 1, &[("b", 1)]), r("b", 1, &[("a", 1)])];
        assert_eq!(plan("a", 1, &stock(&[]), &lp, 8, 100), Err(PlanError::Missing(vec![("a".into(), 1)])));
        // Too many crafts.
        let big = vec![r("x", 1, &[("y", 1)])];
        assert_eq!(plan("x", 500, &stock(&[("y", 500)]), &big, 0, 100), Err(PlanError::TooBig));
    }
}
