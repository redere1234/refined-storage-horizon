//! 1.27.0: bloques de Refined Storage 2 que faltaban (Emisor/Receptor de red, Gestor de
//! seguridad, Interfaz de discos, Gestor de autofabricación, Monitor de almacenamiento, Controlador
//! creativo). Base: ids y enlaces inalámbricos Emisor -> Receptor (con Tarjeta de red).
//! Pendiente: comportamiento de cada pantalla (ver README_1.27.0.md).

use std::collections::HashMap;
use std::sync::Mutex;

pub const CREATIVE_CONTROLLER: &str = "refined_storage_horizon:controlador_creativo";
pub const SECURITY_MANAGER: &str = "refined_storage_horizon:gestor_seguridad";
pub const EMITTER: &str = "refined_storage_horizon:emisor_red";
pub const RECEIVER: &str = "refined_storage_horizon:receptor_red";
pub const DISK_INTERFACE: &str = "refined_storage_horizon:interfaz_discos";
pub const AUTOCRAFTER_MANAGER: &str = "refined_storage_horizon:gestor_autocrafteo";
pub const STORAGE_MONITOR: &str = "refined_storage_horizon:monitor_almacen";
pub const PATTERN_GRID: &str = "refined_storage_horizon:panel_patrones";
pub const PORTABLE_GRID: &str = "refined_storage_horizon:panel_portatil";
pub const CREATIVE_PORTABLE_GRID: &str = "refined_storage_horizon:panel_portatil_creativo";

pub const NETWORK_CARD: &str = "refined_storage_horizon:tarjeta_red";
pub const CREATIVE_TERMINAL: &str = "refined_storage_horizon:terminal_inalambrico_creativo";
pub const SECURITY_CARD: &str = "refined_storage_horizon:tarjeta_seguridad";
pub const FALLBACK_SECURITY_CARD: &str = "refined_storage_horizon:tarjeta_seguridad_respaldo";
pub const CONFIGURATION_CARD: &str = "refined_storage_horizon:tarjeta_configuracion";
pub const RANGE_UPGRADE: &str = "refined_storage_horizon:mejora_alcance";
pub const CREATIVE_RANGE_UPGRADE: &str = "refined_storage_horizon:mejora_alcance_creativa";
pub const REGULATOR_UPGRADE: &str = "refined_storage_horizon:mejora_regulador";
/// 2.1.2: RS 2's Autocrafting Upgrade (Exporter, Constructor).
pub const AUTOCRAFTING_UPGRADE: &str = "refined_storage_horizon:mejora_autocrafteo";

/// Enlaces Emisor -> Receptor por dimensión: (dimensión, emisor) -> receptor, y al revés.
static LINKS: Mutex<Option<HashMap<(String, [i32; 3]), Vec<[i32; 3]>>>> = Mutex::new(None);

/// Guarda el enlace de un Emisor con la Tarjeta de red que apunta a `receiver`.
pub fn set_link(dim: &str, emitter: [i32; 3], receiver: Option<[i32; 3]>) {
    let mut g = LINKS.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    let dk = dim.trim_start_matches("minecraft:").to_string();
    // quita el enlace viejo en ambos sentidos
    if let Some(old) = m.remove(&(dk.clone(), emitter)) {
        for r in old {
            if let Some(v) = m.get_mut(&(dk.clone(), r)) {
                v.retain(|p| *p != emitter);
            }
        }
    }
    if let Some(r) = receiver {
        m.entry((dk.clone(), emitter)).or_default().push(r);
        m.entry((dk, r)).or_default().push(emitter);
    }
}

/// Posiciones enlazadas sin cable con `p` (Emisor <-> Receptor), en la misma dimensión.
pub fn links_of(dk: &str, p: [i32; 3]) -> Vec<[i32; 3]> {
    LINKS
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|m| m.get(&(dk.to_string(), p)).cloned())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------
// 1.28.0: the parts of the RS 2 blocks and items above.

use mod_api::*;

use crate::almacen::{self, draw_inset, draw_slot, inside_rect, machine_frame, player_slots, text_fit};
use crate::{fluidos, red, rsnet};

const W: f32 = 176.0;
const DARK: u32 = 0xFF40_4040;

fn simple_screen(slots: Vec<Option<[f32; 2]>>, inv_y: f32) -> Screen {
    Screen { width: W, height: inv_y + 83.0, slots: crate::slots_of(slots), inventory_y: inv_y, inventory_x: 8.0, own_labels: true, own_background: true, recipe_book: None, recipe_book_toggle: None, ..Default::default() }
}

fn frame(draw: &mut dyn DrawContext, o: [f32; 2], inv_y: f32, title: &str) {
    machine_frame(draw, o, W, inv_y + 83.0, "");
    text_fit(draw, title, [o[0] + 7.0, o[1] + 6.0], W - 14.0, DARK, false);
    draw.text(tr!("rsh.inventory"), [o[0] + 8.0, o[1] + inv_y - 11.0], DARK, false);
    player_slots(draw, [o[0], o[1] + inv_y - 84.0]);
}

fn net_at(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<(LevelRef, std::sync::Arc<rsnet::Net>, i64, bool)> {
    let dim = host.dimension().to_string();
    let level = host.level(&dim)?;
    let time = level.game_time(&*host).unwrap_or(0);
    let net = rsnet::network(&*host, level, &dim, pos, time);
    let ok = rsnet::active(&net, time) && rsnet::problem(&net, time).is_none();
    rsnet::show_active(host, level, pos, ok);
    Some((level, net, time, ok))
}

fn every(time: i64, pos: [i32; 3], n: i64) -> bool {
    (time + (pos[0] * 7 + pos[2] * 3 + pos[1]) as i64).rem_euclid(n) == 0
}

fn put_data(event: &mut BlockEntityTickEvent<'_>, data: Vec<i32>) {
    if event.entity.data != data {
        event.entity.data = data;
    } else {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}


fn container(slots: usize, menu: &str) -> ModContainer {
    ModContainer { slots, faces: std::array::from_fn(|_| Vec::new()), inputs: vec![], outputs: vec![], menu: Some(menu.into()), ..Default::default() }
}

fn bump_parts() {
    crate::energia::bump();
}

// ----------------------------------------------------------------- Emisor / Receptor

pub const EMITTER_MENU: &str = "refined_storage_horizon:emisor_red";
pub fn emitter_container() -> ModContainer {
    container(1, EMITTER_MENU)
}

/// Emisor de red: with a Tarjeta de red (linked to a Receptor) in its slot, the Receptor's
/// network and its own are one, without cable.
pub struct Emitter;

#[mod_api::horizon_part]
impl BlockPart for Emitter {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        guard_break(host, event.player, event.pos)
    }
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        guard_open(host, event.click)
    }
    fn state_for_placement(&self, _l: &dyn LevelHost, _e: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        bump_parts();
        None
    }
    fn affect_neighbors_after_removal(&self, _l: &dyn LevelHost, _e: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        bump_parts();
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Emitter {
    fn block_entity_ticks(&self, _h: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else { return };
        let time = level.game_time(&*host).unwrap_or(0);
        if !every(time, pos, 20) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let card = event.entity.items.first().and_then(|s| s.as_ref()).filter(|s| s.item().id(&*host) == NETWORK_CARD).and_then(red::link_of);
        // 1.46.0: RS 2 only links within one dimension.
        let other_dim = card.as_ref().is_some_and(|(d, _)| !d.is_empty() && !almacen::same_dim(d, &dim));
        // 2.6.0: RS 2's redstone mode: an inactive Network Transmitter carries no network.
        let rs_ok = crate::rscfg::redstone_ok(&*host, level, pos, &event.entity.nbt);
        let target = card.as_ref().filter(|_| !other_dim && rs_ok).map(|(_, p)| *p);
        let dk = dim.trim_start_matches("minecraft:").to_string();
        let now = links_of(&dk, pos);
        let want: Vec<[i32; 3]> = target.into_iter().collect();
        if now != want {
            // 1.31.1: the Receptor it no longer reaches goes dark (RS 2's `active`).
            for old in now.iter().filter(|p| !want.contains(p)) {
                if level.block(&*host, *old).is_some_and(|b| rsnet::canon(&b.id(&*host)) == RECEIVER) {
                    rsnet::show_active(host, level, *old, false);
                }
            }
            set_link(&dim, pos, target);
            bump_parts();
        }
        let ok = net_at(host, pos).is_some_and(|n| n.3) && rs_ok;
        let linked = target.is_some_and(|r| level.block(&*host, r).is_some_and(|b| rsnet::canon(&b.id(&*host)) == RECEIVER));
        // 1.31.1: as in RS 2, the Receptor (and the Emisor) light up while the link carries
        // a working network.
        if let Some(r) = target.filter(|_| linked) {
            rsnet::show_active(host, level, r, ok);
        }
        rsnet::show_active(host, level, pos, ok && linked);
        let t = card.as_ref().map(|c| c.1).unwrap_or([0; 3]);
        let state = transmitter_state(card.is_some(), other_dim, linked, ok);
        let dist = distance(pos, t);
        let energy = if state == TX_TRANSMITTING { 2 * rsnet::COST_LINK as i32 } else { 0 };
        let mode = crate::almacen::read_int(&event.entity.nbt, crate::rscfg::K_RS).clamp(0, 2);
        put_data(event, vec![ok as i32, state, t[0], t[1], t[2], dist, energy, mode]);
    }
    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        // 2.6.0: RS 2's redstone mode side button.
        let _ = crate::rscfg::handle(event.context.id, &mut event.entity.nbt);
    }
    fn screen(&self, _h: &dyn Host, _e: &mut ScreenEvent<'_>) -> Option<Screen> {
        // 2.6.0: RS 3.5's NetworkTransmitterScreen: 176 × 137, the card at (8, 20), the
        // inventory at 55; the side buttons left of it.
        Some(Screen { width: TXS_X + W, height: TXS_H, slots: vec![Some([TXS_X + 8.0, 20.0])], inventory_y: TXS_INV_Y, inventory_x: TXS_X + 8.0, own_labels: true, own_background: true, recipe_book: None, recipe_book_toggle: None, ..Default::default() })
    }
    fn screen_draw(&self, _h: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = [event.origin[0] + TXS_X, event.origin[1]];
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        crate::rscfg::button(draw, o, TXS_RS_BTN, crate::rscfg::IC_RS[g(7).clamp(0, 2) as usize]);
        tx_panel(draw, o, TXS_NETWORK_TEX, W, &[[7.0, 19.0]]);
        // 2.6.5: RS 3.5's NetworkTransmitterScreen: title (7, 7), «Inventory» at y 42, the
        // transmitting icon at (29, 22), the status after it at y 25 (an error with RS's
        // warning sign and in dark red).
        crate::rscfg::title(draw, o, tr!("rsh.network_transmitter"));
        crate::rscfg::inventory_label(draw, o, 42.0);
        let on = g(1) == TX_TRANSMITTING;
        tx_icon(draw, [o[0] + 29.0, o[1] + 22.0], on);
        let x = 25.0 + 4.0 + if on { 20.0 } else { 11.0 } + 4.0;
        let (line, error) = tx_status_rs(g(1), g(5));
        if error {
            if !draw.sprite(TXS_WARNING, [0.0, 0.0, 10.0, 10.0], [o[0] + x, o[1] + 23.0, 10.0, 10.0], None) {
                draw.fill([o[0] + x, o[1] + 23.0, 10.0, 10.0], 0xFFAA_0000);
            }
        }
        let tx = x + if error { 14.0 } else { 0.0 };
        text_fit(draw, &line, [o[0] + tx, o[1] + 25.0], W - tx - 7.0, if error { 0xFFAA_0000 } else { DARK }, false);
    }
    fn screen_click(&self, _h: &dyn ClientHost, e: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [e.at[0] - TXS_X, e.at[1]];
        inside_rect(TXS_RS_BTN, at).then(|| crate::rscfg::with_right(crate::rscfg::B_RS, e.right))
    }
    fn screen_tooltip(&self, _h: &dyn ClientHost, e: &mut ScreenTooltipEvent<'_>) {
        let at = [e.at[0] - TXS_X, e.at[1]];
        let d = e.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        if inside_rect(TXS_RS_BTN, at) {
            e.lines.extend(crate::rscfg::redstone_tip(g(7)));
        } else if inside_rect([29.0, 20.0, W - 37.0, 14.0], at) && g(1) != TX_MISSING_CARD {
            // Where the card points and what the link uses (the port's extra, in a tooltip).
            e.lines.push(transmitter_status(g(1), g(5)).0);
            e.lines.push(format!("§7→ {} {} {}", g(2), g(3), g(4)));
            if g(6) > 0 {
                e.lines.push(format!("§7{} FE/t", g(6)));
            }
        }
    }
}

/// 2.6.5: RS 3.5's status line of the Network Transmitter (`NetworkTransmitterData`): the
/// text and whether it is an error (warning sign, dark red).
fn tx_status_rs(state: i32, dist: i32) -> (String, bool) {
    match state {
        TX_MISSING_CARD => (tr!("rsh.missing_network_card").into(), true),
        TX_UNREACHABLE => (tr!("rsh.tx_unreachable").into(), true),
        TX_OTHER_DIMENSION => (tr!("rsh.receiver_in_a_different_dimension").into(), true),
        TX_TRANSMITTING => (tr!("rsh.tx_blocks", dist), false),
        _ => (tr!("rsh.inactive").into(), false),
    }
}

// 2.6.0: the transmitters' RS 3.5 screens (the port's own textures, RS's layout).
const TXS_X: f32 = 24.0;
const TXS_H: f32 = 137.0;
const TXS_INV_Y: f32 = 55.0;
const TXS_RS_BTN: [f32; 4] = [-20.0, 6.0, 18.0, 18.0];
const TXS_NETWORK_TEX: &str = "refined_storage_horizon:gui/rs/network_transmitter";
const TXS_WIRELESS_TEX: &str = "refined_storage_horizon:gui/rs/wireless_transmitter";
const TXS_ICON: &str = "refined_storage_horizon:gui/rs/transmitting";
/// RS 3.5's warning sprite (10 × 10).
const TXS_WARNING: &str = "refined_storage_horizon:gui/rs/warning";
/// The Wireless Transmitter's upgrade panel at the right (RS 3.5's), its first slot's item.
const TXS_UP_X: f32 = 187.0;
const TXS_UP_Y: f32 = 6.0;

/// A transmitter's background: its texture (`w` wide plus, for the wireless one, the upgrade
/// panel), else a plain frame with `slots` (top-left frame corners) and the inventory.
fn tx_panel(draw: &mut dyn DrawContext, o: [f32; 2], tex: &str, w: f32, slots: &[[f32; 2]]) {
    let full = if tex == TXS_WIRELESS_TEX { 211.0 } else { w };
    if draw.sprite(tex, [0.0, 0.0, full, TXS_H], [o[0], o[1], full, TXS_H], None) {
        return;
    }
    almacen::machine_frame(draw, o, w, TXS_H, "");
    for s in slots {
        draw_slot(draw, o[0] + s[0], o[1] + s[1]);
    }
    player_slots(draw, [o[0], o[1] + TXS_INV_Y - 84.0]);
}

/// RS 3.5's `TransmittingIcon`: not transmitting a short bar (11 wide); transmitting, its three
/// growing frames, each shown for 20 ticks (the sprites, 20 × 12 cells of `transmitting.png`,
/// keep RS's offsets).
fn tx_icon(draw: &mut dyn DrawContext, at: [f32; 2], on: bool) {
    static FRAME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    // Drawn about once a frame: 60 frames ≈ 20 ticks.
    let f = if on { 1 + (FRAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed) / 60) % 3 } else { 0 };
    if !draw.sprite(TXS_ICON, [f as f32 * 20.0, 0.0, 20.0, 12.0], [at[0], at[1], 20.0, 12.0], None) {
        draw.fill([at[0], at[1] + 4.0, 11.0, 4.0], if on { 0xFF2E_7D32 } else { 0xFF78_7878 });
    }
}

