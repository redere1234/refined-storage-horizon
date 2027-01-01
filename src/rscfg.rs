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
pub const K_PRIO: &str = "rs_prioridad";
pub const K_ACCESS: &str = "rs_acceso";
pub const K_VOID: &str = "rs_vaciar";
pub const K_SCHED: &str = "rs_reparto";
pub const K_TURN: &str = "rs_turno";
pub const K_DROP: &str = "rs_soltar";
pub const K_PICKUP: &str = "rs_recoger";
pub const K_DET_MODE: &str = "det_modo";
pub const K_DET_N: &str = "det_cantidad";
pub const K_TRANSFER: &str = "rs_transferencia";
/// 2.5.0: RS 2's separate insert and extract priorities of a storage. A storage saved before
/// 2.5.0 has only `K_PRIO`, which then counts for both.
pub const K_PRIO_INS: &str = "rs_prio_meter";
pub const K_PRIO_EXT: &str = "rs_prio_sacar";

fn read_opt(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(*v as i32),
        Some(Tag::Long(v)) => Some((*v).clamp(i32::MIN as i64, i32::MAX as i64) as i32),
        _ => None,
    }
}

/// The priority the network inserts by (highest first).
pub fn prio_insert(nbt: &Compound) -> i32 {
    read_opt(nbt, K_PRIO_INS).unwrap_or_else(|| read_int(nbt, K_PRIO))
}

/// The priority the network extracts by (highest first).
pub fn prio_extract(nbt: &Compound) -> i32 {
    read_opt(nbt, K_PRIO_EXT).unwrap_or_else(|| read_int(nbt, K_PRIO))
}

/// The settings the Tarjeta de configuración copies.
pub const CONFIG_FIELDS: [&str; 14] = [K_RS, K_PRIO, K_PRIO_INS, K_PRIO_EXT, K_ACCESS, K_VOID, K_SCHED, K_DROP, K_PICKUP, K_DET_MODE, K_DET_N, K_TRANSFER, "filtro_gen_modo", almacen::FILTER_EXACT_KEY];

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
/// 2.5.0: only the insert / only the extract priority (RS 2: CTRL + click / ALT + click).
pub const B_PRIO_INS_MINUS: i32 = 912;
pub const B_PRIO_INS_PLUS: i32 = 913;
pub const B_PRIO_EXT_MINUS: i32 = 914;
pub const B_PRIO_EXT_PLUS: i32 = 915;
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
    let (base, right) = if (B_RS + RIGHT..=B_PRIO_EXT_PLUS + RIGHT).contains(&id) { (id - RIGHT, true) } else { (id, false) };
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
            // RS 2: a plain click sets the insert and the extract priority together.
            let step = if right { 10 } else { 1 };
            let d = if base == B_PRIO_PLUS { step } else { -step };
            let v = (prio_insert(nbt) + d).clamp(-PRIO_MAX, PRIO_MAX);
            nbt.insert(K_PRIO.into(), Tag::Int(v));
            nbt.insert(K_PRIO_INS.into(), Tag::Int(v));
            nbt.insert(K_PRIO_EXT.into(), Tag::Int(v));
        }
        B_PRIO_INS_MINUS | B_PRIO_INS_PLUS | B_PRIO_EXT_MINUS | B_PRIO_EXT_PLUS => {
            let step = if right { 10 } else { 1 };
            let d = if base == B_PRIO_INS_PLUS || base == B_PRIO_EXT_PLUS { step } else { -step };
            let (ins, ext) = (prio_insert(nbt), prio_extract(nbt));
            let (ins, ext) = if base == B_PRIO_INS_MINUS || base == B_PRIO_INS_PLUS {
                ((ins + d).clamp(-PRIO_MAX, PRIO_MAX), ext)
            } else {
                (ins, (ext + d).clamp(-PRIO_MAX, PRIO_MAX))
            };
            nbt.insert(K_PRIO_INS.into(), Tag::Int(ins));
            nbt.insert(K_PRIO_EXT.into(), Tag::Int(ext));
            if ins == ext {
                nbt.insert(K_PRIO.into(), Tag::Int(ins));
            }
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
                Some(stack) => f.toggle(host, stack),
                None => f.clear(),
            }
            f.write(nbt);
            true
        }
        almacen::B_FILTER_EXACT => {
            almacen::toggle_exact(nbt);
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
    /// The insert priority (2.5.0: RS 2 keeps it apart from the extract one).
    pub prio: i32,
    pub prio_out: i32,
    pub access: i32,
    pub void: bool,
    pub filter: Filter,
    pub on: bool,
}

