//! 2.6.5: Refined Storage 3.5's own small screens, drawn over the block's screen as RS opens
//! them over theirs:
//!
//! - the **Priority** screen (`PriorityScreen`, `textures/gui/priority.png`, 172 × 92): an amount
//!   field, +1 / +5 / +10 and −1 / −5 / −10, and Cancel / Reset / Set, opened by the priority side
//!   button of the Disk Drive, the storage blocks, the External Storage and the Autocrafter (CTRL:
//!   only the insert priority, ALT: only the extract one);
//! - the **Security Card** screen (`AbstractSecurityCardScreen`, `textures/gui/security_card.png`):
//!   a checkbox and a Reset button for each permission, opened by right-clicking a card in the
//!   Security Manager;
//! - the Detector's **amount field** (`AbstractSingleAmountScreen`): typed in its own screen.
//!
//! What they set travels to the server in one payload ([`UiRequest`]); the block applies it on
//! its next tick ([`take`]), for the player who has that block open.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::*;

use crate::almacen::{self, with};

pub const OP_PRIO: i32 = 1;
pub const OP_DET_AMOUNT: i32 = 2;
pub const OP_CARD_MASK: i32 = 3;
/// 2.6.6: an Interface slot's amount (RS 3.5's Resource amount screen): a the slot, b the amount.
pub const OP_IF_AMOUNT: i32 = 4;

/// One setting typed or clicked in one of these screens (client → server).
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct UiRequest {
    pub op: VarInt,
    pub a: VarInt,
    pub b: VarInt,
}

static UP: Mutex<Option<ToServer<UiRequest>>> = Mutex::new(None);
/// What the client still has to send (sent on its next tick: the hooks that fill it can't send).
static OUT: Mutex<Vec<(i32, i32, i32)>> = Mutex::new(Vec::new());
/// Server: what each open block still has to apply: (dimension, pos) → (op, a, b).
static PENDING: Mutex<Option<HashMap<(String, [i32; 3]), Vec<(i32, i32, i32)>>>> = Mutex::new(None);

fn dim_key(d: &str) -> String {
    d.trim_start_matches("minecraft:").to_string()
}

/// The client's token for [`UiRequest`] (registered with the mod's other payloads).
pub fn set_token(up: ToServer<UiRequest>) {
    if let Ok(mut g) = UP.lock() {
        *g = Some(up);
    }
}

fn send(op: i32, a: i32, b: i32) {
    if let Ok(mut v) = OUT.lock() {
        // The same setting typed again replaces the one not sent yet.
        v.retain(|(o, x, _)| !(*o == op && ((op != OP_CARD_MASK && op != OP_IF_AMOUNT) || *x == a)));
        v.push((op, a, b));
    }
}

/// Client tick: sends what the screens set.
pub fn client_tick(host: &mut dyn ClientHost) {
    let out: Vec<(i32, i32, i32)> = OUT.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
    if out.is_empty() {
        return;
    }
    let token = UP.lock().ok().and_then(|g| g.clone());
    if let Some(t) = token {
        for (op, a, b) in out {
            let _ = t.send(host, &UiRequest { op: VarInt(op), a: VarInt(a), b: VarInt(b) });
        }
    }
}

/// Never an error (Horizon disconnects the player for one).
pub fn serve(req: UiRequest, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let Ok(player) = cx.player() else { return Ok(()) };
    if !(OP_PRIO..=OP_IF_AMOUNT).contains(&req.op.0) {
        return Ok(());
    }
    let Some((dim, pos)) = with(&almacen::OPEN, |m| m.get(&player.uuid()).cloned()) else { return Ok(()) };
    if let Ok(mut g) = PENDING.lock() {
        let m = g.get_or_insert_with(HashMap::new);
        let v = m.entry((dim_key(&dim), pos)).or_default();
        if v.len() < 64 {
            v.push((req.op.0, req.a.0, req.b.0));
        }
    }
    Ok(())
}