// 1.46.0: the Network Transmitter's states, as RS 2 shows them.
pub const TX_MISSING_CARD: i32 = 0;
pub const TX_UNREACHABLE: i32 = 1;
pub const TX_OTHER_DIMENSION: i32 = 2;
pub const TX_TRANSMITTING: i32 = 3;
pub const TX_INACTIVE: i32 = 4;

/// The state from: a card in the slot, its Receptor in another dimension, the Receptor there,
/// the network working.
pub fn transmitter_state(card: bool, other_dim: bool, linked: bool, working: bool) -> i32 {
    if !card {
        TX_MISSING_CARD
    } else if other_dim {
        TX_OTHER_DIMENSION
    } else if !working {
        TX_INACTIVE
    } else if !linked {
        TX_UNREACHABLE
    } else {
        TX_TRANSMITTING
    }
}

/// Blocks between two positions, rounded.
pub fn distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    let d = |i: usize| (a[i] - b[i]) as f64;
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt().round().min(i32::MAX as f64) as i32
}

// ------------------------------------------------------- Transmisor inalámbrico

/// 2.1.3: RS 2's Wireless Transmitter owns the wireless reach of the grid: its four upgrade
/// slots take Range Upgrades (16 blocks + 8 each) or a Creative Range Upgrade (unlimited).
pub const WIRELESS_TRANSMITTER_MENU: &str = "refined_storage_horizon:transmisor_red";
pub const TRANSMITTER_SLOTS: usize = 4;
pub const RANGE_PER_UPGRADE: f64 = 8.0;

pub fn wireless_transmitter_container() -> ModContainer {
    container(TRANSMITTER_SLOTS, WIRELESS_TRANSMITTER_MENU)
}

/// The range the upgrade slots give, as RS 2's range modifiers do.
fn range_from_slots(host: &dyn Host, mut slot: impl FnMut(usize) -> Option<ItemStack>) -> f64 {
    let mut upgrades = 0u32;
    for i in 0..TRANSMITTER_SLOTS {
        let Some(stack) = slot(i).filter(|s| s.count() > 0) else { continue };
        let id = stack.item().id(host);
        match rsnet::canon(&id) {
            CREATIVE_RANGE_UPGRADE => return f64::MAX,
            RANGE_UPGRADE => upgrades = upgrades.saturating_add(stack.count()),
            _ => {}
        }
    }
    rsnet::TRANSMITTER_RANGE + RANGE_PER_UPGRADE * upgrades as f64
}

/// The reach of the Wireless Transmitter at `pos`: 16 blocks, plus 8 for each Range Upgrade in
/// it; unlimited with the Creative Range Upgrade.
pub fn wireless_transmitter_range(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> f64 {
    let Some(entity) = host.block_entity(level, pos) else { return rsnet::TRANSMITTER_RANGE };
    range_from_slots(host, |i| almacen::be_slot(host, entity, i))
}

/// The nearest transmitter of the network whose own range covers `at`, with its distance and
/// the range it gives (RS 2 accepts any transmitter in range, not only the nearest one).
pub fn nearest_transmitter_covering(
    host: &dyn Host,
    level: LevelRef,
    net: &rsnet::Net,
    at: [f64; 3],
) -> Option<([i32; 3], f64, f64)> {
    net.shape
        .transmitters
        .iter()
        .filter_map(|&p| {
            let c = [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5];
            // 2.6.0: a transmitter its redstone mode turns off reaches nobody.
            let nbt = host.block_entity(level, p).and_then(|e| e.data(host)).unwrap_or_default();
            if !crate::rscfg::redstone_ok(host, level, p, &nbt) {
                return None;
            }
            let d = ((at[0] - c[0]).powi(2) + (at[1] - c[1]).powi(2) + (at[2] - c[2]).powi(2)).sqrt();
            let range = wireless_transmitter_range(host, level, p);
            (d <= range).then_some((p, d, range))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The Wireless Transmitter: a network block whose four slots set the wireless grid's reach.
pub struct WirelessTransmitter;

#[mod_api::horizon_part]
impl BlockPart for WirelessTransmitter {
    /// The transmitter's template is the amethyst cluster (it sits on a face), so nothing
    /// opens its menu by itself: a right click with an empty hand does, as RS 2.
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.side != LogicalSide::Server {
            return Some(InteractionResult::Success);
        }
        let level = host.level(click.dimension.key().id())?;
        let entity = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let _ = player.open_menu(host, entity);
        Some(InteractionResult::SuccessServer)
    }
    fn state_for_placement(&self, _level: &dyn LevelHost, _event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        bump_parts();
        None
    }
    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        bump_parts();
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for WirelessTransmitter {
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
        if !every(time, pos, 20) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let range = range_from_slots(&*host, |i| event.entity.items.get(i).and_then(Option::as_ref).cloned());
        let net = rsnet::network(&*host, level, &dim, pos, time);
        // 2.6.0: RS 2's redstone mode: an inactive transmitter gives no reach.
        let rs_ok = crate::rscfg::redstone_ok(&*host, level, pos, &event.entity.nbt);
        let active = rsnet::active(&net, time) && rsnet::problem(&net, time).is_none() && rs_ok;
        rsnet::show_active(host, level, pos, active);
        let shown = if range >= i32::MAX as f64 { i32::MAX } else { range as i32 };
        let mode = crate::almacen::read_int(&event.entity.nbt, crate::rscfg::K_RS).clamp(0, 2);
        put_data(event, vec![shown, active as i32, mode]);
    }
    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        // 2.6.0: RS 2's redstone mode side button.
        let _ = crate::rscfg::handle(event.context.id, &mut event.entity.nbt);
    }
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        // 2.6.0: RS 3.5's WirelessTransmitterScreen: 176 × 137 with the four upgrade slots in a
        // panel at its right, the inventory at 55.
        let slots = (0..TRANSMITTER_SLOTS).map(|i| Some([TXS_X + TXS_UP_X, TXS_UP_Y + i as f32 * 18.0])).collect();
        Some(Screen { width: TXS_X + 211.0, height: TXS_H, slots, inventory_y: TXS_INV_Y, inventory_x: TXS_X + 8.0, own_labels: true, own_background: true, recipe_book: None, recipe_book_toggle: None, ..Default::default() })
    }
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = [event.origin[0] + TXS_X, event.origin[1]];
        let data = event.data;
        let g = |i: usize| data.get(i).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        crate::rscfg::button(draw, o, TXS_RS_BTN, crate::rscfg::IC_RS[g(2).clamp(0, 2) as usize]);
        let ups: Vec<[f32; 2]> = (0..TRANSMITTER_SLOTS).map(|i| [TXS_UP_X - 1.0, TXS_UP_Y - 1.0 + i as f32 * 18.0]).collect();
        tx_panel(draw, o, TXS_WIRELESS_TEX, W, &ups);
        // 2.6.5: RS 3.5's WirelessTransmitterScreen: title (7, 7), «Inventory» at y 43, the icon
        // at (7, 22), then «N block(s)» or «Inactive» at y 25.
        crate::rscfg::title(draw, o, tr!("rsh.wireless_transmitter"));
        crate::rscfg::inventory_label(draw, o, 43.0);
        let active = g(1) != 0;
        tx_icon(draw, [o[0] + 7.0, o[1] + 22.0], active);
        let line = if !active {
            tr!("rsh.inactive").to_string()
        } else if g(0) >= i32::MAX {
            // The lang value keeps RS 2's tooltip prefix (`§7`); a screen draws its own colour.
            let s = tr!("rsh.wireless_grid_unlimited_range").to_string();
            s.strip_prefix("§7").unwrap_or(&s).to_string()
        } else {
            tr!("rsh.tx_blocks", g(0))
        };
        let x = 7.0 + if active { 20.0 } else { 11.0 } + 4.0;
        text_fit(draw, &line, [o[0] + x, o[1] + 25.0], W - x - 7.0, DARK, false);
    }
    fn screen_click(&self, _host: &dyn ClientHost, e: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [e.at[0] - TXS_X, e.at[1]];
        inside_rect(TXS_RS_BTN, at).then(|| crate::rscfg::with_right(crate::rscfg::B_RS, e.right))
    }
    fn screen_tooltip(&self, _h: &dyn ClientHost, e: &mut ScreenTooltipEvent<'_>) {
        let at = [e.at[0] - TXS_X, e.at[1]];
        let d = e.data;
        if inside_rect(TXS_RS_BTN, at) {
            e.lines.extend(crate::rscfg::redstone_tip(d.get(2).copied().unwrap_or(0)));
        }
    }
}

/// The transmitter's four slots take only Range Upgrades, one each, as RS 2's UpgradeContainer.
pub struct WirelessTransmitterMenu;

#[mod_api::horizon_part]
impl MenuPart for WirelessTransmitterMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if matches!(event.container, MenuContainer::Main) && event.slot < TRANSMITTER_SLOTS {
            let id = event.stack.item().id(host);
            event.may_place &= matches!(rsnet::canon(&id), RANGE_UPGRADE | CREATIVE_RANGE_UPGRADE);
            event.max_stack = 1;
        }
    }
}

/// The status text and colour of a state (RS 2's lang lines).
pub fn transmitter_status(state: i32, dist: i32) -> (String, u32) {
    let red_c = 0xFFB0_2020;
    match state {
        TX_MISSING_CARD => (tr!("rsh.missing_network_card").into(), red_c),
        TX_UNREACHABLE => (tr!("rsh.receiver_unreachable").into(), red_c),
        TX_OTHER_DIMENSION => (tr!("rsh.receiver_in_a_different_dimension").into(), red_c),
        TX_TRANSMITTING => (tr!("rsh.transmitting_blocks", dist), 0xFF2E_7D32),
        _ => (tr!("rsh.inactive").into(), 0xFF80_8080),
    }
}

/// Tarjeta de red: clic derecho sobre un Receptor de red la enlaza a él.
pub struct NetworkCard;

#[mod_api::horizon_part]
impl ItemPart for NetworkCard {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let id = level.block(&*host, event.pos)?.id(&*host);
        let slot = match event.hand {
            Hand::Off => 40,
            _ => player.selected_slot(&*host)? as u32,
        };
        // 1.35.2: as in RS 2, a click on a Receptor links (crouching or not); crouching
        // elsewhere clears the link. Before, Shift on the Receptor cleared it instead.
        if red::sneaking(&*host, player) && rsnet::canon(&id) != RECEIVER {
            if red::link_of(event.stack).is_none() {
                return Some(InteractionResult::SuccessServer);
            }
            let mut data = crate::autocraft::custom_data(event.stack).unwrap_or_default();
            data.remove(&red::LINK_KEY.into());
            data.remove(&red::DIM_KEY.into());
            let mut patch = Compound::new();
            patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
            let mut s = event.stack.clone();
            s.apply_components(&patch).ok()?;
            let _ = player.set_inventory_slot(host, slot, Some(s));
            let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.network_card_unlinked")));
            return Some(InteractionResult::SuccessServer);
        }
        if rsnet::canon(&id) != RECEIVER {
            return None;
        }
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let new = red::with_link(event.stack, &dim, event.pos)?;
        let _ = player.set_inventory_slot(host, slot, Some(new));
        // RS 2: «Enlazado a %d, %d, %d en %s.»
        let p = event.pos;
        let _ = player.action_bar(host, crate::lang::text_of(&&trs!("rsh.linked_to_in", p[0], p[1], p[2], dim)));
        Some(InteractionResult::SuccessServer)
    }
}