impl StoreCfg {
    pub fn read(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Self {
        let nbt = host.block_entity(level, pos).and_then(|e| e.data(host)).unwrap_or_default();
        StoreCfg {
            prio: prio_insert(&nbt),
            prio_out: prio_extract(&nbt),
            access: read_int(&nbt, K_ACCESS).clamp(crate::adaptadores::ACCESS_BOTH, crate::adaptadores::ACCESS_EXTRACT),
            void: read_int(&nbt, K_VOID) != 0,
            filter: Filter::read(&nbt),
            on: redstone_ok(host, level, pos, &nbt),
        }
    }
    #[cfg(test)]
    pub fn can_insert(&self, id: &str) -> bool {
        self.can_insert_key(id, None)
    }
    /// 2.3.1: with the stack's key, so an exact filter compares components.
    pub fn can_insert_key(&self, id: &str, key: Option<&str>) -> bool {
        self.on && self.access != 2 && self.filter.passes(id, key)
    }
    pub fn can_extract(&self) -> bool {
        self.on && self.access != 1
    }
    pub fn visible(&self) -> bool {
        self.on
    }
    /// With «vaciar excedente» and a white list, what of its items doesn't fit is destroyed.
    #[cfg(test)]
    pub fn voids(&self, id: &str) -> bool {
        self.voids_key(id, None)
    }
    pub fn voids_key(&self, id: &str, key: Option<&str>) -> bool {
        self.void && !self.filter.except && self.filter.listed(id, key)
    }
}

/// The sources with their settings, highest extract priority first (equal: the network's
/// order). Inserting re-sorts them by the insert priority.
pub fn ordered(host: &dyn Host, level: LevelRef, sources: &[Source]) -> Vec<(Source, StoreCfg)> {
    let mut v: Vec<(Source, StoreCfg)> = sources.iter().map(|s| (s.clone(), StoreCfg::read(host, level, s.pos))).collect();
    v.sort_by_key(|(_, c)| std::cmp::Reverse(c.prio_out));
    v
}

/// 2.5.0: which priority a click on the priority row changes: 0 both, 1 insert (CTRL), 2
/// extract (ALT), as RS 2.
pub fn prio_target(host: &dyn ClientHost) -> u8 {
    let down = |k: &str| host.is_key_down(k);
    if down("key.keyboard.left.control") || down("key.keyboard.right.control") {
        1
    } else if down("key.keyboard.left.alt") || down("key.keyboard.right.alt") {
        2
    } else {
        0
    }
}

/// The button of a click on the priority row's «−» / «+» for a target ([`prio_target`]).
#[allow(dead_code)] // 2.6.6: the storage screens use RS 3.5's Priority screen
pub fn prio_button(plus: bool, target: u8, right: bool) -> i32 {
    let id = match (target, plus) {
        (1, false) => B_PRIO_INS_MINUS,
        (1, true) => B_PRIO_INS_PLUS,
        (2, false) => B_PRIO_EXT_MINUS,
        (2, true) => B_PRIO_EXT_PLUS,
        (_, false) => B_PRIO_MINUS,
        (_, true) => B_PRIO_PLUS,
    };
    with_right(id, right)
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

/// 2.6.5: RS 3.5's side buttons (`AbstractBaseScreen.addSideButton`): 18 × 18, two pixels left
/// of the panel (x = −20), the first at y = 6 and each next one 20 lower. The screens that have
/// them are [`SIDE_X`] wider on the left so the buttons stay inside their own screen.
pub const SIDE_X: f32 = 24.0;
pub fn side(i: usize) -> [f32; 4] {
    [-20.0, 6.0 + 20.0 * i as f32, 18.0, 18.0]
}

/// RS 3.5's `textDark`.
pub const TEXT_DARK: u32 = 0xFF40_4040;

/// RS 3.5's title (`titleLabelX/Y` = 7, at most 162 wide).
pub fn title(draw: &mut dyn DrawContext, o: [f32; 2], s: &str) {
    almacen::text_fit(draw, s, [o[0] + 7.0, o[1] + 7.0], 162.0, TEXT_DARK, false);
}

/// RS 3.5's «Inventory» label (`inventoryLabelX` = 7).
pub fn inventory_label(draw: &mut dyn DrawContext, o: [f32; 2], y: f32) {
    draw.text(tr!("rsh.inventory"), [o[0] + 7.0, o[1] + y], TEXT_DARK, false);
}

/// RS 3.5's `ProgressBarWidget` (vertical): the container and the fill from the bottom.
pub fn progress_bar(draw: &mut dyn DrawContext, r: [f32; 4], frac: f32) {
    crate::autocraft::progress_container(draw, r);
    let h = ((r[3] - 2.0) * frac.clamp(0.0, 1.0)).floor();
    if h > 0.0 {
        let dst = [r[0] + 1.0, r[1] + r[3] - 1.0 - h, r[2] - 2.0, h];
        if !draw.sprite("refined_storage_horizon:gui/rs/progress_vertical", [0.0, (70.0 - h).max(0.0), 16.0, h.min(70.0)], dst, None) {
            draw.fill(dst, 0xFF1B_B4C8);
        }
    }
}

/// 2.6.5: sets a storage's priority as RS 3.5's Priority screen does: `target` 0 both, 1 the
/// insert one, 2 the extract one.
pub fn set_prio(nbt: &mut Compound, target: i32, v: i32) {
    let v = v.clamp(-PRIO_MAX, PRIO_MAX);
    let (ins, ext) = match target {
        1 => (v, prio_extract(nbt)),
        2 => (prio_insert(nbt), v),
        _ => (v, v),
    };
    nbt.insert(K_PRIO_INS.into(), Tag::Int(ins));
    nbt.insert(K_PRIO_EXT.into(), Tag::Int(ext));
    if ins == ext {
        nbt.insert(K_PRIO.into(), Tag::Int(ins));
    }
}

/// 2.6.5: the Detector's amount, typed in its screen.
pub fn set_det_amount(nbt: &mut Compound, v: i64) {
    let m = det_mode(nbt);
    nbt.insert(K_DET_MODE.into(), Tag::Int(m));
    nbt.insert(K_DET_N.into(), Tag::Long(v.clamp(0, DET_MAX)));
}

/// 2.6.5: RS 3.5's storage priority tooltip (`StoragePrioritySideButtonWidget`): the
/// insert / extract values, the one CTRL / ALT would change in yellow.
pub fn prio_side_tip(ins: i32, ext: i32, target: u8) -> Vec<String> {
    let mut v = vec![tr!("rsh.priority_title").to_string()];
    if ins == ext && target == 0 {
        v.push(format!("§7{}", tr!("rsh.prio_insert_extract", ins)));
    } else {
        v.push(format!("{}{}", if target == 1 { "§e" } else { "§7" }, tr!("rsh.prio_insert", ins)));
        v.push(format!("{}{}", if target == 2 { "§e" } else { "§7" }, tr!("rsh.prio_extract", ext)));
    }
    v.push(format!("§8{}", tr!("rsh.prio_storage_help")));
    v.push(format!("§8{}", tr!("rsh.prio_click_both")));
    v.push(format!("§8{}", tr!("rsh.prio_ctrl_insert")));
    v.push(format!("§8{}", tr!("rsh.prio_alt_extract")));
    v
}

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

/// 2.3.1: the exact / fuzzy side button of the ports: the «=» icon when exact, a «~» when
/// fuzzy.
pub const IC_EXACT: u8 = 19;
pub const IC_FUZZY: u8 = 255;

pub fn exact_button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], icon: u8) {
    if icon != IC_FUZZY {
        button(draw, o, r, icon);
        return;
    }
    let (x, y) = (o[0] + r[0], o[1] + r[1]);
    if !draw.sprite(SHEET, [0.0, 32.0, 18.0, 18.0], [x, y, 18.0, 18.0], None) {
        almacen::draw_side_button(draw, o, r, 14, false);
    }
    draw.text("~", [x + 6.0, y + 5.0], 0xFF20_2020, false);
}