/// Server: the settings waiting for the block at `pos` (taken).
pub fn take(dim: &str, pos: [i32; 3]) -> Vec<(i32, i32, i32)> {
    PENDING
        .lock()
        .ok()
        .and_then(|mut g| g.as_mut().and_then(|m| m.remove(&(dim_key(dim), pos))))
        .unwrap_or_default()
}

/// Server: applies the priority and Detector settings waiting for `pos` to its saved data.
/// Whether anything changed.
pub fn apply_settings(dim: &str, pos: [i32; 3], nbt: &mut Compound) -> bool {
    let mut changed = false;
    for (op, a, b) in take(dim, pos) {
        match op {
            OP_PRIO => {
                crate::rscfg::set_prio(nbt, a, b);
                changed = true;
            }
            OP_DET_AMOUNT => {
                crate::rscfg::set_det_amount(nbt, a.max(0) as i64);
                changed = true;
            }
            OP_IF_AMOUNT => {
                changed |= crate::red::set_if_amount(nbt, a, b);
            }
            _ => {}
        }
    }
    changed
}

// ------------------------------------------------------------------------------ client side

const WHITE: u32 = 0xFFFF_FFFF;
const TEXT_ERROR: u32 = 0xFFFF_5555;
const DARK: u32 = 0xFF40_4040;

const PRIO_TEX: &str = "refined_storage_horizon:gui/rs/priority";
const PRIO_W: f32 = 172.0;
const PRIO_H: f32 = 92.0;
const PRIO_FIELD: [f32; 4] = [19.0, 48.0, 62.0, 9.0];
const PRIO_TOP: [f32; 2] = [7.0, 20.0];
const PRIO_BOTTOM: [f32; 2] = [7.0, 67.0];
const PRIO_ACTIONS: [f32; 2] = [107.0, 18.0];
const INC_W: f32 = 30.0;

/// 2.6.6: RS 3.5's `ResourceAmountScreen` (`resource_amount.png`, 180 × 99): +1 / +10 / +64 at
/// (7, 20), −1 / −10 / −64 at (7, 72), the amount field at (9, 51), the resource at (89, 48) and
/// Cancel / Reset / Set at (114, 22).
const AMOUNT_TEX: &str = "refined_storage_horizon:gui/rs/resource_amount";
const AMOUNT_W: f32 = 180.0;
const AMOUNT_H: f32 = 99.0;
const AMOUNT_FIELD: [f32; 4] = [9.0, 51.0, 62.0, 9.0];
const AMOUNT_TOP: [f32; 2] = [7.0, 20.0];
const AMOUNT_BOTTOM: [f32; 2] = [7.0, 72.0];
const AMOUNT_ITEM: [f32; 2] = [89.0, 48.0];
const AMOUNT_ACTIONS: [f32; 2] = [114.0, 22.0];
const AMOUNT_STEPS: [i32; 3] = [1, 10, 64];

const CARD_TEX: &str = "refined_storage_horizon:gui/rs/security_card";
const CARD_W: f32 = 193.0;
const CARD_ROWS: usize = 6;

const IC_CANCEL: &str = "refined_storage_horizon:gui/rs/cancel";
const IC_RESET: &str = "refined_storage_horizon:gui/rs/reset";
/// RS 3.5's «set» icon is the game's checkmark (9 × 8) in a 12 × 12 box. 2.6.7: drawn from the
/// game's own sprite, so the mod carries no Mojang art.
const IC_SET: &str = "minecraft:icon/checkmark";
const IC_SET_SIZE: [f32; 2] = [9.0, 8.0];
const IC_ERROR: &str = "refined_storage_horizon:gui/rs/error";

#[derive(Clone)]
enum Modal {
    /// target: 0 insert/extract, 1 insert, 2 extract; `reset`: the value Reset puts back (0).
    Priority { menu: String, target: i32, field: String },
    /// The Security Manager's card in `slot`, its permissions and whether it is the fallback one.
    Card { menu: String, slot: usize, mask: i32, fallback: bool },
    /// 2.6.6: an Interface slot's amount: the slot, its item id and the field.
    Amount { menu: String, slot: usize, item: String, field: String },
}

