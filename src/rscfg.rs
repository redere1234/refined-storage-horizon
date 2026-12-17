//! 1.43.0: Refined Storage 2's side buttons and the settings behind them.
//!
//! - **Modo redstone** (ignorar / con señal / sin señal) on the ports, the Drive, the storage
//!   blocks and the Interfaz de discos: off, the block does nothing (a storage is then out of
//!   the network).
//! - **Almacenamiento** (Drive, bloques de almacén, Almacenamiento externo): prioridad, modo de
//!   acceso (meter y sacar / solo meter / solo sacar), filtro con lista blanca o negra y
//!   «vaciar excedente» (with a white list, what doesn't fit of its items is destroyed).
//! - **Exportador**: modo de reparto (por defecto / por turnos / aleatorio).
//! - **Constructor**: soltar ítems; **Destructor**: recoger ítems.
//! - **Detector**: cantidad exacta and the modes debajo / igual / encima.
//! - **Interfaz de discos**: modo de transferencia (a la red / desde la red).
//!
//! Icons: RS 2's own side button sprites (MIT), in `textures/gui/rs/botones_rs2.png`.

use mod_api::*;

use crate::almacen::{self, Filter, Key, Source, read_int, with};

pub const SHEET: &str = "refined_storage_horizon:gui/rs/botones_rs2";
pub const IC_RS: [u8; 3] = [0, 1, 2];
pub const IC_ACCESS: [u8; 3] = [3, 4, 5];
pub const IC_VOID: [u8; 2] = [6, 7];
pub const IC_FILTER: [u8; 2] = [8, 9];
pub const IC_PRIO: u8 = 10;
pub const IC_SCHED: [u8; 3] = [11, 12, 13];
pub const IC_DROP: [u8; 2] = [14, 15];
pub const IC_PICKUP: [u8; 2] = [16, 17];
pub const IC_DET: [u8; 3] = [18, 19, 20];
pub const IC_TRANSFER: [u8; 2] = [21, 22];

pub const K_RS: &str = "rs_redstone";
/// Legacy shared priority, kept for old worlds and old configuration cards.
pub const K_PRIO: &str = "rs_prioridad";
pub const K_PRIO_INSERT: &str = "rs_prioridad_insercion";
pub const K_PRIO_EXTRACT: &str = "rs_prioridad_extraccion";
pub const K_ACCESS: &str = "rs_acceso";
pub const K_VOID: &str = "rs_vaciar";
pub const K_SCHED: &str = "rs_reparto";
pub const K_TURN: &str = "rs_turno";
pub const K_DROP: &str = "rs_soltar";
pub const K_PICKUP: &str = "rs_recoger";
pub const K_DET_MODE: &str = "det_modo";
pub const K_DET_N: &str = "det_cantidad";
pub const K_TRANSFER: &str = "rs_transferencia";

/// The settings the Tarjeta de configuración copies.
pub const CONFIG_FIELDS: [&str; 13] = [K_RS, K_PRIO, K_PRIO_INSERT, K_PRIO_EXTRACT, K_ACCESS, K_VOID, K_SCHED, K_DROP, K_PICKUP, K_DET_MODE, K_DET_N, K_TRANSFER, "filtro_gen_modo"];

// Buttons. A right click sends the id + RIGHT (backwards, or the big step).
pub const B_RS: i32 = 900;
pub const B_ACCESS: i32 = 901;
pub const B_VOID: i32 = 902;
pub const B_PRIO_MINUS: i32 = 903;
pub const B_PRIO_PLUS: i32 = 904;
pub const B_SCHED: i32 = 905;
pub const B_DROP: i32 = 906;
pub const B_PICKUP: i32 = 907;
pub const B_DET_MODE: i32 = 908;
pub const B_TRANSFER: i32 = 909;
pub const B_DET_MINUS: i32 = 910;
pub const B_DET_PLUS: i32 = 911;
pub const B_PRIO_INSERT_MINUS: i32 = 912;
pub const B_PRIO_INSERT_PLUS: i32 = 913;
pub const B_PRIO_EXTRACT_MINUS: i32 = 914;
pub const B_PRIO_EXTRACT_PLUS: i32 = 915;
pub const RIGHT: i32 = 50;

pub const PRIO_MAX: i32 = 9999;
pub const DET_MAX: i64 = (1 << 30) - 1;

pub const DET_UNDER: i32 = 0;
pub const DET_EQUAL: i32 = 1;
pub const DET_ABOVE: i32 = 2;