// ----------------------------------------------------------------- Gestor de seguridad

pub const SECURITY_MENU: &str = "refined_storage_horizon:gestor_seguridad";
/// 2.6.5: RS 3.5's Security Manager: 18 Security Card slots and one Fallback Security Card
/// slot (the port had 9 before; their cards stay in the first 9 slots).
pub const SECURITY_SLOTS: usize = 19;
pub const SECURITY_CARD_SLOTS: usize = 18;
pub const FALLBACK_SLOT: usize = 18;
const OWNER_KEY: &str = "ayudantes_dueno";
const OWNER_NAME: &str = "ayudantes_dueno_nombre";

pub fn security_container() -> ModContainer {
    container(SECURITY_SLOTS, SECURITY_MENU)
}

fn card_owner(stack: &ItemStack) -> Option<(String, String)> {
    let data = crate::autocraft::custom_data(stack)?;
    let id = match data.get(&OWNER_KEY.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => return None,
    };
    let name = match data.get(&OWNER_NAME.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    Some((id, name))
}

fn uuid_str(u: u128) -> String {
    format!("{u:032x}")
}

// 1.46.0: RS 2's six permissions on each Tarjeta de seguridad (and the fallback card).
pub const PERM_INSERT: i32 = 1;
pub const PERM_EXTRACT: i32 = 2;
pub const PERM_AUTOCRAFTING: i32 = 4;
pub const PERM_OPEN: i32 = 8;
pub const PERM_BUILD: i32 = 16;
pub const PERM_SECURITY: i32 = 32;
pub const PERM_ALL: i32 = 63;
pub const PERMS: [i32; 6] = [PERM_INSERT, PERM_EXTRACT, PERM_AUTOCRAFTING, PERM_OPEN, PERM_BUILD, PERM_SECURITY];
const PERM_KEY: &str = "ayudantes_permisos";

/// RS 2's names, in the order of [`PERMS`].
pub fn perm_name(i: usize) -> &'static str {
    [tr!("rsh.perm_insert"), tr!("rsh.perm_extract"), tr!("rsh.perm_autocrafting"), tr!("rsh.perm_open"), tr!("rsh.perm_build"), tr!("rsh.perm_security")][i.min(5)]
}

/// The permissions a card grants (a card saved before 1.46.0 grants all of them).
pub fn card_mask(stack: &ItemStack) -> i32 {
    match crate::autocraft::custom_data(stack).and_then(|d| d.get(&PERM_KEY.into()).cloned()) {
        Some(Tag::Int(v)) => v & PERM_ALL,
        Some(Tag::Byte(v)) => v as i32 & PERM_ALL,
        _ => PERM_ALL,
    }
}

/// The card with `mask` written into it.
pub fn with_mask(stack: &ItemStack, mask: i32) -> Option<ItemStack> {
    let mut data = crate::autocraft::custom_data(stack).unwrap_or_default();
    data.insert(PERM_KEY.into(), Tag::Int(mask & PERM_ALL));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut s = stack.clone();
    s.apply_components(&patch).ok()?;
    Some(s)
}

/// A card as the rule sees it.
#[derive(Clone, Debug, PartialEq)]
pub enum CardView {
    /// A Tarjeta de seguridad bound to this player id, with its permissions.
    Player(String, i32),
    /// A Tarjeta de seguridad de respaldo with its permissions.
    Fallback(i32),
}

/// RS 2's rule: the player's own card decides; else the fallback card; else nothing is
/// allowed. Kept from 1.28.0: a network whose managers hold no card at all stays open.
pub fn decide(cards: &[CardView], me: &str, perm: i32) -> bool {
    if cards.is_empty() {
        return true;
    }
    if let Some(m) = cards.iter().find_map(|c| match c {
        CardView::Player(o, m) if o == me => Some(*m),
        _ => None,
    }) {
        return m & perm == perm;
    }
    if let Some(m) = cards.iter().find_map(|c| match c {
        CardView::Fallback(m) => Some(*m),
        _ => None,
    }) {
        return m & perm == perm;
    }
    false
}

fn net_cards(host: &mut dyn ServerHost, level: LevelRef, net: &rsnet::Net) -> Vec<CardView> {
    let mut v = Vec::new();
    for &p in &net.shape.security {
        let Some(e) = host.block_entity(level, p) else { continue };
        // 2.6.5: RS 3.5's redstone mode: an inactive Security Manager doesn't protect.
        let nbt = e.data(&*host).unwrap_or_default();
        if !crate::rscfg::redstone_ok(&*host, level, p, &nbt) {
            continue;
        }
        for i in 0..SECURITY_SLOTS {
            let Some(card) = almacen::be_slot(&*host, e, i) else { continue };
            let id = card.item().id(&*host);
            if id == FALLBACK_SECURITY_CARD {
                v.push(CardView::Fallback(card_mask(&card)));
            } else if id == SECURITY_CARD
                && let Some((o, _)) = card_owner(&card)
            {
                v.push(CardView::Player(o, card_mask(&card)));
            }
        }
    }
    v
}

/// 1.46.0: whether `player` holds `perm` (one of `PERM_*`) on the network.
pub fn permitted(host: &mut dyn ServerHost, level: LevelRef, net: &rsnet::Net, player: u128, perm: i32) -> bool {
    if net.shape.security.is_empty() {
        return true;
    }
    let cards = net_cards(host, level, net);
    decide(&cards, &uuid_str(player), perm)
}

/// The RS 2 message for a missing permission.
pub fn no_permission(perm: i32) -> &'static str {
    match perm {
        PERM_INSERT => trs!("rsh.you_don_t_have_permission_to_insert"),
        PERM_EXTRACT => trs!("rsh.you_don_t_have_permission_to_extract"),
        PERM_AUTOCRAFTING => trs!("rsh.you_don_t_have_permission_to_autocraft"),
        PERM_BUILD => trs!("rsh.you_don_t_have_permission_to_build_here"),
        PERM_SECURITY => trs!("rsh.you_don_t_have_security_permission"),
        _ => trs!("rsh.you_don_t_have_permission_to_open_this"),
    }
}

/// 1.46.0: RS 2's «Construir»: placing a network block next to a network needs it there.
/// 2.1.3: breaking one is checked by each block's `on_destroyed_by_player` (`guard_break`).
pub fn build_allowed(host: &mut dyn ServerHost, event: &EntityPlaceEvent) -> bool {
    let Some(placer) = event.placer else { return true };
    let Some(who) = placer.uuid(host) else { return true };
    let Some(player) = host.player(who) else { return true };
    let sel = player.selected_slot(&*host).unwrap_or(0) as u32;
    let slots = player.inventory_slots(&*host).unwrap_or_default();
    let network_item = slots.iter().filter(|(i, _)| *i == sel || *i == 40).any(|(_, st)| rsnet::node_of(&st.item().id(&*host)).is_some());
    if !network_item {
        return true;
    }
    let Some(level) = player.level(&*host) else { return true };
    let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
    let time = level.game_time(&*host).unwrap_or(0);
    let p = [event.pos.x, event.pos.y, event.pos.z];
    for off in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
        let n = [p[0] + off[0], p[1] + off[1], p[2] + off[2]];
        if !level.block(&*host, n).is_some_and(|b| rsnet::node_of(&b.id(&*host)).is_some()) {
            continue;
        }
        let net = rsnet::network(&*host, level, &dim, n, time);
        if !permitted(host, level, &net, who, PERM_BUILD) {
            let _ = player.action_bar(host, crate::lang::text_of(&no_permission(PERM_BUILD)));
            return false;
        }
    }
    true
}

/// Whether `player` may use the network (the «Abrir» permission).
pub fn allowed(host: &mut dyn ServerHost, level: LevelRef, net: &rsnet::Net, player: u128) -> bool {
    permitted(host, level, net, player, PERM_OPEN)
}

/// Checks `perm` for the player at the network of `pos` (in the player's level); says why not.
pub fn check_at(host: &mut dyn ServerHost, player: u128, dim: &str, pos: [i32; 3], perm: i32) -> bool {
    let Some(level) = host.level(dim) else { return true };
    let time = level.game_time(&*host).unwrap_or(0);
    let net = rsnet::network(&*host, level, dim, pos, time);
    if permitted(host, level, &net, player, perm) {
        return true;
    }
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, crate::lang::text_of(&no_permission(perm)));
    }
    false
}

/// 2.1.3: RS 2's «Abrir» on a network block's screen. Some(Consume) when the player may not
/// open it (the message goes to the action bar); None to go on.
pub fn guard_open(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    if click.side != LogicalSide::Server {
        return None;
    }
    let dim = click.dimension.key().id().to_string();
    if check_at(host, click.player, &dim, click.pos, PERM_OPEN) { None } else { Some(InteractionResult::Consume) }
}

/// 2.1.3: RS 2's «Construir» when a player breaks a network block: Some(false) keeps it.
pub fn guard_break(host: &mut dyn ServerHost, player: u128, pos: [i32; 3]) -> Option<bool> {
    let p = host.player(player)?;
    let dim = p.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
    if check_at(host, player, &dim, pos, PERM_BUILD) { None } else { Some(false) }
}

// 2.6.5: RS 3.5's SecurityManagerScreen: 197 × 154 (`security_manager.png`), the 18 card
// slots at (8, 20) in two rows, the fallback card slot at (174, 20), the inventory at 72
// («Inventory» at 59) and the redstone mode side button. A card's permissions are edited in
// RS's Security Card screen, opened by right-clicking the card here.
const SEC_W: f32 = 197.0;
const SEC_H: f32 = 154.0;
const SEC_INV_Y: f32 = 72.0;
const SEC_TEX: &str = "refined_storage_horizon:gui/rs/security_manager";
/// Menu data: network working, cards, fallback, redstone mode, then each slot's card (−1 none,
/// else its permissions, + 64 for a fallback card).
const SD_SLOTS: usize = 4;

fn sec_slot_pos(i: usize) -> [f32; 2] {
    if i >= FALLBACK_SLOT { [174.0, 20.0] } else { [8.0 + (i % 9) as f32 * 18.0, 20.0 + (i / 9) as f32 * 18.0] }
}

/// The manager's last menu data on the client (for the right click on a card).
static SEC_SEEN: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// 2.6.5: a right click on a card in the Security Manager's screen opens RS's Security Card
/// screen for it. True when it did.
pub fn security_card_click(screen: &ScreenView<'_>) -> bool {
    let at = [screen.mouse[0] - screen.rect[0] - TXS_X, screen.mouse[1] - screen.rect[1]];
    let data = SEC_SEEN.lock().map(|d| d.clone()).unwrap_or_default();
    for i in 0..SECURITY_SLOTS {
        let p = sec_slot_pos(i);
        if inside_rect([p[0] - 1.0, p[1] - 1.0, 18.0, 18.0], at) {
            let v = data.get(SD_SLOTS + i).copied().unwrap_or(-1);
            if v < 0 {
                return false;
            }
            crate::rsui::open_card(SECURITY_MENU, i, v & PERM_ALL, v & 64 != 0);
            return true;
        }
    }
    false
}

pub struct SecurityManager;

#[mod_api::horizon_part]
impl BlockPart for SecurityManager {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        guard_break(host, event.player, event.pos)
    }
    /// 1.46.0: opening the manager needs the «Seguridad» permission (RS 2).
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if click.side != LogicalSide::Server {
            return None;
        }
        let dim = click.dimension.key().id().to_string();
        if !check_at(host, click.player, &dim, click.pos, PERM_SECURITY) {
            return Some(InteractionResult::Consume);
        }
        // 2.6.5: the Security Card screen sets the cards of the manager the player has open.
        crate::rscfg::remember_open(click.player, dim, click.pos);
        None
    }
    fn state_for_placement(&self, _l: &dyn LevelHost, _e: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        bump_parts();
        None
    }
    fn affect_neighbors_after_removal(&self, _l: &dyn LevelHost, _e: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        bump_parts();
    }
}

fn is_card(id: &str) -> bool {
    id == SECURITY_CARD || id == FALLBACK_SECURITY_CARD
}

/// 2.6.5: the manager's slots take only their cards, one each (RS 3.5's `ValidatedSlot`s).
pub struct SecurityMenu;