struct UiState {
    modal: Option<Modal>,
    origin: [f32; 2],
    frame: u32,
}

static UI: Mutex<UiState> = Mutex::new(UiState { modal: None, origin: [0.0, 0.0], frame: 0 });

fn with_ui<R>(f: impl FnOnce(&mut UiState) -> R) -> R {
    let mut g = UI.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

pub fn open() -> bool {
    with_ui(|s| s.modal.is_some())
}

/// 2.6.6: the Priority screen's target for a block with one priority (the Autocrafter).
pub const PRIO_SINGLE: u8 = 3;

/// Opens RS's Priority screen over the screen of `menu`.
pub fn open_priority(menu: &str, target: u8, value: i32) {
    with_ui(|s| s.modal = Some(Modal::Priority { menu: menu.to_string(), target: target as i32, field: value.to_string() }));
}

/// Opens RS's Security Card screen for the card in the manager's `slot`.
pub fn open_card(menu: &str, slot: usize, mask: i32, fallback: bool) {
    with_ui(|s| s.modal = Some(Modal::Card { menu: menu.to_string(), slot, mask, fallback }));
}

/// 2.6.6: opens RS's Resource amount screen for the Interface's slot `slot` (holding `item`).
pub fn open_amount(menu: &str, slot: usize, item: &str, amount: i32) {
    with_ui(|s| s.modal = Some(Modal::Amount { menu: menu.to_string(), slot, item: item.to_string(), field: amount.to_string() }));
}

/// The amount typed, when it is one the Interface takes (1 to its most).
fn parse_amount(s: &str) -> Option<i32> {
    let v: i64 = s.trim().parse().ok()?;
    (1..=crate::red::IF_MAX as i64).contains(&v).then_some(v as i32)
}

/// RS's `changeAmount` for the amount screen: from 1, +10 gives 10 (not 11); kept in 1..max.
fn amount_step(old: Option<i32>, delta: i32) -> i32 {
    let max = crate::red::IF_MAX as i32;
    let o = old.unwrap_or(1);
    let d = if o == 1 && delta > 1 { delta - 1 } else { delta };
    (o + d).clamp(1, max)
}

/// The menu screen closed: so does what was over it.
pub fn closed() {
    with_ui(|s| s.modal = None);
    with_det(|d| *d = DetField::default());
}

fn modal_menu(m: &Modal) -> &str {
    match m {
        Modal::Priority { menu, .. } | Modal::Card { menu, .. } | Modal::Amount { menu, .. } => menu,
    }
}

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn parse(s: &str) -> Option<i32> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let v: i64 = t.parse().ok()?;
    (v >= -(crate::rscfg::PRIO_MAX as i64) && v <= crate::rscfg::PRIO_MAX as i64).then_some(v as i32)
}

/// RS's `changeAmount`: from 1, +10 gives 10 (not 11).
fn step(old: Option<i32>, delta: i32) -> i32 {
    let max = crate::rscfg::PRIO_MAX;
    match old {
        Some(o) => {
            let d = if o == 1 && delta > 1 { delta - 1 } else { delta };
            (o as i64 + d as i64).clamp(-(max as i64), max as i64) as i32
        }
        None => delta.clamp(-max, max),
    }
}

fn prio_title(target: i32) -> &'static str {
    match target {
        1 => tr!("rsh.insert_priority"),
        2 => tr!("rsh.extract_priority"),
        // 2.6.6: one priority (the Autocrafter's), titled «Priority» as RS 3.5.
        3 => tr!("rsh.priority_title"),
        _ => tr!("rsh.insert_extract_priority"),
    }
}