fn cycle(nbt: &mut Compound, key: &str, n: i32, back: bool) {
    let now = read_int(nbt, key).rem_euclid(n);
    let next = if back { (now + n - 1) % n } else { (now + 1) % n };
    nbt.insert(key.into(), Tag::Int(next));
}

pub fn insert_priority(nbt: &Compound) -> i32 {
    match nbt.get(&K_PRIO_INSERT.into()) {
        Some(_) => read_int(nbt, K_PRIO_INSERT),
        None => read_int(nbt, K_PRIO),
    }
}

pub fn extract_priority(nbt: &Compound) -> i32 {
    match nbt.get(&K_PRIO_EXTRACT.into()) {
        Some(_) => read_int(nbt, K_PRIO_EXTRACT),
        None => read_int(nbt, K_PRIO),
    }
}

/// Makes a captured pre-split configuration card explicit when it is pasted into a world that
/// already has independent priority fields.
pub fn migrate_priority_fields(nbt: &mut Compound) {
    if nbt.get(&K_PRIO.into()).is_none() {
        return;
    }
    let legacy = read_int(nbt, K_PRIO);
    if nbt.get(&K_PRIO_INSERT.into()).is_none() {
        nbt.insert(K_PRIO_INSERT.into(), Tag::Int(legacy));
    }
    if nbt.get(&K_PRIO_EXTRACT.into()).is_none() {
        nbt.insert(K_PRIO_EXTRACT.into(), Tag::Int(legacy));
    }
}

fn change_priority(nbt: &mut Compound, key: &str, delta: i32) {
    // Freeze the shared legacy value into both independent fields before the first edit.
    let old_insert = insert_priority(nbt);
    let old_extract = extract_priority(nbt);
    nbt.insert(K_PRIO_INSERT.into(), Tag::Int(old_insert));
    nbt.insert(K_PRIO_EXTRACT.into(), Tag::Int(old_extract));
    let current = if key == K_PRIO_INSERT { old_insert } else { old_extract };
    let value = current.saturating_add(delta).clamp(-PRIO_MAX, PRIO_MAX);
    nbt.insert(key.into(), Tag::Int(value));
    // Old Horizon versions and external integrations still read this key as a shared priority.
    if key == K_PRIO_INSERT {
        nbt.insert(K_PRIO.into(), Tag::Int(value));
    }
}

/// The Detector's amount (1.43.0: exact; before, a step of a fixed list).
pub fn det_amount(nbt: &Compound) -> i64 {
    match nbt.get(&K_DET_N.into()) {
        Some(Tag::Long(v)) => (*v).clamp(0, DET_MAX),
        Some(Tag::Int(v)) => (*v as i64).clamp(0, DET_MAX),
        _ => crate::red::detector_amount(read_int(nbt, "det_paso")) as i64,
    }
}

/// The Detector's mode; a Detector of before 1.43.0 keeps what it did (list mode «menos» =
/// debajo, else encima).
pub fn det_mode(nbt: &Compound) -> i32 {
    match nbt.get(&K_DET_MODE.into()) {
        Some(Tag::Int(v)) => (*v).clamp(0, 2),
        _ => {
            if read_int(nbt, "filtro_gen_modo") != 0 {
                DET_UNDER
            } else {
                DET_ABOVE
            }
        }
    }
}

pub fn det_on(count: u64, amount: i64, mode: i32) -> bool {
    let c = count as i64;
    match mode {
        DET_UNDER => c < amount,
        DET_EQUAL => c == amount,
        _ => c > amount,
    }
}