#[mod_api::horizon_part]
impl MenuPart for SecurityMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if matches!(event.container, MenuContainer::Main) && event.slot < SECURITY_SLOTS {
            let id = event.stack.item().id(host);
            event.may_place &= if event.slot == FALLBACK_SLOT { id == FALLBACK_SECURITY_CARD } else { id == SECURITY_CARD };
            event.max_stack = 1;
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SecurityManager {
    fn block_entity_ticks(&self, _h: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else { return };
        if event.entity.items.len() < SECURITY_SLOTS {
            event.entity.items.resize(SECURITY_SLOTS, None);
        }
        // 2.6.5: what RS's Security Card screen set (the cards' permissions).
        let mut edited = false;
        for (op, a, b) in crate::rsui::take(&dim, pos) {
            if op != crate::rsui::OP_CARD_MASK || a < 0 || a as usize >= SECURITY_SLOTS {
                continue;
            }
            let Some(Some(card)) = event.entity.items.get(a as usize).cloned() else { continue };
            if !is_card(&card.item().id(&*host)) {
                continue;
            }
            if let Some(new) = with_mask(&card, b) {
                event.entity.items[a as usize] = Some(new);
                edited = true;
            }
        }
        if edited {
            bump_parts();
        }
        let time = level.game_time(&*host).unwrap_or(0);
        if !edited && !every(time, pos, 10) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let ok = net_at(host, pos).is_some_and(|n| n.3) as i32;
        let mut cards = 0;
        let mut fallback = 0;
        let mut slots = Vec::with_capacity(SECURITY_SLOTS);
        for s in event.entity.items.iter().take(SECURITY_SLOTS) {
            let v = match s {
                Some(s) => {
                    let id = s.item().id(&*host);
                    if id == SECURITY_CARD {
                        if card_owner(s).is_some() {
                            cards += 1;
                        }
                        card_mask(s)
                    } else if id == FALLBACK_SECURITY_CARD {
                        fallback = 1;
                        card_mask(s) | 64
                    } else {
                        -1
                    }
                }
                None => -1,
            };
            slots.push(v);
        }
        let mode = almacen::read_int(&event.entity.nbt, crate::rscfg::K_RS).clamp(0, 2);
        let mut data = vec![ok, cards, fallback, mode];
        data.extend(slots);
        if edited {
            event.entity.data = data;
        } else {
            put_data(event, data);
        }
    }
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let dim = host.dimension().to_string();
        if !check_at(host, event.context.player, &dim, event.context.pos, PERM_SECURITY) {
            return;
        }
        // RS 3.5's redstone mode side button.
        if crate::rscfg::handle(event.context.id, &mut event.entity.nbt) {
            if event.entity.data.len() > 3 {
                event.entity.data[3] = almacen::read_int(&event.entity.nbt, crate::rscfg::K_RS).clamp(0, 2);
            }
            bump_parts();
        }
    }
    fn screen(&self, _h: &dyn Host, _e: &mut ScreenEvent<'_>) -> Option<Screen> {
        let slots = (0..SECURITY_SLOTS).map(|i| {
            let p = sec_slot_pos(i);
            Some([TXS_X + p[0], p[1]])
        });
        Some(Screen {
            width: TXS_X + SEC_W,
            height: SEC_H,
            slots: crate::slots_of(slots.collect()),
            inventory_y: SEC_INV_Y,
            inventory_x: TXS_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
            ..Default::default()
        })
    }
    fn screen_draw(&self, _h: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = [event.origin[0] + TXS_X, event.origin[1]];
        let d = event.data;
        if let Ok(mut seen) = SEC_SEEN.lock() {
            *seen = d.to_vec();
        }
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        crate::rscfg::button(draw, o, crate::rscfg::side(0), crate::rscfg::IC_RS[g(3).clamp(0, 2) as usize]);
        if !draw.sprite(SEC_TEX, [0.0, 0.0, SEC_W, SEC_H], [o[0], o[1], SEC_W, SEC_H], None) {
            machine_frame(draw, o, 176.0, SEC_H, "");
            for i in 0..SECURITY_SLOTS {
                let p = sec_slot_pos(i);
                draw_slot(draw, o[0] + p[0], o[1] + p[1]);
            }
            player_slots(draw, [o[0], o[1] + SEC_INV_Y - 84.0]);
        }
        crate::rscfg::title(draw, o, tr!("rsh.security_manager"));
        crate::rscfg::inventory_label(draw, o, 59.0);
    }
    fn screen_click(&self, _h: &dyn ClientHost, e: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [e.at[0] - TXS_X, e.at[1]];
        inside_rect(crate::rscfg::side(0), at).then(|| crate::rscfg::with_right(crate::rscfg::B_RS, e.right))
    }
    fn screen_tooltip(&self, _h: &dyn ClientHost, e: &mut ScreenTooltipEvent<'_>) {
        let at = [e.at[0] - TXS_X, e.at[1]];
        let d = e.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        if inside_rect(crate::rscfg::side(0), at) {
            e.lines.extend(crate::rscfg::redstone_tip(g(3)));
            e.lines.push(format!("§8{}", tr!("rsh.security_manager_redstone_help")));
            return;
        }
        let p = sec_slot_pos(FALLBACK_SLOT);
        if inside_rect([p[0] - 1.0, p[1] - 1.0, 18.0, 18.0], at) && d.get(SD_SLOTS + FALLBACK_SLOT).copied().unwrap_or(-1) < 0 {
            e.lines.push(tr!("rsh.fallback_security_card_slot_hint").into());
            e.lines.push(format!("§8{}", tr!("rsh.no_fallback_security_card_consequence")));
        }
    }
}

/// Tarjeta de seguridad: clic derecho al aire la pone a tu nombre.
pub struct SecurityCard;

#[mod_api::horizon_part]
impl ItemPart for SecurityCard {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        let name = player.name(&*host).unwrap_or_default();
        let mut data = crate::autocraft::custom_data(event.stack).unwrap_or_default();
        data.insert(OWNER_KEY.into(), Tag::String(uuid_str(event.player).as_str().into()));
        data.insert(OWNER_NAME.into(), Tag::String(name.as_str().into()));
        let mut patch = Compound::new();
        patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
        let mut s = event.stack.clone();
        s.apply_components(&patch).ok()?;
        let slot = match event.hand {
            Hand::Off => 40,
            _ => player.selected_slot(&*host)? as u32,
        };
        let _ = player.set_inventory_slot(host, slot, Some(s));
        Some(InteractionResult::SuccessServer)
    }
}

/// 1.46.0: «Permisos: Insertar, Extraer…» of a card.
pub fn perm_line(mask: i32) -> String {
    let on: Vec<&str> = (0..6).filter(|&i| mask & PERMS[i] != 0).map(perm_name).collect();
    if on.is_empty() { tr!("rsh.no_permissions").into() } else { tr!("rsh.permissions", on.join(", ")) }
}

/// The tooltips of the cards.
pub fn tooltip(stack: &ItemStack, id: &str) -> Vec<String> {
    match id {
        SECURITY_CARD => {
            let mut v = match card_owner(stack) {
                Some((_, n)) => vec![tr!("rsh.owner", if n.is_empty() { tr!("rsh.a_player").into() } else { n })],
                None => vec![tr!("rsh.right_click_bind_it_to_yourself").into(), tr!("rsh.and_put_it_in_the_security_manager").into()],
            };
            v.push(perm_line(card_mask(stack)));
            v
        }
        FALLBACK_SECURITY_CARD => vec![tr!("rsh.in_the_security_manager_for_anyone_witho").into(), perm_line(card_mask(stack))],
        CONFIGURATION_CARD => vec![tr!("rsh.shift_right_click_a_port_copy").into(), tr!("rsh.right_click_another_paste_filter_and_mod").into()],
        RANGE_UPGRADE => vec![tr!("rsh.range_upgrade_tip").into()],
        CREATIVE_RANGE_UPGRADE => vec![tr!("rsh.range_upgrade_tip_creative").into()],
        REGULATOR_UPGRADE => vec![tr!("rsh.in_an_exporter_only_fills_up_to").into(), tr!("rsh.one_stack_of_each_filtered_item").into()],
        AUTOCRAFTING_UPGRADE => vec![tr!("rsh.autocrafting_upgrade_tip_1").into(), tr!("rsh.autocrafting_upgrade_tip_2").into()],
        WIRELESS_MONITOR | CREATIVE_WIRELESS_MONITOR => match red::link_of(stack) {
            Some((_, p)) => vec![tr!("rsh.linked_to_the_network_at", p[0], p[1], p[2]), tr!("rsh.right_click_opens_the_autocrafting_monit").into()],
            None => vec![tr!("rsh.not_linked").into(), tr!("rsh.shift_right_click_a_network_block").into()],
        },
        NETWORK_CARD => match red::link_of(stack) {
            Some((_, p)) => vec![tr!("rsh.receiver_at", p[0], p[1], p[2]), tr!("rsh.put_it_in_the_network_transmitter").into()],
            None => vec![tr!("rsh.right_click_a_network_receiver").into(), tr!("rsh.and_put_it_in_the_network_transmitter").into()],
        },
        _ => Vec::new(),
    }
}

// ----------------------------------------------------------------- Interfaz de discos

pub const DISK_IF_MENU: &str = "refined_storage_horizon:interfaz_discos";
pub fn disk_interface_container() -> ModContainer {
    container(12, DISK_IF_MENU)
}
/// Items (or millibuckets) it moves each half second.
const DISK_IF_RATE: u64 = 64;

/// 2.1.3: which path of the Disk Interface a disc takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DiskKind {
    Items,
    Fluids,
    Other,
}

pub(crate) fn disk_if_kind(id: &str) -> DiskKind {
    if almacen::disk_capacity(id) > 0 {
        DiskKind::Items
    } else if fluidos::fluid_capacity(id) > 0 {
        DiskKind::Fluids
    } else {
        DiskKind::Other
    }
}

/// 2.1.3: the first liquid on a disc that passes the filter (its index), None when none does.
pub(crate) fn first_fluid_passing(e: &[(String, u64)], passes: impl Fn(&str) -> bool) -> Option<usize> {
    e.iter().position(|(f, n)| *n > 0 && passes(f))
}

/// Interfaz de discos (RS's Disk Interface): the discs in its 6 left slots are emptied into the
/// network and then moved to the 6 right slots.
pub struct DiskInterface;