/// A vanilla button (the game's own art) with an RS action icon and its label after it, as
/// RS's `ActionButton`.
fn action_button(draw: &mut dyn DrawContext, r: [f32; 4], label: &str, icon: Option<&str>, active: bool, hover: bool) {
    let _ = draw.widget_button(r, &Text::literal(""), active, hover && active);
    let left = if let Some(ic) = icon {
        if ic == IC_SET {
            let [w, h] = IC_SET_SIZE;
            draw.sprite(ic, [0.0, 0.0, w, h], [r[0] + 6.0, r[1] + 6.0, w, h], None);
        } else {
            draw.sprite(ic, [0.0, 0.0, 12.0, 12.0], [r[0] + 4.0, r[1] + 4.0, 12.0, 12.0], None);
        }
        r[0] + 2.0 + 16.0
    } else {
        r[0] + 2.0
    };
    let room = r[0] + r[2] - 2.0 - left;
    let t = almacen::fit_text(draw, label, room);
    let w = draw.text_width(&t);
    let color = if active { WHITE } else { 0xFFA0_A0A0 };
    draw.text(&t, [(left + (room - w) / 2.0).round(), r[1] + (r[3] - 8.0) / 2.0], color, true);
}

fn plain_button(draw: &mut dyn DrawContext, r: [f32; 4], label: &str, active: bool, hover: bool) {
    let _ = draw.widget_button(r, &Text::literal(label), active, hover && active);
}