/// Handles the buttons of this module. Whether it was one of them.
pub fn handle(id: i32, nbt: &mut Compound) -> bool {
    let (base, right) = if (B_RS + RIGHT..=B_PRIO_EXTRACT_PLUS + RIGHT).contains(&id) { (id - RIGHT, true) } else { (id, false) };
    match base {
        B_RS => cycle(nbt, K_RS, 3, right),
        B_ACCESS => cycle(nbt, K_ACCESS, 3, right),
        B_VOID => cycle(nbt, K_VOID, 2, right),
        B_SCHED => cycle(nbt, K_SCHED, 3, right),
        B_DROP => cycle(nbt, K_DROP, 2, right),
        B_PICKUP => cycle(nbt, K_PICKUP, 2, right),
        B_TRANSFER => cycle(nbt, K_TRANSFER, 2, right),
        B_DET_MODE => {
            let m = det_mode(nbt);
            let next = if right { (m + 2) % 3 } else { (m + 1) % 3 };
            nbt.insert(K_DET_MODE.into(), Tag::Int(next));
        }
        B_PRIO_MINUS | B_PRIO_PLUS => {
            let step = if right { 10 } else { 1 };
            let d = if base == B_PRIO_PLUS { step } else { -step };
            change_priority(nbt, K_PRIO_INSERT, d);
            change_priority(nbt, K_PRIO_EXTRACT, d);
        }
        B_PRIO_INSERT_MINUS | B_PRIO_INSERT_PLUS => {
            let step = if right { 10 } else { 1 };
            change_priority(nbt, K_PRIO_INSERT, if base == B_PRIO_INSERT_PLUS { step } else { -step });
        }
        B_PRIO_EXTRACT_MINUS | B_PRIO_EXTRACT_PLUS => {
            let step = if right { 10 } else { 1 };
            change_priority(nbt, K_PRIO_EXTRACT, if base == B_PRIO_EXTRACT_PLUS { step } else { -step });
        }
        B_DET_MINUS | B_DET_PLUS => {
            let step = if right { 64 } else { 1 };
            let d = if base == B_DET_PLUS { step } else { -step };
            let v = (det_amount(nbt) + d).clamp(0, DET_MAX);
            // Fixes the mode too, so an old Detector stops reading its list mode.
            let m = det_mode(nbt);
            nbt.insert(K_DET_MODE.into(), Tag::Int(m));
            nbt.insert(K_DET_N.into(), Tag::Long(v));
        }
        _ => return false,
    }
    true
}

/// The filter buttons every screen with a filter row shares (as the ports): a carried item
/// adds or removes itself, an empty hand clears the list; the mode switches white / black.
pub fn handle_filter(host: &dyn Host, id: i32, nbt: &mut Compound, carried: Option<&ItemStack>) -> bool {
    match id {
        almacen::B_FILTER => {
            let mut f = Filter::read(nbt);
            match carried.filter(|s| s.count() > 0) {
                Some(stack) => almacen::toggle_filter(&mut f.ids, &stack.item().id(host)),
                None => f.ids.clear(),
            }
            if f.ids.is_empty() {
                nbt.remove(&crate::FILTER_KEY.into());
            } else {
                nbt.insert(crate::FILTER_KEY.into(), Tag::String(f.ids.join("|").as_str().into()));
            }
            true
        }
        almacen::B_FILTER_MODE => {
            let now = read_int(nbt, "filtro_gen_modo");
            nbt.insert("filtro_gen_modo".into(), Tag::Int(if now != 0 { 0 } else { 1 }));
            true
        }
        _ => false,
    }
}