#[mod_api::horizon_part]
impl BlockPart for DiskInterface {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        guard_break(host, event.player, event.pos)
    }
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if let Some(no) = guard_open(host, click) {
            return Some(no);
        }
        if click.side == LogicalSide::Server {
            crate::rscfg::remember_open(click.player, click.dimension.key().id().to_string(), click.pos);
        }
        None
    }
    fn state_for_placement(&self, _l: &dyn LevelHost, _e: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        bump_parts();
        None
    }
    fn affect_neighbors_after_removal(&self, _l: &dyn LevelHost, _e: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        bump_parts();
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for DiskInterface {
    fn block_entity_ticks(&self, _h: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else { return };
        let time = level.game_time(&*host).unwrap_or(0);
        if every(time, pos, 5) {
            crate::rscfg::publish_filter(&(host.dimension().to_string(), pos), &event.entity.nbt, true, time);
        }
        if !every(time, pos, 10) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let Some((level, net, time, ok)) = net_at(host, pos) else { return };
        if event.entity.items.len() < 12 {
            event.entity.items.resize(12, None);
        }
        // 2.4.2: RS 2 has 3 discs in and 3 out; what a 2.4.1 interface held in its old extra
        // slots moves to the visible ones as they free up.
        for (hidden, shown) in [(3..6, 0..3), (9..12, 6..9)] {
            for h in hidden {
                if event.entity.items[h].is_none() {
                    continue;
                }
                if let Some(j) = shown.clone().find(|&j| event.entity.items[j].is_none()) {
                    event.entity.items[j] = event.entity.items[h].take();
                }
            }
        }
        let mut moved = 0u64;
        let mut working = 0;
        // 1.43.0: RS 2's redstone mode, transfer mode and filter.
        let redstone_off = !crate::rscfg::redstone_ok(&*host, level, pos, &event.entity.nbt);
        let extract_mode = almacen::read_int(&event.entity.nbt, crate::rscfg::K_TRANSFER) != 0;
        let filter = almacen::Filter::read(&event.entity.nbt);
        let passes = |id: &str, key: Option<&str>| filter.passes(id, key);
        if ok && !redstone_off && extract_mode {
            // From the network into the disc, until it is full or nothing passes.
            for i in 0..3 {
                let Some(disk) = event.entity.items[i].clone() else { continue };
                let id = disk.item().id(&*host);
                let mut done = true;
                if almacen::disk_capacity(&id) > 0 {
                    let sources = net.sources();
                    let all = almacen::aggregate(host, level, &sources);
                    for (_, (proto, n)) in all {
                        if n == 0 || !passes(&proto.item().id(&*host), almacen::key_for(&*host, &filter, Some(&proto)).as_deref()) {
                            continue;
                        }
                        let want = n.min(DISK_IF_RATE) as u32;
                        // How many the disc takes, before taking them out.
                        let Some((_, fits)) = almacen::disk_add(&*host, &disk, &proto, want) else { continue };
                        let got = almacen::extract(host, level, &sources, &proto, fits);
                        if got == 0 {
                            continue;
                        }
                        if let Some((d, put)) = almacen::disk_add(&*host, &disk, &proto, got) {
                            event.entity.items[i] = Some(d);
                            moved += put as u64;
                            if put < got
                                && let Some(back) = almacen::keep_count(proto.clone(), got - put)
                            {
                                let _ = almacen::insert(host, level, &sources, back);
                            }
                            done = false;
                        } else if let Some(back) = almacen::keep_count(proto.clone(), got) {
                            let _ = almacen::insert(host, level, &sources, back);
                        }
                        break;
                    }
                } else if fluidos::fluid_capacity(&id) > 0 {
                    // 2.1.2: a fluid disc fills from the network too (RS 2), as the item discs.
                    let cap = fluidos::fluid_capacity(&id);
                    let mut e = fluidos::entries(&disk);
                    let all = fluidos::totals(host, level, fluidos::Store::Net(&net));
                    if let Some((f, n)) = all.into_iter().find(|(f, n)| *n > 0 && passes(f, None) && fluidos::room(cap, &e, f) > 0) {
                        let want = n.min(fluidos::room(cap, &e, &f)).min(DISK_IF_RATE * 1000);
                        let got = fluidos::extract(host, level, fluidos::Store::Net(&net), &f, want);
                        if got > 0 {
                            match e.iter_mut().find(|(k, _)| *k == f) {
                                Some(x) => x.1 += got,
                                None => e.push((f.clone(), got)),
                            }
                            match fluidos::with_entries(&disk, &e) {
                                Some(d) => {
                                    event.entity.items[i] = Some(d);
                                    moved += got / 1000;
                                    done = false;
                                }
                                None => {
                                    let _ = fluidos::insert(host, level, fluidos::Store::Net(&net), &f, got);
                                }
                            }
                        }
                    }
                }
                if done {
                    if let Some(j) = (6..9).find(|&j| event.entity.items[j].is_none()) {
                        event.entity.items[j] = event.entity.items[i].take();
                    }
                } else {
                    working += 1;
                }
                break;
            }
            if moved > 0 {
                let _ = rsnet::draw(host, level, &net, time, (moved.div_ceil(16) as u32).saturating_mul(red::COST_PER_16 as u32));
            }
        }
        if ok && !redstone_off && !extract_mode {
            for i in 0..3 {
                let Some(disk) = event.entity.items[i].clone() else { continue };
                let id = disk.item().id(&*host);
                let empty;
                // 2.1.3: only item discs take the item path (a fluid disc is a storage disc too),
                // and the disc is done only when nothing on it passes the filter.
                if disk_if_kind(&id) == DiskKind::Items {
                    match almacen::disk_first_where(&*host, &disk, |p| passes(&p.item().id(&*host), almacen::key_for(&*host, &filter, Some(p)).as_deref())) {
                        Some((key, proto, n)) => {
                            let take = n.min(DISK_IF_RATE) as u32;
                            let mut st = proto.clone();
                            let _ = st.set_count(take.min(host.max_stack_size(proto.item()).unwrap_or(64)));
                            let tried = st.count();
                            let left = almacen::insert(host, level, &net.sources(), st).map_or(0, |l| l.count());
                            let got = (tried - left) as u64;
                            if got > 0 {
                                event.entity.items[i] = almacen::disk_sub(&disk, &key, got);
                                moved += got;
                            }
                            empty = false;
                        }
                        None => empty = true,
                    }
                } else if disk_if_kind(&id) == DiskKind::Fluids {
                    let mut e = fluidos::entries(&disk);
                    match first_fluid_passing(&e, |f| passes(f, None)) {
                        Some(k) => {
                            let (f, n) = e[k].clone();
                            let got = fluidos::insert(host, level, fluidos::Store::Net(&net), &f, n.min(DISK_IF_RATE * 1000));
                            if got > 0 {
                                e[k].1 -= got;
                                event.entity.items[i] = fluidos::with_entries(&disk, &e);
                                moved += got / 1000;
                            }
                            empty = false;
                        }
                        None => empty = true,
                    }
                } else {
                    empty = true;
                }
                if empty {
                    if let Some(j) = (6..9).find(|&j| event.entity.items[j].is_none()) {
                        event.entity.items[j] = event.entity.items[i].take();
                    }
                } else {
                    working += 1;
                }
                break;
            }
            if moved > 0 {
                let _ = rsnet::draw(host, level, &net, time, (moved.div_ceil(16) as u32).saturating_mul(red::COST_PER_16 as u32));
            }
        }
        let data = vec![
            ok as i32,
            working,
            moved.min(32767) as i32,
            almacen::read_int(&event.entity.nbt, crate::rscfg::K_RS).clamp(0, 2),
            extract_mode as i32,
            // 2.3.1: bit 1 = exact.
            filter.except as i32 | (filter.exact as i32) << 1,
            redstone_off as i32,
        ];
        if event.entity.data != data {
            event.entity.data = data;
        }
    }
    fn screen(&self, _h: &dyn Host, _e: &mut ScreenEvent<'_>) -> Option<Screen> {
        // RS 3.5 DiskInterfaceScreen: 176×211 main panel (crop upgrade panel on the right),
        // shifted by TXS_X so the four left side buttons sit cleanly in bounds.
        let mut s: Vec<Option<[f32; 2]>> = (0..6)
            .map(|i| (i < 3).then(|| [TXS_X + DIF_IN_X, DIF_COL_Y + i as f32 * 18.0]))
            .collect();
        s.extend((0..6).map(|i| (i < 3).then(|| [TXS_X + DIF_OUT_X, DIF_COL_Y + i as f32 * 18.0])));
        Some(Screen {
            width: TXS_X + W,
            height: 211.0,
            slots: crate::slots_of(s),
            inventory_y: DIF_INV_Y,
            inventory_x: TXS_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
            ..Default::default()
        })
    }
    fn screen_draw(&self, _h: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = [event.origin[0] + TXS_X, event.origin[1]];
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let draw = &mut *event.draw;
        // RS 3.5 side buttons, outside on the left: redstone, transfer, filter mode, fuzzy.
        crate::rscfg::button(draw, o, DIF_RS, crate::rscfg::IC_RS[g(3).clamp(0, 2) as usize]);
        crate::rscfg::button(draw, o, DIF_TRANSFER, crate::rscfg::IC_TRANSFER[g(4).clamp(0, 1) as usize]);
        crate::rscfg::button(draw, o, DIF_MODE, crate::rscfg::IC_FILTER[(g(5) & 1) as usize]);
        crate::rscfg::exact_button(draw, o, DIF_FUZZY, if g(5) & 2 != 0 { crate::rscfg::IC_EXACT } else { crate::rscfg::IC_FUZZY });
        if !draw.sprite(DIF_TEX, [0.0, 0.0, W, 211.0], [o[0], o[1], W, 211.0], None) {
            frame(draw, o, DIF_INV_Y, tr!("rsh.disk_interface"));
            for k in 0..9 {
                draw_slot(draw, o[0] + 7.0 + 18.0 * k as f32, o[1] + DIF_FILTER[1]);
            }
            for i in 0..3 {
                draw_slot(draw, o[0] + DIF_IN_X - 1.0, o[1] + DIF_COL_Y - 1.0 + i as f32 * 18.0);
                draw_slot(draw, o[0] + DIF_OUT_X - 1.0, o[1] + DIF_COL_Y - 1.0 + i as f32 * 18.0);
            }
        } else {
            text_fit(draw, tr!("rsh.disk_interface"), [o[0] + 8.0, o[1] + 6.0], W - 16.0, DARK, false);
            draw.text(tr!("rsh.inventory"), [o[0] + 8.0, o[1] + 117.0], DARK, false);
        }
        let filter = almacen::client_touch();
        for k in 0..9 {
            let x = o[0] + 8.0 + 18.0 * k as f32;
            if let Some(key) = filter.get(k).and_then(|id| Identifier::parse(id).ok()).and_then(|i| _h.item_key(&i)) {
                draw.item(key, [x, o[1] + 20.0], 16.0);
            }
        }
        // RS 3.5 labels at (43, 45) and (115, 45).
        draw.text(tr!("rsh.disk_if_in"), [o[0] + 43.0, o[1] + 45.0], DARK, false);
        draw.text(tr!("rsh.disk_if_out"), [o[0] + 115.0, o[1] + 45.0], DARK, false);
    }
    fn screen_click(&self, _h: &dyn ClientHost, e: &mut ScreenClickEvent<'_>) -> Option<i32> {
        use crate::rscfg::{B_RS, B_TRANSFER, with_right};
        let at = [e.at[0] - TXS_X, e.at[1]];
        if inside_rect(DIF_RS, at) {
            return Some(with_right(B_RS, e.right));
        }
        if inside_rect(DIF_TRANSFER, at) {
            return Some(with_right(B_TRANSFER, e.right));
        }
        if inside_rect(DIF_MODE, at) {
            return Some(if e.right { almacen::B_FILTER_EXACT } else { almacen::B_FILTER_MODE });
        }
        if inside_rect(DIF_FUZZY, at) {
            return Some(almacen::B_FILTER_EXACT);
        }
        if inside_rect(DIF_FILTER, at) {
            return Some(almacen::B_FILTER);
        }
        None
    }
    fn screen_tooltip(&self, _h: &dyn ClientHost, e: &mut ScreenTooltipEvent<'_>) {
        let g = |i: usize| e.data.get(i).copied().unwrap_or(0);
        let at = [e.at[0] - TXS_X, e.at[1]];
        if inside_rect(DIF_RS, at) {
            e.lines.extend(crate::rscfg::redstone_tip(g(3)));
        } else if inside_rect(DIF_TRANSFER, at) {
            e.lines.push(tr!("rsh.transfer_mode").into());
            e.lines.push(if g(4) != 0 { tr!("rsh.from_the_network_fills_the_disks").into() } else { tr!("rsh.to_the_network_empties_the_disks").into() });
            e.lines.push(tr!("rsh.the_disk_moves_to_the_right_when_done").into());
        } else if inside_rect(DIF_MODE, at) {
            e.lines.extend(crate::rscfg::filter_mode_tip_packed(g(5)));
        } else if inside_rect(DIF_FUZZY, at) {
            e.lines.push(crate::rscfg::exact_line(g(5) & 2 != 0));
        } else if inside_rect(DIF_FILTER, at) {
            e.lines.push(tr!("rsh.filter_up_to_9").into());
            e.lines.extend(almacen::client_filter().iter().map(|f| format!("§7· {f}")));
            e.lines.push(tr!("rsh.which_items_it_moves_empty_all").into());
            e.lines.push(tr!("rsh.click_with_an_item_add_remove_empty_clea").into());
        }
    }
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if !crate::rscfg::handle(event.context.id, &mut event.entity.nbt) {
            crate::rscfg::handle_filter(&*host, event.context.id, &mut event.entity.nbt, event.carried.as_ref());
        }
    }
}

// RS 3.5 DiskInterfaceScreen layout (textures/gui/disk_interface.png, MIT).
const DIF_TEX: &str = "refined_storage_horizon:gui/rs/disk_interface";
const DIF_INV_Y: f32 = 129.0;
const DIF_RS: [f32; 4] = [-20.0, 6.0, 18.0, 18.0];
const DIF_TRANSFER: [f32; 4] = [-20.0, 26.0, 18.0, 18.0];
const DIF_MODE: [f32; 4] = [-20.0, 46.0, 18.0, 18.0];
const DIF_FUZZY: [f32; 4] = [-20.0, 66.0, 18.0, 18.0];
const DIF_FILTER: [f32; 4] = [7.0, 19.0, 162.0, 18.0];
const DIF_IN_X: f32 = 44.0;
const DIF_OUT_X: f32 = 116.0;
const DIF_COL_Y: f32 = 57.0;

// ----------------------------------------------------------------- Monitor de almacenamiento

pub const MONITOR_MENU: &str = "refined_storage_horizon:monitor_almacen";
pub fn monitor_container() -> ModContainer {
    container(1, MONITOR_MENU)
}
const MON_KEY: &str = "ayudantes_monitor_item";
const VIS_ITEM: &str = "vis_item";
const VIS_COUNT: &str = "vis_cantidad";
const MB_SET: i32 = 1;
const MB_TAKE1: i32 = 2;
const MB_TAKE64: i32 = 3;
// 2.6.5: RS 3.5's StorageMonitorScreen: 176 × 137 (`storage_monitor.png`), the filter slot at
// (80, 20), the inventory at 55 («Inventory» at 43), the redstone mode and fuzzy mode side
// buttons. Extracting is done on the block, as RS: left click a stack, Shift + left click one.
const MON_TEX: &str = "refined_storage_horizon:gui/rs/storage_monitor";
const MON_GHOST: [f32; 4] = [79.0, 19.0, 18.0, 18.0];
const MON_DATA_EXACT: usize = 3;
const MON_DATA_RS: usize = 4;

fn mon_item(host: &dyn Host, nbt: &Compound) -> Option<ItemStack> {
    match nbt.get(&MON_KEY.into()) {
        Some(Tag::Compound(c)) => ItemStack::from_nbt(host, c),
        _ => None,
    }
}

fn mon_exact(nbt: &Compound) -> bool {
    almacen::read_int(nbt, almacen::FILTER_EXACT_KEY) != 0
}

fn mon_matches(host: &dyn Host, a: &ItemStack, b: &ItemStack, exact: bool) -> bool {
    if exact {
        almacen::stack_key(host, a) == almacen::stack_key(host, b)
    } else {
        a.item().id(host) == b.item().id(host)
    }
}

fn mon_count(host: &mut dyn ServerHost, level: LevelRef, sources: &[almacen::Source], item: &ItemStack, exact: bool) -> u64 {
    let all = almacen::aggregate(host, level, sources);
    if exact {
        almacen::stack_key(&*host, item).and_then(|k| all.get(&k).map(|v| v.1)).unwrap_or(0)
    } else {
        let id = item.item().id(&*host);
        all.values().filter(|(p, _)| p.item().id(&*host) == id).map(|(_, n)| *n).sum()
    }
}

/// Monitor de almacenamiento: shows on its front how many of one item the network holds; its
/// screen sets the item (click the box with it) and takes 1 or 64.
pub struct StorageMonitor;