/// Draws the open screen over `screen` (from `screen_render_post`).
pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let Some(modal) = with_ui(|s| {
        s.frame = s.frame.wrapping_add(1);
        s.modal.clone()
    }) else {
        return;
    };
    if screen.menu != Some(modal_menu(&modal)) {
        with_ui(|s| s.modal = None);
        return;
    }
    let size = draw.size();
    let mouse = screen.mouse;
    // The block's screen behind it is dimmed, as a vanilla screen's background.
    draw.fill_gradient([0.0, 0.0, size[0], size[1]], 0xC010_1010, 0xD010_1010);
    match modal {
        Modal::Priority { target, field, .. } => {
            let o = [((size[0] - PRIO_W) / 2.0).floor(), ((size[1] - PRIO_H) / 2.0).floor()];
            with_ui(|s| s.origin = o);
            let m = [mouse[0] - o[0], mouse[1] - o[1]];
            if !draw.sprite(PRIO_TEX, [0.0, 0.0, PRIO_W, PRIO_H], [o[0], o[1], PRIO_W, PRIO_H], None) {
                almacen::machine_frame(draw, o, PRIO_W, PRIO_H, "");
            }
            draw.text(prio_title(target), [o[0] + 7.0, o[1] + 7.0], DARK, false);
            for (i, d) in [1, 5, 10].into_iter().enumerate() {
                let r = [o[0] + PRIO_TOP[0] + 33.0 * i as f32, o[1] + PRIO_TOP[1], INC_W, 20.0];
                plain_button(draw, r, &format!("+{d}"), true, inside(r, mouse));
                let r = [o[0] + PRIO_BOTTOM[0] + 33.0 * i as f32, o[1] + PRIO_BOTTOM[1], INC_W, 20.0];
                plain_button(draw, r, &format!("-{d}"), true, inside(r, mouse));
            }
            let valid = parse(&field).is_some();
            let blink = with_ui(|s| s.frame / 18 % 2 == 0);
            let shown = almacen::fit_text(draw, &field, PRIO_FIELD[2] - 6.0);
            let fx = o[0] + PRIO_FIELD[0];
            let fy = o[1] + PRIO_FIELD[1];
            draw.text(&shown, [fx, fy], if valid { WHITE } else { TEXT_ERROR }, true);
            if blink {
                let w = draw.text_width(&shown);
                draw.text("_", [fx + w, fy], if valid { WHITE } else { TEXT_ERROR }, true);
            }
            let labels = [(tr!("rsh.cancel"), IC_CANCEL), (tr!("rsh.reset"), IC_RESET), (tr!("rsh.set"), if valid { IC_SET } else { IC_ERROR })];
            for (i, (label, icon)) in labels.into_iter().enumerate() {
                let r = [o[0] + PRIO_ACTIONS[0], o[1] + PRIO_ACTIONS[1] + 24.0 * i as f32, 58.0, 20.0];
                let active = i != 2 || valid;
                action_button(draw, r, label, Some(icon), active, inside(r, mouse));
            }
            let _ = m;
        }
        Modal::Amount { item, field, .. } => {
            let o = [((size[0] - AMOUNT_W) / 2.0).floor(), ((size[1] - AMOUNT_H) / 2.0).floor()];
            with_ui(|s| s.origin = o);
            if !draw.sprite(AMOUNT_TEX, [0.0, 0.0, AMOUNT_W, AMOUNT_H], [o[0], o[1], AMOUNT_W, AMOUNT_H], None) {
                almacen::machine_frame(draw, o, AMOUNT_W, AMOUNT_H, "");
                almacen::draw_slot(draw, o[0] + AMOUNT_ITEM[0], o[1] + AMOUNT_ITEM[1]);
            }
            draw.text(tr!("rsh.configure_amount"), [o[0] + 7.0, o[1] + 7.0], DARK, false);
            for (i, d) in AMOUNT_STEPS.into_iter().enumerate() {
                let r = [o[0] + AMOUNT_TOP[0] + 33.0 * i as f32, o[1] + AMOUNT_TOP[1], INC_W, 20.0];
                plain_button(draw, r, &format!("+{d}"), true, inside(r, mouse));
                let r = [o[0] + AMOUNT_BOTTOM[0] + 33.0 * i as f32, o[1] + AMOUNT_BOTTOM[1], INC_W, 20.0];
                plain_button(draw, r, &format!("-{d}"), true, inside(r, mouse));
            }
            if let Some(key) = Identifier::parse(&item).ok().and_then(|i| host.item_key(&i)) {
                draw.item(key, [o[0] + AMOUNT_ITEM[0], o[1] + AMOUNT_ITEM[1]], 16.0);
            }
            let valid = parse_amount(&field).is_some();
            let blink = with_ui(|s| s.frame / 18 % 2 == 0);
            let shown = almacen::fit_text(draw, &field, AMOUNT_FIELD[2] - 6.0);
            let (fx, fy) = (o[0] + AMOUNT_FIELD[0], o[1] + AMOUNT_FIELD[1]);
            draw.text(&shown, [fx, fy], if valid { WHITE } else { TEXT_ERROR }, true);
            if blink {
                let w = draw.text_width(&shown);
                draw.text("_", [fx + w, fy], if valid { WHITE } else { TEXT_ERROR }, true);
            }
            let labels = [(tr!("rsh.cancel"), IC_CANCEL), (tr!("rsh.reset"), IC_RESET), (tr!("rsh.set"), if valid { IC_SET } else { IC_ERROR })];
            for (i, (label, icon)) in labels.into_iter().enumerate() {
                let r = [o[0] + AMOUNT_ACTIONS[0], o[1] + AMOUNT_ACTIONS[1] + 24.0 * i as f32, 58.0, 20.0];
                let active = i != 2 || valid;
                action_button(draw, r, label, Some(icon), active, inside(r, mouse));
            }
        }
        Modal::Card { mask, fallback, .. } => {
            let h = 19.0 + CARD_ROWS as f32 * 18.0 + 11.0;
            let o = [((size[0] - CARD_W) / 2.0).floor(), ((size[1] - h) / 2.0).floor()];
            with_ui(|s| s.origin = o);
            let ok = draw.sprite(CARD_TEX, [0.0, 0.0, CARD_W, 19.0], [o[0], o[1], CARD_W, 19.0], None);
            if ok {
                for r in 0..CARD_ROWS {
                    let v = if r == 0 { 19.0 } else if r == CARD_ROWS - 1 { 55.0 } else { 37.0 };
                    draw.sprite(CARD_TEX, [0.0, v, CARD_W, 18.0], [o[0], o[1] + 19.0 + 18.0 * r as f32, CARD_W, 18.0], None);
                }
                let y = o[1] + 19.0 + 18.0 * CARD_ROWS as f32;
                draw.sprite(CARD_TEX, [0.0, 73.0, CARD_W, 7.0], [o[0], y, CARD_W, 7.0], None);
                draw.sprite(CARD_TEX, [0.0, 168.0, CARD_W, 4.0], [o[0], y + 7.0, CARD_W, 4.0], None);
            } else {
                almacen::machine_frame(draw, o, CARD_W, h, "");
            }
            let title = if fallback { tr!("rsh.fallback_security_card") } else { tr!("rsh.security_card") };
            almacen::text_fit(draw, title, [o[0] + 7.0, o[1] + 7.0], 162.0, DARK, false);
            // RS's (disabled) scroll bar: the six permissions always fit.
            draw.sprite("minecraft:container/creative_inventory/scroller_disabled", [0.0, 0.0, 12.0, 15.0], [o[0] + 174.0, o[1] + 20.0, 12.0, 15.0], None);
            for (i, bit) in crate::rs2::PERMS.iter().enumerate() {
                let y = o[1] + 19.0 + 18.0 * i as f32 + 3.0;
                let allowed = mask & bit != 0;
                let dirty = !allowed;
                let cb = [o[0] + 10.0, y, 17.0, 17.0];
                let hover = inside(cb, mouse);
                let sprite = match (allowed, hover) {
                    (true, true) => "minecraft:widget/checkbox_selected_highlighted",
                    (true, false) => "minecraft:widget/checkbox_selected",
                    (false, true) => "minecraft:widget/checkbox_highlighted",
                    (false, false) => "minecraft:widget/checkbox",
                };
                if !draw.sprite(sprite, [0.0, 0.0, 20.0, 20.0], cb, None) {
                    draw.fill(cb, 0xFF37_3737);
                    draw.fill([cb[0] + 1.0, cb[1] + 1.0, 15.0, 15.0], 0xFFFF_FFFF);
                    if allowed {
                        draw.fill([cb[0] + 4.0, cb[1] + 4.0, 9.0, 9.0], 0xFF2E_7D32);
                    }
                }
                let name = if dirty { format!("§o{} (*)", crate::rs2::perm_name(i)) } else { crate::rs2::perm_name(i).to_string() };
                let reset = [o[0] + CARD_W - 16.0 - 40.0 - 11.0, y, 40.0, 16.0];
                almacen::text_fit(draw, &name, [cb[0] + 17.0 + 4.0, y + (17.0 - 8.0) / 2.0], reset[0] - cb[0] - 21.0 - 2.0, DARK, false);
                plain_button(draw, reset, tr!("rsh.reset"), dirty, inside(reset, mouse));
            }
        }
    }
}