/// Whether the redstone mode lets the block at `pos` work.
pub fn redstone_ok(host: &dyn Host, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> bool {
    match read_int(nbt, K_RS) {
        1 => level.has_neighbor_signal(host, pos),
        2 => !level.has_neighbor_signal(host, pos),
        _ => true,
    }
}

/// A storage's settings, as the network reads them.
#[derive(Clone, Default)]
pub struct StoreCfg {
    /// Legacy alias for insert priority, retained for existing call sites and saves.
    pub prio: i32,
    pub insert_prio: i32,
    pub extract_prio: i32,
    pub access: i32,
    pub void: bool,
    pub filter: Filter,
    pub on: bool,
}

impl StoreCfg {
    pub fn read(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Self {
        let nbt = host.block_entity(level, pos).and_then(|e| e.data(host)).unwrap_or_default();
        let insert_prio = insert_priority(&nbt);
        let extract_prio = extract_priority(&nbt);
        StoreCfg {
            prio: insert_prio,
            insert_prio,
            extract_prio,
            access: read_int(&nbt, K_ACCESS).clamp(0, 2),
            void: read_int(&nbt, K_VOID) != 0,
            filter: Filter::read(&nbt),
            on: redstone_ok(host, level, pos, &nbt),
        }
    }
    fn passes(&self, id: &str) -> bool {
        self.filter.ids.is_empty() || self.filter.ids.iter().any(|f| f == id) != self.filter.except
    }
    pub fn can_insert(&self, id: &str) -> bool {
        self.on && self.access != 2 && self.passes(id)
    }
    pub fn can_extract(&self) -> bool {
        self.on && self.access != 1
    }
    pub fn visible(&self) -> bool {
        self.on
    }
    /// With «vaciar excedente» and a white list, what of its items doesn't fit is destroyed.
    pub fn voids(&self, id: &str) -> bool {
        self.void && !self.filter.except && self.filter.ids.iter().any(|f| f == id)
    }
}

/// The sources with their extraction priority, highest first (equal: network order).
pub fn ordered(host: &dyn Host, level: LevelRef, sources: &[Source]) -> Vec<(Source, StoreCfg)> {
    let mut v: Vec<(Source, StoreCfg)> = sources.iter().map(|s| (s.clone(), StoreCfg::read(host, level, s.pos))).collect();
    v.sort_by_key(|(_, c)| std::cmp::Reverse(c.extract_prio));
    v
}

/// The sources with their insertion priority, highest first. On a tie, disks precede external
/// inventories, matching the existing Horizon ordering.
pub fn ordered_for_insert(host: &dyn Host, level: LevelRef, sources: &[Source]) -> Vec<(Source, StoreCfg)> {
    let mut v: Vec<(Source, StoreCfg)> = sources.iter().map(|s| (s.clone(), StoreCfg::read(host, level, s.pos))).collect();
    v.sort_by_key(|(s, c)| (std::cmp::Reverse(c.insert_prio), crate::rsextra::is_external(s)));
    v
}

/// The filter list of a screen with a filter row, for the open menu (as the ports).
pub fn publish_filter(key: &Key, nbt: &Compound, power: bool, time: i64) {
    let watched = with(&almacen::VIEWERS, |v| v.get(key).is_some_and(|&t| time - t <= 40 && time >= t));
    if watched {
        let ids = Filter::read(nbt).ids;
        with(&almacen::LISTINGS, |l| {
            l.insert(key.clone(), almacen::Listing { power, filter: ids, ..Default::default() });
        });
    }
}

/// Remembers which block the player opens (the filter list and the shared panel request).
pub fn remember_open(player: u128, dim: String, pos: [i32; 3]) {
    with(&almacen::OPEN, |m| {
        m.insert(player, (dim, pos));
    });
}

// ------------------------------------------------------------------------- drawing

/// An RS 2 side button (18 × 18) with its icon.
pub fn button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], icon: u8) {
    let (x, y) = (o[0] + r[0], o[1] + r[1]);
    if draw.sprite(SHEET, [0.0, 32.0, 18.0, 18.0], [x, y, 18.0, 18.0], None) {
        let src = [(icon % 16) as f32 * 16.0, (icon / 16) as f32 * 16.0, 16.0, 16.0];
        draw.sprite(SHEET, src, [x + 1.0, y + 1.0, 16.0, 16.0], None);
    } else {
        almacen::draw_side_button(draw, o, r, 14, false);
    }
}

/// A «−» value «+» row; returns nothing (the clicks use [`step_hit`]).
pub fn stepper(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], label: &str) {
    let minus = [r[0], r[1], 12.0, r[3]];
    let plus = [r[0] + r[2] - 12.0, r[1], 12.0, r[3]];
    for (b, t) in [(minus, "-"), (plus, "+")] {
        almacen::draw_inset(draw, [o[0] + b[0], o[1] + b[1], b[2], b[3]], 0xFFA8_A8A8);
        let w = draw.text_width(t);
        draw.text(t, [o[0] + b[0] + (b[2] - w) / 2.0, o[1] + b[1] + (b[3] - 8.0) / 2.0], 0xFF20_2020, false);
    }
    let field = [r[0] + 14.0, r[1], r[2] - 28.0, r[3]];
    draw.fill([o[0] + field[0], o[1] + field[1], field[2], field[3]], 0xFF8B_8B8B);
    draw.fill([o[0] + field[0] + 1.0, o[1] + field[1] + 1.0, field[2] - 2.0, field[3] - 2.0], 0xFF00_0000);
    let t = almacen::fit_text(draw, label, field[2] - 4.0);
    let w = draw.text_width(&t);
    draw.text(&t, [o[0] + field[0] + (field[2] - w) / 2.0, o[1] + field[1] + (field[3] - 8.0) / 2.0], 0xFFFF_FFFF, false);
}

/// −1 on the «−», +1 on the «+», 0 elsewhere in `r`, None outside.
pub fn step_hit(r: [f32; 4], at: [f32; 2]) -> Option<i32> {
    if !almacen::inside_rect(r, at) {
        return None;
    }
    if at[0] < r[0] + 12.0 {
        Some(-1)
    } else if at[0] >= r[0] + r[2] - 12.0 {
        Some(1)
    } else {
        Some(0)
    }
}