#[mod_api::horizon_part]
impl BlockPart for StorageMonitor {
    /// 2.1.3: RS 2's insert: a right click with the item it shows puts the held stack into the
    /// network (with the «Insertar» permission).
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let held = click.stack.filter(|s| s.count() > 0)?.clone();
        let dim = click.dimension.key().id().to_string();
        let level = host.level(&dim)?;
        let entity = host.block_entity(level, click.pos)?;
        let saved = entity.data(&*host).unwrap_or_default();
        let shown = mon_item(&*host, &saved)?;
        if !mon_matches(&*host, &shown, &held, mon_exact(&saved)) {
            return None;
        }
        if click.side != LogicalSide::Server {
            return Some(InteractionResult::Success);
        }
        if !check_at(host, click.player, &dim, click.pos, PERM_INSERT) {
            return Some(InteractionResult::Consume);
        }
        let time = level.game_time(&*host).unwrap_or(0);
        let net = rsnet::network(&*host, level, &dim, click.pos, time);
        if !(rsnet::active(&net, time) && rsnet::problem(&net, time).is_none()) {
            return Some(InteractionResult::Consume);
        }
        let player = host.player(click.player)?;
        let slot = match click.hand {
            Hand::Off => 40,
            _ => player.selected_slot(&*host)? as u32,
        };
        let tried = held.count();
        let left = almacen::insert(host, level, &net.sources(), held);
        let put = tried - left.as_ref().map_or(0, |l| l.count());
        if put > 0 {
            let _ = player.set_inventory_slot(host, slot, left);
            let _ = rsnet::draw(host, level, &net, time, (put.div_ceil(16)).saturating_mul(red::COST_PER_16 as u32));
        }
        Some(InteractionResult::SuccessServer)
    }
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        guard_break(host, event.player, event.pos)
    }
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        guard_open(host, event.click)
    }
    fn state_for_placement(&self, _l: &dyn LevelHost, _e: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        bump_parts();
        None
    }
    fn affect_neighbors_after_removal(&self, _l: &dyn LevelHost, _e: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        bump_parts();
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for StorageMonitor {
    fn block_entity_ticks(&self, _h: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else { return };
        let time = level.game_time(&*host).unwrap_or(0);
        if !every(time, pos, 20) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let Some((level, net, _, ok)) = net_at(host, pos) else { return };
        // 2.6.5: RS 3.5's redstone mode: an inactive monitor shows nothing.
        let ok = ok && crate::rscfg::redstone_ok(&*host, level, pos, &event.entity.nbt);
        let item = mon_item(&*host, &event.entity.nbt);
        let exact = mon_exact(&event.entity.nbt);
        let count = match (&item, ok) {
            (Some(it), true) => mon_count(host, level, &net.sources(), it, exact),
            _ => 0,
        };
        let mut data = vec![0i32; crate::menu::DATA_FILTER_ID + crate::menu::FILTER_ID_SLOTS];
        data[0] = ok as i32;
        data[1] = (count >> 15).min(32767) as i32;
        data[2] = (count & 0x7FFF) as i32;
        data[MON_DATA_EXACT] = exact as i32;
        data[MON_DATA_RS] = almacen::read_int(&event.entity.nbt, crate::rscfg::K_RS).clamp(0, 2);
        let id = item.as_ref().map(|s| s.item().id(&*host));
        for (i, v) in crate::menu::pack_id(id.as_deref()).into_iter().enumerate() {
            data[crate::menu::DATA_FILTER_ID + i] = v;
        }
        let old = match event.entity.nbt.get(&VIS_COUNT.into()) {
            Some(Tag::Long(v)) => *v,
            _ => -1,
        };
        let mut changed = false;
        if old != count as i64 {
            event.entity.nbt.insert(VIS_COUNT.into(), Tag::Long(count as i64));
            changed = true;
        }
        if event.entity.data != data {
            event.entity.data = data;
            changed = true;
        }
        if changed {
            host.block_entity_sync(pos);
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        if let Some(t) = event.entity.nbt.get(&MON_KEY.into()) {
            c.insert(VIS_ITEM.into(), t.clone());
        }
        if let Some(t) = event.entity.nbt.get(&VIS_COUNT.into()) {
            c.insert(VIS_COUNT.into(), t.clone());
        }
        Some(c)
    }
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(Tag::Compound(c)) = event.entity.nbt.get(&VIS_ITEM.into()) else { return };
        let Some(stack) = ItemStack::from_nbt(host, c) else { return };
        let count = match event.entity.nbt.get(&VIS_COUNT.into()) {
            Some(Tag::Long(v)) => *v,
            _ => 0,
        };
        let facing = event.state.property(&host.block_states(), "facing").ok().flatten().unwrap_or("north").to_string();
        let deg = match facing.as_str() {
            "east" => -90.0,
            "south" => 180.0,
            "west" => 90.0,
            _ => 0.0,
        };
        let draw = &mut *event.draw;
        draw.push();
        if deg != 0.0 {
            draw.rotate_about([0.0, 1.0, 0.0], deg, [0.5, 0.5, 0.5]);
        }
        // The item on the front face (north), then its count under it.
        draw.push();
        draw.translate([0.5, 0.58, -0.01]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0, 0.0, 0.0]);
        draw.scale([0.45, 0.45, 0.02]);
        let _ = draw.item(&stack, ItemDisplayContext::Gui, None, 0);
        draw.pop();
        draw.push();
        draw.translate([0.5, 0.28, -0.012]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0, 0.0, 0.0]);
        // 1.30.0: the count read mirrored on the front (x was flipped twice: the 180° turn and a
        // negative x scale); only y is flipped now, as vanilla's signs draw their text.
        draw.scale([0.012, -0.012, 0.012]);
        let text = Text::literal(&short_count(count));
        let w = draw.text_width(&text).unwrap_or(0.0);
        let _ = draw.text(&text, [-w / 2.0, 0.0], 0xFFFFFF, true, None);
        draw.pop();
        draw.pop();
    }
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let pos = event.context.pos;
        match event.context.id {
            MB_SET => {
                match event.carried.as_ref().filter(|s| s.count() > 0) {
                    Some(s) => {
                        let mut one = s.clone();
                        let _ = one.set_count(1);
                        if let Some(n) = one.to_nbt(&*host) {
                            event.entity.nbt.insert(MON_KEY.into(), Tag::Compound(n));
                        }
                    }
                    None => {
                        event.entity.nbt.remove(&MON_KEY.into());
                    }
                }
                host.block_entity_sync(pos);
            }
            MB_TAKE1 | MB_TAKE64 => {
                let Some(proto) = mon_item(&*host, &event.entity.nbt) else { return };
                let want = if event.context.id == MB_TAKE1 { 1 } else { host.max_stack_size(proto.item()).unwrap_or(64).min(64) };
                let same = match event.carried.as_ref() {
                    None => true,
                    Some(c) => c.count() == 0 || (almacen::stack_key(&*host, c) == almacen::stack_key(&*host, &proto)),
                };
                if !same {
                    return;
                }
                let have = event.carried.as_ref().map_or(0, |c| c.count());
                let room = host.max_stack_size(proto.item()).unwrap_or(64).saturating_sub(have).min(want);
                if room == 0 {
                    return;
                }
                let dim = host.dimension().to_string();
                if !check_at(host, event.context.player, &dim, pos, PERM_EXTRACT) {
                    return;
                }
                let Some((level, net, time, ok)) = net_at(host, pos) else { return };
                if !ok {
                    return;
                }
                let got = almacen::extract(host, level, &net.sources(), &proto, room);
                if got > 0 {
                    let mut st = proto.clone();
                    let _ = st.set_count(have + got);
                    *event.carried = Some(st);
                    let _ = rsnet::draw(host, level, &net, time, red::COST_PER_16 as u32);
                }
            }
            almacen::B_FILTER_EXACT => {
                almacen::toggle_exact(&mut event.entity.nbt);
                host.block_entity_sync(pos);
            }
            id => {
                if crate::rscfg::handle(id, &mut event.entity.nbt) {
                    host.block_entity_sync(pos);
                }
            }
        }
    }
    fn screen(&self, _h: &dyn Host, _e: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: TXS_X + W,
            height: TXS_H,
            slots: crate::slots_of(vec![None]),
            inventory_y: TXS_INV_Y,
            inventory_x: TXS_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
            ..Default::default()
        })
    }
    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let o = [event.origin[0] + TXS_X, event.origin[1]];
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let exact = g(MON_DATA_EXACT) != 0;
        let item = crate::menu::unpack_id(d).and_then(|id| Identifier::parse(&id).ok()).and_then(|i| host.item_key(&i));
        let draw = &mut *event.draw;
        crate::rscfg::button(draw, o, crate::rscfg::side(0), crate::rscfg::IC_RS[g(MON_DATA_RS).clamp(0, 2) as usize]);
        crate::rscfg::exact_button(draw, o, crate::rscfg::side(1), if exact { crate::rscfg::IC_EXACT } else { crate::rscfg::IC_FUZZY });
        if !draw.sprite(MON_TEX, [0.0, 0.0, W, TXS_H], [o[0], o[1], W, TXS_H], None) {
            frame(draw, o, TXS_INV_Y, "");
            draw_slot(draw, o[0] + MON_GHOST[0] + 1.0, o[1] + MON_GHOST[1] + 1.0);
        }
        crate::rscfg::title(draw, o, tr!("rsh.storage_monitor"));
        crate::rscfg::inventory_label(draw, o, 43.0);
        if let Some(k) = item {
            draw.item(k, [o[0] + MON_GHOST[0] + 1.0, o[1] + MON_GHOST[1] + 1.0], 16.0);
        }
    }
    fn screen_click(&self, _h: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [event.at[0] - TXS_X, event.at[1]];
        if inside_rect(crate::rscfg::side(0), at) {
            return Some(crate::rscfg::with_right(crate::rscfg::B_RS, event.right));
        }
        if inside_rect(crate::rscfg::side(1), at) {
            return Some(almacen::B_FILTER_EXACT);
        }
        if inside_rect(MON_GHOST, at) {
            return Some(MB_SET);
        }
        None
    }
    fn screen_tooltip(&self, _h: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let at = [event.at[0] - TXS_X, event.at[1]];
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let exact = g(MON_DATA_EXACT) != 0;
        if inside_rect(crate::rscfg::side(0), at) {
            event.lines.extend(crate::rscfg::redstone_tip(g(MON_DATA_RS)));
        } else if inside_rect(crate::rscfg::side(1), at) {
            event.lines.push(tr!("rsh.filter_components").into());
            event.lines.push(crate::rscfg::exact_line(exact));
        } else if inside_rect(MON_GHOST, at) {
            if crate::menu::unpack_id(d).is_some() {
                let n = ((g(1) as u64) << 15) | g(2) as u64;
                event.lines.push(tr!("rsh.in_the_network", n));
                if g(0) == 0 {
                    event.lines.push(format!("§c{}", tr!("rsh.the_network_is_not_working")));
                }
                event.lines.push(format!("§8{}", tr!("rsh.click_to_clear")));
            } else {
                event.lines.push(tr!("rsh.empty_filter").into());
                event.lines.push(format!("§8{}", tr!("rsh.storage_monitor_filter_help")));
            }
        }
    }
}

/// 2.6.5: RS 3.5's extraction on the Storage Monitor's front: left click takes a stack of what
/// it shows, Shift + left click one, into the player's inventory (with the «Extract»
/// permission). True when the click was on a monitor's front with something to show (the
/// block then is not dug: it breaks from its other faces).
pub fn monitor_left_click(host: &mut dyn ServerHost, pos: [i32; 3], face: [i32; 3]) -> bool {
    let Some(player) = host.players().acting_player() else { return false };
    let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
    let Some(level) = host.level(&dim) else { return false };
    let Some(b) = level.block(&*host, pos) else { return false };
    if rsnet::canon(&b.id(&*host)) != STORAGE_MONITOR {
        return false;
    }
    let facing = level.block_property(&*host, pos, "facing").unwrap_or_default();
    let front = match facing.as_str() {
        "south" => [0, 0, 1],
        "east" => [1, 0, 0],
        "west" => [-1, 0, 0],
        "up" => [0, 1, 0],
        "down" => [0, -1, 0],
        _ => [0, 0, -1],
    };
    if face != front {
        return false;
    }
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let saved = entity.data(&*host).unwrap_or_default();
    let Some(proto) = mon_item(&*host, &saved) else { return false };
    let who = player.uuid();
    if !check_at(host, who, &dim, pos, PERM_EXTRACT) {
        return true;
    }
    if !crate::rscfg::redstone_ok(&*host, level, pos, &saved) {
        return true;
    }
    let time = level.game_time(&*host).unwrap_or(0);
    let net = rsnet::network(&*host, level, &dim, pos, time);
    if !(rsnet::active(&net, time) && rsnet::problem(&net, time).is_none()) {
        return true;
    }
    let want = if red::sneaking(&*host, player) { 1 } else { host.max_stack_size(proto.item()).unwrap_or(64).max(1) };
    let got = almacen::extract(host, level, &net.sources(), &proto, want);
    if got > 0 {
        let mut st = proto.clone();
        let _ = st.set_count(got);
        if player.give_stack(host, st.clone()).is_err() {
            let _ = level.pop_resource(host, pos, st);
        }
        let _ = rsnet::draw(host, level, &net, time, (got.div_ceil(16)).saturating_mul(red::COST_PER_16 as u32));
    }
    true
}

fn short_count(n: i64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 10_000 {
        // 2.2.0: RS 2's capital K, as the grid.
        format!("{}K", n / 1000)
    } else {
        n.to_string()
    }
}

// ----------------------------------------------------------------- Gestor de autofabricación

pub const MANAGER_MENU: &str = "refined_storage_horizon:gestor_autocrafteo";
pub fn manager_container() -> ModContainer {
    container(1, MANAGER_MENU)
}
/// 1.34.0: RS 2's Autocrafter Manager: every Autofabricador of the network as a name row and
/// a row of its 9 pattern slots; a click with a pattern puts it in, an empty hand takes it out.
/// The list scrolls by the bar on the right (a row at a time).
const MAN_TEX: &str = "refined_storage_horizon:gui/rs/autocrafter_manager";
const MAN_NAME_TEX: &str = "refined_storage_horizon:gui/rs/autocrafter_name";
const MAN_W: f32 = 193.0;
/// 2.1.5: the side buttons live in 0..22 of the screen (as the Grid's), so their clicks land
/// inside it; the panel itself starts here.
const MAN_X: f32 = 24.0;
const MAN_H: f32 = 172.0;
const MAN_LIST: [f32; 4] = [7.0, 19.0, 162.0, 54.0];
const MAN_BAR: [f32; 4] = [174.0, 20.0, 12.0, 52.0];
const MAN_VIS: usize = 3;
const MAN_VIEW_KEY: &str = "man_vista";
const MAN_VIEW_BTN: [f32; 4] = [-20.0, 6.0, 18.0, 18.0];
const MB_MAN_VIEW: i32 = 930;