/// A «−» value «+» row; returns nothing (the clicks use [`step_hit`]).
#[allow(dead_code)] // 2.6.6: the storage screens use RS 3.5's Priority screen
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
#[allow(dead_code)] // 2.6.6: the storage screens use RS 3.5's Priority screen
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

/// 2.3.1: the exact / fuzzy line of a filter mode tooltip.
pub fn exact_line(exact: bool) -> String {
    format!("§7{}", if exact { tr!("rsh.filter_exact_components_must_match") } else { tr!("rsh.filter_fuzzy_components_ignored") })
}

/// 2.3.1: the filter mode tooltip with its exact / fuzzy line. `packed` is the menu value:
/// bit 0 black list, bit 1 exact.
pub fn filter_mode_tip_packed(packed: i32) -> Vec<String> {
    let mut v = filter_mode_tip(packed & 1 != 0);
    v.push(exact_line(packed & 2 != 0));
    v.push(tr!("rsh.right_click_exact_fuzzy").into());
    v
}

/// The filter mode as one menu value (bit 0 black list, bit 1 exact).
pub fn filter_mode_packed(nbt: &Compound) -> i32 {
    (read_int(nbt, "filtro_gen_modo") != 0) as i32 | ((read_int(nbt, almacen::FILTER_EXACT_KEY) != 0) as i32) << 1
}