pub fn with_right(id: i32, right: bool) -> i32 {
    if right { id + RIGHT } else { id }
}

// ------------------------------------------------------------------------ tooltips

pub fn redstone_tip(mode: i32) -> Vec<String> {
    vec![
        tr!("rsh.redstone_mode").into(),
        format!(
            "§7{}",
            match mode {
                1 => tr!("rsh.works_only_with_a_signal"),
                2 => tr!("rsh.works_only_without_a_signal"),
                _ => tr!("rsh.ignores_redstone"),
            }
        ),
        tr!("rsh.click_change_right_click_back").into(),
    ]
}

pub fn access_tip(mode: i32) -> Vec<String> {
    vec![
        tr!("rsh.access_mode").into(),
        format!(
            "§7{}",
            match mode {
                1 => tr!("rsh.insert_only"),
                2 => tr!("rsh.extract_only"),
                _ => tr!("rsh.insert_and_extract"),
            }
        ),
    ]
}

pub fn void_tip(on: bool) -> Vec<String> {
    vec![
        tr!("rsh.void_excess").into(),
        format!("§7{}", if on { tr!("rsh.yes_3") } else { tr!("rsh.no_3") }),
        tr!("rsh.with_a_whitelist_what_doesn_t_fit_of_its").into(),
        tr!("rsh.items_is_destroyed").into(),
    ]
}

pub fn filter_mode_tip(black: bool) -> Vec<String> {
    vec![
        tr!("rsh.filter_mode").into(),
        format!("§7{}", if black { tr!("rsh.block_all_but_the_list") } else { tr!("rsh.allow_only_the_list") }),
    ]
}

pub fn prio_tip(p: i32) -> Vec<String> {
    store_prio_tip(p, true)
}

pub fn store_prio_tip(p: i32, insertion: bool) -> Vec<String> {
    vec![
        tr!("rsh.priority", p),
        if insertion { tr!("rsh.network_inserts_by_this_priority").into() } else { tr!("rsh.network_extracts_by_this_priority").into() },
        tr!("rsh.the_highest_priority_first").into(),
        tr!("rsh.1_right_click_10").into(),
    ]
}

// ------------------------------------------------------- storage screens (Drive, blocks)

/// Storage settings as menu data: redstone, access, void, insert priority, blacklist, off,
/// extract priority. The legacy shared priority remains the fallback for existing worlds.
pub fn store_data(host: &dyn Host, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> [i32; 7] {
    [
        read_int(nbt, K_RS).clamp(0, 2),
        read_int(nbt, K_ACCESS).clamp(0, 2),
        read_int(nbt, K_VOID).clamp(0, 1),
        insert_priority(nbt),
        (read_int(nbt, "filtro_gen_modo") != 0) as i32,
        (!redstone_ok(host, level, pos, nbt)) as i32,
        extract_priority(nbt),
    ]
}

const ST_FILTER: [f32; 4] = [7.0, 19.0, 162.0, 18.0];
const ST_RS: [f32; 4] = [8.0, 53.0, 18.0, 18.0];
const ST_ACCESS: [f32; 4] = [30.0, 53.0, 18.0, 18.0];
const ST_MODE: [f32; 4] = [8.0, 75.0, 18.0, 18.0];
const ST_VOID: [f32; 4] = [30.0, 75.0, 18.0, 18.0];
const ST_PRIO_INSERT: [f32; 4] = [6.0, 97.0, 80.0, 13.0];
const ST_PRIO_EXTRACT: [f32; 4] = [90.0, 97.0, 80.0, 13.0];

fn g(data: &[i32], i: usize) -> i32 {
    data.get(i).copied().unwrap_or(0)
}

/// The filter row's items, storage controls, and separate insertion/extraction priorities.
pub fn store_draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, o: [f32; 2], data: &[i32], b: usize) {
    let filter = almacen::client_touch();
    for (k, id) in filter.iter().take(9).enumerate() {
        if let Some(key) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) {
            draw.item(key, [o[0] + 8.0 + 18.0 * k as f32, o[1] + 20.0], 16.0);
        }
    }
    button(draw, o, ST_RS, IC_RS[g(data, b).clamp(0, 2) as usize]);
    button(draw, o, ST_ACCESS, IC_ACCESS[g(data, b + 1).clamp(0, 2) as usize]);
    button(draw, o, ST_MODE, IC_FILTER[g(data, b + 4).clamp(0, 1) as usize]);
    button(draw, o, ST_VOID, IC_VOID[g(data, b + 2).clamp(0, 1) as usize]);
    stepper(draw, o, ST_PRIO_INSERT, &tr!("rsh.insert_priority_short", g(data, b + 3)));
    stepper(draw, o, ST_PRIO_EXTRACT, &tr!("rsh.extract_priority_short", g(data, b + 6)));
    if g(data, b + 5) != 0 {
        draw.text(tr!("rsh.off_2"), [o[0] + 8.0, o[1] + 114.0], 0xFFC0_3030, false);
    }
}