/// 1.43.0: the autocrafters RS 2's manager lists for a view type: 0 visible ones, 1 those
/// with a free pattern slot, 2 all.
fn man_crafters(host: &dyn Host, level: LevelRef, net: &rsnet::Net, view: i32) -> Vec<[i32; 3]> {
    net.shape
        .crafters
        .iter()
        .copied()
        .filter(|&c| match view {
            0 => crate::autocraft::crafter_visible(&(net.dim.clone(), c)),
            1 => host.block_entity(level, c).is_some_and(|e| (0..crate::autocraft::SLOTS).any(|k| almacen::be_slot(host, e, k).is_none())),
            _ => true,
        })
        .collect()
}
const MB_MAN_SLOT: i32 = 10_000;
const MAN_SEARCH: [f32; 4] = [94.0, 5.0, 76.0, 12.0];
const MAN_MODE_BTN: [f32; 4] = [-20.0, 26.0, 18.0, 18.0];


/// Gestor de autofabricación (RS's Autocrafter Manager).
pub struct AutocrafterManager;

#[mod_api::horizon_part]
impl BlockPart for AutocrafterManager {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        guard_break(host, event.player, event.pos)
    }
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        if let Some(no) = guard_open(host, click) {
            return Some(no);
        }
        if click.side == LogicalSide::Server {
            crate::rscfg::remember_open(click.player, click.dimension.key().id().to_string(), click.pos);
        }
        None
    }
    fn state_for_placement(&self, _l: &dyn LevelHost, _e: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        bump_parts();
        None
    }
    fn affect_neighbors_after_removal(&self, _l: &dyn LevelHost, _e: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        bump_parts();
    }
}

// 1.44.0: the manager's list travels as the panels' list (items + a status text), so every
// autocrafter and its nine patterns reach the screen, searched and scrolled there as RS 2.
const REC: char = '\u{1e}';
const FLD: char = '\u{1f}';

/// One autocrafter as the manager's screen reads it.
struct ManRow {
    ci: usize,
    name: String,
    slots: Vec<Option<(ItemStack, String, Vec<String>)>>,
}

#[derive(Default)]
struct ManClient {
    search: String,
    focused: bool,
    mode: u8,
    scroll: usize,
    names: HashMap<String, String>,
}

static MAN_CLIENT: Mutex<Option<ManClient>> = Mutex::new(None);

fn man_client<R>(f: impl FnOnce(&mut ManClient) -> R) -> R {
    almacen::with(&MAN_CLIENT, f)
}

pub fn manager_closed() {
    man_client(|c| {
        c.focused = false;
        c.scroll = 0;
    });
}

fn id_name(host: &dyn ClientHost, id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    if let Some(n) = man_client(|c| c.names.get(id).cloned()) {
        return n;
    }
    let n = Identifier::parse(id)
        .ok()
        .and_then(|i| host.item_key(&i))
        .and_then(|k| ItemStack::new(k, 1))
        .map(|st| host.hover_name(&st))
        .unwrap_or_default();
    man_client(|c| {
        if c.names.len() > 2048 {
            c.names.clear();
        }
        c.names.insert(id.to_string(), n.clone());
    });
    n
}

/// The rows received, filtered by the search and its mode (0 all, 1 inputs, 2 outputs, 3 names).
fn man_rows(host: &dyn ClientHost) -> Vec<ManRow> {
    let (entries, status) = almacen::client_rows();
    let by: HashMap<u32, (ItemStack, String)> = entries.into_iter().map(|(st, n, i)| (i, (st, n))).collect();
    let (q, mode) = man_client(|c| (c.search.trim().to_lowercase(), c.mode));
    let mut out = Vec::new();
    for rec in status.split(REC).filter(|r| !r.is_empty()) {
        let f: Vec<&str> = rec.split(FLD).collect();
        if f.len() < 3 {
            continue;
        }
        let typed = f[0].to_string();
        let name = if !typed.is_empty() {
            typed
        } else {
            let n = id_name(host, f[1]);
            if n.is_empty() { tr!("rsh.autocrafter").to_string() } else { n }
        };
        let ci: usize = f[2].parse().unwrap_or(usize::MAX);
        let mut slots = Vec::new();
        for k in 0..crate::autocraft::SLOTS {
            let cell = f.get(3 + k).copied().unwrap_or("");
            let mut parts = cell.splitn(2, ';');
            let idx = parts.next().and_then(|x| x.parse::<u32>().ok());
            let ins: Vec<String> = parts.next().unwrap_or("").split(',').filter(|x| !x.is_empty()).map(|x| id_name(host, x)).collect();
            slots.push(idx.and_then(|i| by.get(&i).cloned()).map(|(st, n)| (st, n, ins)));
        }
        if !q.is_empty() {
            let hit = |t: &str| t.to_lowercase().contains(&q);
            let names = hit(&name);
            let outs = slots.iter().flatten().any(|(_, n, _)| hit(n));
            let ins = slots.iter().flatten().any(|(_, _, i)| i.iter().any(|x| hit(x)));
            let ok = match mode {
                1 => ins,
                2 => outs,
                3 => names,
                _ => names || outs || ins,
            };
            if !ok {
                continue;
            }
        }
        out.push(ManRow { ci, name, slots });
    }
    out
}

pub fn manager_char(c: char) -> bool {
    man_client(|m| {
        if !m.focused {
            return false;
        }
        if !c.is_control() && m.search.chars().count() < 40 {
            m.search.push(c);
            m.scroll = 0;
        }
        true
    })
}

pub fn manager_key(key: &str) -> bool {
    let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
    man_client(|m| {
        if !m.focused {
            return false;
        }
        match name {
            "escape" | "enter" | "keypad.enter" | "tab" => m.focused = false,
            "backspace" => {
                m.search.pop();
                m.scroll = 0;
            }
            _ => {}
        }
        true
    })
}

pub fn manager_scroll(host: &dyn ClientHost, amount: f64) -> bool {
    let lines = man_rows(host).len() * 2;
    let max = lines.saturating_sub(MAN_VIS);
    man_client(|m| {
        if amount > 0.0 {
            m.scroll = m.scroll.saturating_sub(1);
        } else if amount < 0.0 {
            m.scroll = (m.scroll + 1).min(max);
        }
    });
    true
}

#[mod_api::horizon_part]
impl BlockEntityPart for AutocrafterManager {
    fn block_entity_ticks(&self, _h: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else { return };
        let time = level.game_time(&*host).unwrap_or(0);
        if !every(time, pos, 5) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let Some((level, net, _, ok)) = net_at(host, pos) else { return };
        let view = almacen::read_int(&event.entity.nbt, MAN_VIEW_KEY).clamp(0, 2);
        let crafters = man_crafters(host, level, &net, view);
        let mut items: Vec<almacen::Listed> = Vec::new();
        let mut recs: Vec<String> = Vec::new();
        let mut total = 0;
        for (ci, &c) in crafters.iter().enumerate() {
            let (name, faced) = crate::autocraft::crafter_label(&*host, level, c);
            let mut f = vec![name.replace([REC, FLD], " "), faced.unwrap_or_default(), ci.to_string()];
            let e = host.block_entity(level, c);
            for k in 0..crate::autocraft::SLOTS {
                let Some(st) = e.and_then(|e| almacen::be_slot(&*host, e, k)) else {
                    f.push(String::new());
                    continue;
                };
                total += 1;
                let (proto, ins) = match crate::autocraft::read_pattern(&*host, &st) {
                    Some(p) => (p.proto_out(), p.inputs.iter().flatten().map(|i| i.item().id(&*host)).collect::<Vec<_>>().join(",")),
                    None => (st.clone(), String::new()),
                };
                match almacen::stack_key(&*host, &proto) {
                    Some(key) => {
                        f.push(format!("{};{ins}", items.len()));
                        items.push(almacen::Listed { key, proto, count: 1, craft: false });
                    }
                    None => f.push(String::new()),
                }
            }
            recs.push(f.join(&FLD.to_string()));
        }
        let status = recs.join(&REC.to_string());
        let version = almacen::version_of(std::iter::once(status.as_str()));
        let listing = almacen::Listing { version, power: ok, items, filter: Vec::new(), output: String::new(), status };
        almacen::with(&almacen::LISTINGS, |m| {
            m.insert((dim.clone(), pos), listing);
        });
        let mut data = vec![ok as i32, crafters.len().min(32767) as i32, total.min(32767), 0, 0, view];
        data.resize(27, 0);
        put_data(event, data);
    }
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let pos = event.context.pos;
        let id = event.context.id;
        if id == MB_MAN_VIEW || id == MB_MAN_VIEW + crate::rscfg::RIGHT {
            let v = almacen::read_int(&event.entity.nbt, MAN_VIEW_KEY).rem_euclid(3);
            let n = if id == MB_MAN_VIEW { (v + 1) % 3 } else { (v + 2) % 3 };
            event.entity.nbt.insert(MAN_VIEW_KEY.into(), Tag::Int(n));
            return;
        }
        let Some((level, net, _, _)) = net_at(host, pos) else { return };
        let view = almacen::read_int(&event.entity.nbt, MAN_VIEW_KEY).clamp(0, 2);
        let crafters = man_crafters(host, level, &net, view);
        if !(MB_MAN_SLOT..MB_MAN_SLOT + (crafters.len() * 9) as i32).contains(&id) {
            return;
        }
        let i = (id - MB_MAN_SLOT) as usize;
        let k = i % 9;
        if k >= crate::autocraft::SLOTS {
            return;
        }
        let Some(&c) = crafters.get(i / 9) else { return };
        let Some(e) = host.block_entity(level, c) else { return };
        let inside = almacen::be_slot(&*host, e, k);
        let carried = event.carried.clone().filter(|s| s.count() > 0);
        match carried {
            Some(st) => {
                let pid = st.item().id(&*host);
                if pid != crate::autocraft::PATTERN_ENCODED && pid != crate::autocraft::PATTERN_PROCESSING {
                    return;
                }
                if inside.is_some() && st.count() > 1 {
                    return;
                }
                let one = almacen::keep_count(st.clone(), 1);
                if almacen::be_set(host, e, k, one) {
                    *event.carried = if inside.is_some() { inside } else { almacen::keep_count(st.clone(), st.count() - 1) };
                }
            }
            None => {
                if inside.is_some() && almacen::be_set(host, e, k, None) {
                    *event.carried = inside;
                }
            }
        }
    }
    fn screen(&self, _h: &dyn Host, _e: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen { width: MAN_X + MAN_W, height: MAN_H, slots: vec![None], inventory_y: 90.0, inventory_x: MAN_X + 8.0, own_labels: true, own_background: true, recipe_book: None, recipe_book_toggle: None, ..Default::default() })
    }
    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let _ = almacen::client_touch();
        let o = [event.origin[0] + MAN_X, event.origin[1]];
        let d = event.data;
        let g = |i: usize| d.get(i).copied().unwrap_or(0);
        let rows = man_rows(host);
        let draw = &mut *event.draw;
        let (search, focused, mode, scroll) = man_client(|c| {
            let max = (rows.len() * 2).saturating_sub(MAN_VIS);
            c.scroll = c.scroll.min(max);
            (c.search.clone(), c.focused, c.mode, c.scroll)
        });
        crate::rscfg::button(draw, o, MAN_VIEW_BTN, 52 + g(5).clamp(0, 2) as u8);
        crate::rscfg::button(draw, o, MAN_MODE_BTN, 48 + mode.min(3));
        if !draw.sprite(MAN_TEX, [0.0, 0.0, MAN_W, MAN_H], [o[0], o[1], MAN_W, MAN_H], None) {
            machine_frame(draw, o, MAN_W, MAN_H, "");
            draw_inset(draw, [o[0] + MAN_LIST[0], o[1] + MAN_LIST[1], MAN_LIST[2], MAN_LIST[3]], 0xFFDB_DBDB);
            draw_inset(draw, [o[0] + MAN_SEARCH[0], o[1] + MAN_SEARCH[1], MAN_SEARCH[2], MAN_SEARCH[3]], 0xFF8B_8B8B);
            player_slots(draw, [o[0], o[1] + 90.0 - 84.0]);
        }
        text_fit(draw, tr!("rsh.autocrafter_manager"), [o[0] + 7.0, o[1] + 6.0], MAN_SEARCH[0] - 10.0, DARK, false);
        let shown = if focused { format!("{search}_") } else { search.clone() };
        text_fit(draw, &shown, [o[0] + MAN_SEARCH[0] + 2.0, o[1] + MAN_SEARCH[1] + 2.0], MAN_SEARCH[2] - 4.0, 0xFFFF_FFFF, false);
        draw.text(tr!("rsh.inventory"), [o[0] + 8.0, o[1] + 79.0], DARK, false);
        if g(0) == 0 {
            text_fit(draw, tr!("rsh.the_network_is_not_working"), [o[0] + 10.0, o[1] + 23.0], 156.0, 0xFFB0_2020, false);
            return;
        }
        if rows.is_empty() {
            let t = if g(1) == 0 { tr!("rsh.no_autocrafters") } else { tr!("rsh.nothing_matches_the_search") };
            text_fit(draw, t, [o[0] + 10.0, o[1] + 23.0], 156.0, 0xFF60_6060, false);
        }
        // 2.1.5: the rows start inside the list's frame and are cut at its inner edge (RS 2
        // clips its list the same way), so the third row no longer draws over the frame.
        let clipped = draw.push_clip([o[0] + MAN_LIST[0], o[1] + MAN_LIST[1] + 1.0, MAN_LIST[2], MAN_LIST[3] - 2.0]).is_ok();
        for r in 0..MAN_VIS {
            let line = scroll + r;
            let Some(row) = rows.get(line / 2) else { break };
            let y = o[1] + MAN_LIST[1] + 1.0 + 18.0 * r as f32;
            if line % 2 == 0 {
                draw.sprite(MAN_NAME_TEX, [0.0, 0.0, 162.0, 18.0], [o[0] + MAN_LIST[0], y, 162.0, 18.0], None);
                text_fit(draw, &row.name, [o[0] + MAN_LIST[0] + 4.0, y + 5.0], 154.0, DARK, false);
            } else {
                for k in 0..9 {
                    let x = o[0] + MAN_LIST[0] + 18.0 * k as f32;
                    draw_slot(draw, x, y);
                    if let Some(Some((st, _, _))) = row.slots.get(k) {
                        draw.item_stack(st, [x + 1.0, y + 1.0], 16.0);
                    }
                }
            }
        }
        if clipped {
            let _ = draw.pop_clip();
        }
        let max_off = (rows.len() * 2).saturating_sub(MAN_VIS) as f32;
        let t = if max_off > 0.0 { scroll as f32 / max_off } else { 0.0 };
        let ky = o[1] + MAN_BAR[1] + t * (MAN_BAR[3] - 15.0);
        let knob = if max_off > 0.0 { "minecraft:container/creative_inventory/scroller" } else { "minecraft:container/creative_inventory/scroller_disabled" };
        if !draw.sprite(knob, [0.0, 0.0, 12.0, 15.0], [o[0] + MAN_BAR[0], ky, 12.0, 15.0], None) {
            draw_inset(draw, [o[0] + MAN_BAR[0], ky, 12.0, 15.0], if max_off > 0.0 { 0xFFC6_C6C6 } else { 0xFF9A_9A9A });
        }
    }
    fn screen_tooltip(&self, host: &dyn ClientHost, e: &mut ScreenTooltipEvent<'_>) {
        let at = [e.at[0] - MAN_X, e.at[1]];
        if inside_rect(MAN_VIEW_BTN, at) {
            let v = e.data.get(5).copied().unwrap_or(0).clamp(0, 2) as usize;
            e.lines.push(tr!("rsh.view_type_2").into());
            e.lines.push(format!("§7{}", [tr!("rsh.visible"), tr!("rsh.not_full"), tr!("rsh.all_2")][v]));
            e.lines.push(format!("§8{}", [tr!("rsh.the_autocrafters_visible_in_the_manager"), tr!("rsh.the_ones_that_still_have_free_pattern_sl"), tr!("rsh.all_autocrafters")][v]));
            return;
        }
        if inside_rect(MAN_MODE_BTN, at) {
            let m = man_client(|c| c.mode.min(3)) as usize;
            e.lines.push(tr!("rsh.search_mode").into());
            e.lines.push(format!("§7{}", [tr!("rsh.all"), tr!("rsh.pattern_inputs"), tr!("rsh.pattern_outputs"), tr!("rsh.autocrafter_names")][m]));
            e.lines.push(format!(
                "§8{}",
                [tr!("rsh.searches_inputs_outputs_and_names"), tr!("rsh.searches_the_patterns_inputs"), tr!("rsh.searches_the_patterns_outputs"), tr!("rsh.searches_the_autocrafters_names")][m]
            ));
            return;
        }
        if inside_rect(MAN_LIST, at) {
            let rows = man_rows(host);
            let scroll = man_client(|c| c.scroll);
            let r = ((at[1] - MAN_LIST[1] - 1.0) / 18.0) as usize;
            let k = ((at[0] - MAN_LIST[0]) / 18.0) as usize;
            let line = scroll + r;
            if line % 2 == 1
                && let Some(row) = rows.get(line / 2)
                && let Some(Some((_, name, ins))) = row.slots.get(k)
            {
                e.lines.push(name.clone());
                // 2.1.5: one line per ingredient with its count («7x Iron Ingot»), as RS 2's
                // pattern tooltip, instead of every input in one long line.
                let mut counted: Vec<(&str, u32)> = Vec::new();
                for i in ins.iter().filter(|i| !i.is_empty()) {
                    match counted.iter_mut().find(|(n, _)| *n == i.as_str()) {
                        Some((_, c)) => *c += 1,
                        None => counted.push((i.as_str(), 1)),
                    }
                }
                for (n, c) in counted {
                    e.lines.push(format!("§7{c}x {n}"));
                }
            }
        }
    }
    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let at = [event.at[0] - MAN_X, event.at[1]];
        if inside_rect(MAN_SEARCH, at) {
            man_client(|c| {
                c.focused = true;
                if event.right {
                    c.search.clear();
                    c.scroll = 0;
                }
            });
            return None;
        }
        man_client(|c| c.focused = false);
        if inside_rect(MAN_VIEW_BTN, at) {
            return Some(crate::rscfg::with_right(MB_MAN_VIEW, event.right));
        }
        if inside_rect(MAN_MODE_BTN, at) {
            man_client(|c| {
                c.mode = if event.right { (c.mode + 3) % 4 } else { (c.mode + 1) % 4 };
                c.scroll = 0;
            });
            return None;
        }
        let rows = man_rows(host);
        if inside_rect(MAN_BAR, at) {
            let max = (rows.len() * 2).saturating_sub(MAN_VIS);
            let f = ((at[1] - MAN_BAR[1]) / MAN_BAR[3]).clamp(0.0, 1.0);
            man_client(|c| c.scroll = (f * max as f32).round() as usize);
            return None;
        }
        if inside_rect(MAN_LIST, at) {
            let scroll = man_client(|c| c.scroll);
            let r = ((at[1] - MAN_LIST[1] - 1.0) / 18.0) as usize;
            let k = ((at[0] - MAN_LIST[0]) / 18.0) as usize;
            let line = scroll + r;
            if r < MAN_VIS
                && k < 9
                && line % 2 == 1
                && let Some(row) = rows.get(line / 2)
                && row.ci != usize::MAX
            {
                return Some(MB_MAN_SLOT + (row.ci * 9 + k) as i32);
            }
        }
        None
    }
}