/// A press over the open screen: it takes every press while open.
pub fn press(screen: &ScreenView<'_>, button: i32) -> bool {
    let Some(modal) = with_ui(|s| s.modal.clone()) else { return false };
    if screen.menu != Some(modal_menu(&modal)) {
        with_ui(|s| s.modal = None);
        return false;
    }
    if button != 0 {
        return true;
    }
    let o = with_ui(|s| s.origin);
    let m = [screen.mouse[0] - o[0], screen.mouse[1] - o[1]];
    match modal {
        Modal::Priority { menu, target, field } => {
            let mut field = field;
            for (i, d) in [1, 5, 10].into_iter().enumerate() {
                if inside([PRIO_TOP[0] + 33.0 * i as f32, PRIO_TOP[1], INC_W, 20.0], m) {
                    field = step(parse(&field), d).to_string();
                } else if inside([PRIO_BOTTOM[0] + 33.0 * i as f32, PRIO_BOTTOM[1], INC_W, 20.0], m) {
                    field = step(parse(&field), -d).to_string();
                }
            }
            let act = |i: usize| [PRIO_ACTIONS[0], PRIO_ACTIONS[1] + 24.0 * i as f32, 58.0, 20.0];
            if inside(act(0), m) {
                with_ui(|s| s.modal = None);
                return true;
            }
            if inside(act(1), m) {
                field = "0".into();
            }
            if inside(act(2), m) {
                if let Some(v) = parse(&field) {
                    send(OP_PRIO, if target == PRIO_SINGLE as i32 { 0 } else { target }, v);
                    with_ui(|s| s.modal = None);
                    }
                return true;
            }
            with_ui(|s| s.modal = Some(Modal::Priority { menu, target, field }));
        }
        Modal::Amount { menu, slot, item, field } => {
            let mut field = field;
            for (i, d) in AMOUNT_STEPS.into_iter().enumerate() {
                if inside([AMOUNT_TOP[0] + 33.0 * i as f32, AMOUNT_TOP[1], INC_W, 20.0], m) {
                    field = amount_step(parse_amount(&field), d).to_string();
                } else if inside([AMOUNT_BOTTOM[0] + 33.0 * i as f32, AMOUNT_BOTTOM[1], INC_W, 20.0], m) {
                    field = amount_step(parse_amount(&field), -d).to_string();
                }
            }
            let act = |i: usize| [AMOUNT_ACTIONS[0], AMOUNT_ACTIONS[1] + 24.0 * i as f32, 58.0, 20.0];
            if inside(act(0), m) {
                with_ui(|s| s.modal = None);
                return true;
            }
            if inside(act(1), m) {
                field = "1".into();
            }
            if inside(act(2), m) {
                if let Some(v) = parse_amount(&field) {
                    send(OP_IF_AMOUNT, slot as i32, v);
                    with_ui(|s| s.modal = None);
                }
                return true;
            }
            with_ui(|s| s.modal = Some(Modal::Amount { menu, slot, item, field }));
        }
        Modal::Card { menu, slot, mut mask, fallback } => {
            for (i, bit) in crate::rs2::PERMS.iter().enumerate() {
                let y = 19.0 + 18.0 * i as f32 + 3.0;
                let cb = [10.0, y, 17.0, 17.0];
                let reset = [CARD_W - 16.0 - 40.0 - 11.0, y, 40.0, 16.0];
                if inside(cb, m) {
                    mask ^= bit;
                    send(OP_CARD_MASK, slot as i32, mask);
                } else if inside(reset, m) && mask & bit == 0 {
                    mask |= bit;
                    send(OP_CARD_MASK, slot as i32, mask);
                }
            }
            with_ui(|s| s.modal = Some(Modal::Card { menu, slot, mask, fallback }));
        }
    }
    true
}