pub fn store_click(data: &[i32], b: usize, at: [f32; 2], right: bool) -> Option<i32> {
    let _ = (data, b);
    if almacen::inside_rect(ST_FILTER, at) {
        return Some(almacen::B_FILTER);
    }
    for (r, id) in [(ST_RS, B_RS), (ST_ACCESS, B_ACCESS), (ST_VOID, B_VOID)] {
        if almacen::inside_rect(r, at) {
            return Some(with_right(id, right));
        }
    }
    if almacen::inside_rect(ST_MODE, at) {
        return Some(almacen::B_FILTER_MODE);
    }
    match step_hit(ST_PRIO_INSERT, at) {
        Some(-1) => Some(with_right(B_PRIO_INSERT_MINUS, right)),
        Some(1) => Some(with_right(B_PRIO_INSERT_PLUS, right)),
        _ => match step_hit(ST_PRIO_EXTRACT, at) {
            Some(-1) => Some(with_right(B_PRIO_EXTRACT_MINUS, right)),
            Some(1) => Some(with_right(B_PRIO_EXTRACT_PLUS, right)),
            _ => None,
        },
    }
}

pub fn store_tooltip(data: &[i32], b: usize, at: [f32; 2]) -> Vec<String> {
    if almacen::inside_rect(ST_FILTER, at) {
        let mut v: Vec<String> = vec![tr!("rsh.filter_up_to_9").into()];
        v.extend(almacen::client_filter().iter().map(|f| format!("§7· {f}")));
        v.push(tr!("rsh.what_can_go_in_here_empty_everything").into());
        v.push(tr!("rsh.click_with_an_item_add_remove_empty_clea").into());
        return v;
    }
    if almacen::inside_rect(ST_RS, at) {
        let mut v = redstone_tip(g(data, b));
        if g(data, b + 5) != 0 {
            v.push(tr!("rsh.off_right_now_the_network_doesn_t_use_it").into());
        }
        return v;
    }
    if almacen::inside_rect(ST_ACCESS, at) {
        return access_tip(g(data, b + 1));
    }
    if almacen::inside_rect(ST_VOID, at) {
        return void_tip(g(data, b + 2) != 0);
    }
    if almacen::inside_rect(ST_MODE, at) {
        return filter_mode_tip(g(data, b + 4) != 0);
    }
    if almacen::inside_rect(ST_PRIO_INSERT, at) {
        return store_prio_tip(g(data, b + 3), true);
    }
    if almacen::inside_rect(ST_PRIO_EXTRACT, at) {
        return store_prio_tip(g(data, b + 6), false);
    }
    Vec::new()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_priority_migrates_to_independent_values() {
        let mut nbt = Compound::new();
        nbt.insert(K_PRIO.into(), Tag::Int(12));
        assert_eq!(insert_priority(&nbt), 12);
        assert_eq!(extract_priority(&nbt), 12);

        change_priority(&mut nbt, K_PRIO_INSERT, -1);
        assert_eq!(insert_priority(&nbt), 11);
        assert_eq!(extract_priority(&nbt), 12);

        change_priority(&mut nbt, K_PRIO_EXTRACT, 3);
        assert_eq!(insert_priority(&nbt), 11);
        assert_eq!(extract_priority(&nbt), 15);
    }

    #[test]
    fn old_configuration_cards_copy_the_shared_priority_to_both_fields() {
        let mut config = Compound::new();
        config.insert(K_PRIO.into(), Tag::Int(-8));
        migrate_priority_fields(&mut config);
        assert_eq!(insert_priority(&config), -8);
        assert_eq!(extract_priority(&config), -8);
    }
}