// ----------------------------------------------------------------- Rejilla portátil

/// 1.30.0: the Rejilla portátil works as RS 2's Portable Grid: on its own (no cable, no
/// controller), with the storage panel's screen over the disc in its slot. It is registered
/// with the storage panel's container and part (`almacen::Panel`), which reads this.
pub fn is_portable(block: &str) -> bool {
    let b = rsnet::canon(block);
    b == PORTABLE_GRID || b == CREATIVE_PORTABLE_GRID
}
/// The disc's slot (2.1.4: slot 1, shown in the side panel; slot 0 is the hidden input).
pub const PORTABLE_DISK: usize = 1;


// ----------------------------------------------------------------- Tarjeta de configuración

const CONFIG_KEY: &str = "ayudantes_config";
/// The settings a card copies: the filter, its mode and the Detector's amount.
const CONFIG_FIELDS: [&str; 4] = ["filtro_gen", "filtro_gen_modo", "det_paso", almacen::FILTER_STACKS_KEY];

/// Tarjeta de configuración (RS 2's Configuration Card): Shift + clic derecho en un
/// Importador, Exportador, Interfaz, Constructor, Destructor o Detector copia su filtro y
/// modo; clic derecho en otro los pega.
pub struct ConfigCard;

#[mod_api::horizon_part]
impl ItemPart for ConfigCard {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let id = level.block(&*host, event.pos)?.id(&*host);
        if red::port_kind(&id).is_none() {
            return None;
        }
        let entity = host.block_entity(level, event.pos)?;
        if red::sneaking(&*host, player) {
            let saved = entity.data(&*host).unwrap_or_default();
            let mut conf = Compound::new();
            for &k in CONFIG_FIELDS.iter().chain(crate::rscfg::CONFIG_FIELDS.iter()) {
                if let Some(v) = saved.get(&k.into()) {
                    conf.insert(k.into(), v.clone());
                }
            }
            let mut data = crate::autocraft::custom_data(event.stack).unwrap_or_default();
            data.insert(CONFIG_KEY.into(), Tag::Compound(conf));
            let mut patch = Compound::new();
            patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
            let mut s = event.stack.clone();
            s.apply_components(&patch).ok()?;
            let slot = match event.hand {
                Hand::Off => 40,
                _ => player.selected_slot(&*host)? as u32,
            };
            let _ = player.set_inventory_slot(host, slot, Some(s));
        } else {
            let data = crate::autocraft::custom_data(event.stack)?;
            let Some(Tag::Compound(conf)) = data.get(&CONFIG_KEY.into()) else { return Some(InteractionResult::SuccessServer) };
            let mut merged = conf.clone();
            // A setting the copied block did not have is cleared on this one.
            for &k in CONFIG_FIELDS.iter().chain(crate::rscfg::CONFIG_FIELDS.iter()) {
                if merged.get(&k.into()).is_none() && k == "filtro_gen" {
                    merged.insert(k.into(), Tag::String("".into()));
                }
                // 2.3.1: a card of before 2.3.1 leaves the list fuzzy and without stacks.
                if merged.get(&k.into()).is_none() && k == almacen::FILTER_STACKS_KEY {
                    merged.insert(k.into(), Tag::List(Vec::new()));
                }
                if merged.get(&k.into()).is_none() && k == almacen::FILTER_EXACT_KEY {
                    merged.insert(k.into(), Tag::Int(0));
                }
            }
            let _ = entity.merge_data(host, merged);
        }
        Some(InteractionResult::SuccessServer)
    }
}

// ----------------------------------------------------------------- Monitor de autofabricación inalámbrico

pub const WIRELESS_MONITOR: &str = "refined_storage_horizon:monitor_crafteo_inalambrico";
pub const CREATIVE_WIRELESS_MONITOR: &str = "refined_storage_horizon:monitor_crafteo_inalambrico_creativo";

/// Monitor de autofabricación inalámbrico: Shift + clic derecho en un bloque de la red lo enlaza;
/// clic derecho abre el Monitor de autofabricación de esa red, cerca de un Transmisor inalámbrico.
pub struct WirelessMonitor;

#[mod_api::horizon_part]
impl ItemPart for WirelessMonitor {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let player = host.player(event.player)?;
        if !red::sneaking(&*host, player) {
            return None;
        }
        let level = player.level(&*host)?;
        let id = level.block(&*host, event.pos)?.id(&*host);
        if rsnet::node_of(&id).is_none() {
            return None;
        }
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let new = red::with_link(event.stack, &dim, event.pos)?;
        let slot = match event.hand {
            Hand::Off => 40,
            _ => player.selected_slot(&*host)? as u32,
        };
        let _ = player.set_inventory_slot(host, slot, Some(new));
        Some(InteractionResult::SuccessServer)
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let player = host.player(event.player)?;
        if red::sneaking(&*host, player) {
            return None;
        }
        open_wireless_monitor(host, event.player, event.stack)
    }
}

/// 1.46.0: opens the Monitor de autofabricación a wireless monitor is linked to (right click or key).
pub fn open_wireless_monitor(host: &mut dyn ServerHost, who: u128, stack: &ItemStack) -> Option<InteractionResult> {
    let player = host.player(who)?;
        let Some((dim, pos)) = red::link_of(stack) else { return Some(InteractionResult::SuccessServer) };
        let level = player.level(&*host)?;
        let pdim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_default();
        if !dim.is_empty() && !pdim.is_empty() && !almacen::same_dim(&dim, &pdim) {
            return Some(InteractionResult::SuccessServer);
        }
        let d = if pdim.is_empty() { dim.clone() } else { pdim };
        let time = level.game_time(&*host).unwrap_or(0);
        let net = rsnet::network(&*host, level, &d, pos, time);
        // 1.46.0: RS 2's «Autofabricación» permission.
        if !permitted(host, level, &net, who, PERM_AUTOCRAFTING) {
            let _ = player.action_bar(host, crate::lang::text_of(&no_permission(PERM_AUTOCRAFTING)));
            return Some(InteractionResult::SuccessServer);
        }
        let Some(&monitor) = net.shape.monitors.first() else { return Some(InteractionResult::SuccessServer) };
        // 2.1.4: as the wireless grid, it needs a Transmisor inalámbrico whose own reach covers
        // the player (16 blocks, +8 per Mejora de alcance, unlimited with the creative one).
        let me = player.entity().position(&*host).unwrap_or([0.0; 3]);
        if nearest_transmitter_covering(&*host, level, &net, me).is_none() {
            let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.no_transmitter_in_range")));
            return Some(InteractionResult::SuccessServer);
        }
        // 2.6.0: RS 2's battery: opening costs 5 FE (with the option on).
        if !crate::bateria::spend(host, who, &[WIRELESS_MONITOR], &[CREATIVE_WIRELESS_MONITOR], crate::bateria::COST_OPEN) {
            return Some(InteractionResult::SuccessServer);
        }
        almacen::with(&almacen::WIRELESS, |m| {
            m.insert(who, monitor);
        });
        almacen::queue_open(who, (d, monitor));
        Some(InteractionResult::SuccessServer)
}