/// Escape closes it, Enter sets the priority, Backspace edits; every key stays in it.
pub fn key(key: &str) -> bool {
    let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
    let Some(modal) = with_ui(|s| s.modal.clone()) else { return false };
    match modal {
        Modal::Priority { menu, target, mut field } => match name {
            "escape" => with_ui(|s| s.modal = None),
            "enter" | "keypad.enter" => {
                if let Some(v) = parse(&field) {
                    send(OP_PRIO, if target == PRIO_SINGLE as i32 { 0 } else { target }, v);
                    with_ui(|s| s.modal = None);
                }
            }
            "backspace" => {
                field.pop();
                with_ui(|s| s.modal = Some(Modal::Priority { menu, target, field }));
            }
            _ => {}
        },
        Modal::Amount { menu, slot, item, mut field } => match name {
            "escape" => with_ui(|s| s.modal = None),
            "enter" | "keypad.enter" => {
                if let Some(v) = parse_amount(&field) {
                    send(OP_IF_AMOUNT, slot as i32, v);
                    with_ui(|s| s.modal = None);
                }
            }
            "backspace" => {
                field.pop();
                with_ui(|s| s.modal = Some(Modal::Amount { menu, slot, item, field }));
            }
            _ => {}
        },
        Modal::Card { .. } => {
            if name == "escape" {
                with_ui(|s| s.modal = None);
            }
        }
    }
    true
}

/// Digits and a leading minus go into the priority field.
pub fn char_typed(c: char) -> bool {
    let Some(modal) = with_ui(|s| s.modal.clone()) else { return false };
    match modal {
        Modal::Priority { menu, target, mut field } => {
            if (c.is_ascii_digit() || (c == '-' && field.is_empty())) && field.len() < 11 {
                field.push(c);
                with_ui(|s| s.modal = Some(Modal::Priority { menu, target, field }));
            }
        }
        Modal::Amount { menu, slot, item, mut field } => {
            if c.is_ascii_digit() && field.len() < 6 {
                field.push(c);
                with_ui(|s| s.modal = Some(Modal::Amount { menu, slot, item, field }));
            }
        }
        Modal::Card { .. } => {}
    }
    true
}