/// 2.3.1: a small mark on the filter mode button while the filter is exact.
pub fn exact_mark(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], packed: i32) {
    if packed & 2 != 0 {
        draw.text("=", [o[0] + r[0] + r[2] - 6.0, o[1] + r[1] + r[3] - 8.0], 0xFFFF_FF55, true);
    }
}

/// 2.5.0: RS 2's storage priority tooltip: insert and extract apart, CTRL / ALT to change one.
pub fn storage_prio_tip(ins: i32, ext: i32) -> Vec<String> {
    let mut v = vec![tr!("rsh.insert_extract_priority").into()];
    if ins == ext {
        v.push(format!("§7{}", tr!("rsh.prio_insert_extract", ins)));
    } else {
        v.push(format!("§7{}", tr!("rsh.prio_insert", ins)));
        v.push(format!("§7{}", tr!("rsh.prio_extract", ext)));
    }
    v.push(tr!("rsh.the_network_inserts_into_and_extracts_fr").into());
    v.push(tr!("rsh.the_highest_priority_first").into());
    v.push(format!("§8{}", tr!("rsh.prio_click_both")));
    v.push(format!("§8{}", tr!("rsh.prio_ctrl_insert")));
    v.push(format!("§8{}", tr!("rsh.prio_alt_extract")));
    v
}

#[allow(dead_code)] // single-priority tooltip, superseded by storage_prio_tip
pub fn prio_tip(p: i32) -> Vec<String> {
    vec![
        tr!("rsh.priority", p),
        tr!("rsh.the_network_inserts_into_and_extracts_fr").into(),
        tr!("rsh.the_highest_priority_first").into(),
        tr!("rsh.1_right_click_10").into(),
    ]
}

// ------------------------------------------------------- storage screens (Drive, blocks)

/// The storage settings as menu data: redstone, access, void, priority, black list, off.
pub fn store_data(host: &dyn Host, level: LevelRef, pos: [i32; 3], nbt: &Compound) -> [i32; 7] {
    [
        read_int(nbt, K_RS).clamp(0, 2),
        read_int(nbt, K_ACCESS).clamp(0, 2),
        read_int(nbt, K_VOID).clamp(0, 1),
        prio_insert(nbt),
        filter_mode_packed(nbt),
        (!redstone_ok(host, level, pos, nbt)) as i32,
        // 2.5.0: the extract priority (RS 2 keeps it apart).
        prio_extract(nbt),
    ]
}

/// The priority row's label: one number, or «insert / extract» when they differ.
#[allow(dead_code)] // 2.6.6: the storage screens use RS 3.5's Priority screen
pub fn prio_label(ins: i32, ext: i32) -> String {
    if ins == ext { ins.to_string() } else { format!("{ins}/{ext}") }
}

/// The filter row (RS 3.5's nine filter slots at the top of the Drive and the storage blocks).
const ST_FILTER: [f32; 4] = [7.0, 19.0, 162.0, 18.0];
/// 2.6.6: the side button that opens RS 3.5's Priority screen (it has no menu button).
pub const SIDE_PRIO: i32 = -1;

fn g(data: &[i32], i: usize) -> i32 {
    data.get(i).copied().unwrap_or(0)
}

/// The extract priority in a storage screen's data (an older server: the insert one).
fn ext_or(data: &[i32], b: usize) -> i32 {
    data.get(b + 6).copied().unwrap_or_else(|| g(data, b + 3))
}

/// 2.6.6: RS 3.5's side buttons of the Disk Drive and the storage blocks
/// (`AbstractStorageScreen`), top to bottom: redstone mode, filter mode, fuzzy mode, access mode,
/// priority and void excess. (button id, icon).
pub fn store_sides(data: &[i32], b: usize) -> [(i32, u8); 6] {
    let mode = g(data, b + 4);
    [
        (B_RS, IC_RS[g(data, b).clamp(0, 2) as usize]),
        (almacen::B_FILTER_MODE, IC_FILTER[(mode & 1) as usize]),
        (almacen::B_FILTER_EXACT, if mode & 2 != 0 { IC_EXACT } else { IC_FUZZY }),
        (B_ACCESS, IC_ACCESS[g(data, b + 1).clamp(0, 2) as usize]),
        (SIDE_PRIO, IC_PRIO),
        (B_VOID, IC_VOID[g(data, b + 2).clamp(0, 1) as usize]),
    ]
}

/// The filter row's items and the side buttons. `o` is the panel's corner (the buttons are
/// left of it).
pub fn store_draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, o: [f32; 2], data: &[i32], b: usize) {
    let filter = almacen::client_touch();
    for (k, id) in filter.iter().take(9).enumerate() {
        if let Some(key) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) {
            draw.item(key, [o[0] + 8.0 + 18.0 * k as f32, o[1] + 20.0], 16.0);
        }
    }
    for (i, (_, icon)) in store_sides(data, b).iter().enumerate() {
        exact_button(draw, o, side(i), *icon);
    }
}

/// A click at `at` (from the panel's corner). The priority button opens RS 3.5's Priority screen
/// over `menu` (CTRL: the insert priority only, ALT: the extract one) and sends nothing.
pub fn store_click(data: &[i32], b: usize, at: [f32; 2], right: bool, target: u8, menu: &str) -> Option<i32> {
    if almacen::inside_rect(ST_FILTER, at) {
        return Some(almacen::B_FILTER);
    }
    for (i, (id, _)) in store_sides(data, b).iter().enumerate() {
        if !almacen::inside_rect(side(i), at) {
            continue;
        }
        return match *id {
            SIDE_PRIO => {
                let v = if target == 2 { ext_or(data, b) } else { g(data, b + 3) };
                crate::rsui::open_priority(menu, target, v);
                None
            }
            almacen::B_FILTER_MODE | almacen::B_FILTER_EXACT => Some(*id),
            id => Some(with_right(id, right)),
        };
    }
    None
}

/// The tooltip at `at` (from the panel's corner); `target` is what CTRL / ALT would change.
pub fn store_tooltip(data: &[i32], b: usize, at: [f32; 2], target: u8) -> Vec<String> {
    if almacen::inside_rect(ST_FILTER, at) {
        let mut v: Vec<String> = vec![tr!("rsh.filter_up_to_9").into()];
        v.extend(almacen::client_filter().iter().map(|f| format!("§7· {f}")));
        v.push(tr!("rsh.what_can_go_in_here_empty_everything").into());
        v.push(tr!("rsh.click_with_an_item_add_remove_empty_clea").into());
        return v;
    }
    for (i, (id, _)) in store_sides(data, b).iter().enumerate() {
        if !almacen::inside_rect(side(i), at) {
            continue;
        }
        return match *id {
            B_RS => {
                let mut v = redstone_tip(g(data, b));
                if g(data, b + 5) != 0 {
                    v.push(format!("§c{}", tr!("rsh.off_right_now_the_network_doesn_t_use_it")));
                }
                v
            }
            almacen::B_FILTER_MODE => filter_mode_tip(g(data, b + 4) & 1 != 0),
            almacen::B_FILTER_EXACT => vec![tr!("rsh.filter_components").into(), exact_line(g(data, b + 4) & 2 != 0)],
            B_ACCESS => access_tip(g(data, b + 1)),
            SIDE_PRIO => prio_side_tip(g(data, b + 3), ext_or(data, b), target),
            B_VOID => void_tip(g(data, b + 2) != 0),
            _ => Vec::new(),
        };
    }
    Vec::new()
}