/// The wheel adds or takes one, as RS's amount screens.
pub fn scroll(amount: f64) -> bool {
    let Some(modal) = with_ui(|s| s.modal.clone()) else { return false };
    let d = if amount > 0.0 { 1 } else if amount < 0.0 { -1 } else { 0 };
    if d == 0 {
        return true;
    }
    match modal {
        Modal::Priority { menu, target, field } => {
            let field = step(parse(&field), d).to_string();
            with_ui(|s| s.modal = Some(Modal::Priority { menu, target, field }));
        }
        Modal::Amount { menu, slot, item, field } => {
            let field = amount_step(parse_amount(&field), d).to_string();
            with_ui(|s| s.modal = Some(Modal::Amount { menu, slot, item, field }));
        }
        Modal::Card { .. } => {}
    }
    true
}

// ------------------------------------------------------------------ the Detector's amount

/// The Detector's amount field, typed in its screen (always focused, as RS's).
#[derive(Default)]
pub struct DetField {
    /// The text in the field; None until the screen shows the Detector's amount.
    pub text: Option<String>,
    /// The amount the server last said, to follow it while nothing is typed.
    pub server: i64,
    /// Whether the player typed since.
    pub typed: bool,
    pub active: bool,
}

static DET: Mutex<DetField> = Mutex::new(DetField { text: None, server: 0, typed: false, active: false });

fn with_det<R>(f: impl FnOnce(&mut DetField) -> R) -> R {
    let mut g = DET.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

/// The field's text for the server's `amount` (the field follows the server until typed in).
pub fn det_text(amount: i64) -> String {
    with_det(|d| {
        d.active = true;
        if d.text.is_none() || (!d.typed && d.server != amount) {
            d.text = Some(amount.to_string());
        }
        d.server = amount;
        d.text.clone().unwrap_or_default()
    })
}

pub fn det_valid(text: &str) -> Option<i64> {
    let v: i64 = text.trim().parse().ok()?;
    (0..=crate::rscfg::DET_MAX).contains(&v).then_some(v)
}

fn det_set(text: String) {
    if let Some(v) = det_valid(&text) {
        send(OP_DET_AMOUNT, v.min(i32::MAX as i64) as i32, 0);
    }
    with_det(|d| {
        d.text = Some(text);
        d.typed = true;
    });
}

/// RS's +1 / +10 / +64 / −1 / −10 / −64 on the field.
pub fn det_step(delta: i64) {
    let now = with_det(|d| d.text.clone()).and_then(|t| det_valid(&t));
    let d = match now {
        Some(1) if delta > 1 => delta - 1,
        _ => delta,
    };
    let v = (now.unwrap_or(0) + d).clamp(0, crate::rscfg::DET_MAX);
    det_set(v.to_string());
}

/// Typing in the Detector's screen.
pub fn det_char(c: char) -> bool {
    if !with_det(|d| d.active) {
        return false;
    }
    if c.is_ascii_digit() {
        let mut t = with_det(|d| d.text.clone()).unwrap_or_default();
        if t == "0" {
            t.clear();
        }
        if t.len() < 10 {
            t.push(c);
            det_set(t);
        }
    }
    true
}

pub fn det_key(key: &str) -> bool {
    if !with_det(|d| d.active) {
        return false;
    }
    let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
    match name {
        "backspace" => {
            let mut t = with_det(|d| d.text.clone()).unwrap_or_default();
            t.pop();
            det_set(t);
            true
        }
        // RS's field keeps the keys (E would close the screen), but Escape still closes it.
        "escape" => false,
        _ => true,
    }
}

pub fn det_scroll(amount: f64) -> bool {
    if !with_det(|d| d.active) {
        return false;
    }
    det_step(if amount > 0.0 { 1 } else { -1 });
    true
}
