//! 2.5.0: RS 2's **Network Monitor** (Refined Storage 3.5.0, MIT) and the Wireless Network
//! Monitor.
//!
//! As in RS 2 the screen has the device list on the left (its own panel, `devices.png`) and the
//! details on the right (`network_monitor.png`), with four side buttons: group type (device
//! type / device category / none), view type (all or one category), sorting direction and
//! sorting type (name / energy usage / insert priority / extract priority). The first row of
//! the list is the «Network» page: energy (stored, capacity, usage per tick, devices) and the
//! network's storage disks and blocks. A device type or category row expands with the small
//! arrow on its right and shows its devices; a click shows the details of what was clicked.
//!
//! The server sends the whole picture (every device with its usage, priorities and settings)
//! as the panels' list text every half second while somebody looks at it; grouping, sorting,
//! searching and selecting happen on the client, as RS 2 does.
//!
//! Energy: [`usage_rs`] gives each device RS 3.5.0's default energy usage per tick
//! (`DefaultEnergyUsage`); the Controller spends it when the «RS 2 energy usage» setting is on.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::*;

use crate::almacen::{self, draw_inset, inside_rect, text_fit};
use crate::rsnet;

pub const BLOCK: &str = "refined_storage_horizon:monitor_red";
pub const MENU: &str = "refined_storage_horizon:monitor_red";
pub const ENTITY: &str = "monitor_red";
pub const WIRELESS: &str = "refined_storage_horizon:monitor_red_inalambrico";
pub const CREATIVE_WIRELESS: &str = "refined_storage_horizon:monitor_red_inalambrico_creativo";

pub fn container() -> ModContainer {
    // This monitor has no inventory. A zero-slot menu also lets the wireless item open it
    // as a blockless screen without exposing a hidden, inaccessible dummy slot.
    ModContainer { slots: 0, faces: std::array::from_fn(|_| Vec::new()), inputs: vec![], outputs: vec![], menu: Some(MENU.into()), ..Default::default() }
}

// ------------------------------------------------------------------ RS 3.5.0 energy usage

/// RS 3.5.0's `DefaultEnergyUsage` for upgrades.
pub fn upgrade_usage(id: &str) -> u64 {
    match id.strip_prefix("refined_storage_horizon:").unwrap_or("") {
        "mejora_velocidad" => 4,
        "mejora_pila" => 16,
        "mejora_fortuna_1" => 10,
        "mejora_fortuna_2" => 12,
        "mejora_fortuna_3" => 14,
        "mejora_toque_seda" => 16,
        "mejora_regulador" => 16,
        "mejora_alcance" => 8,
        "mejora_alcance_creativa" => 0,
        "mejora_autocrafteo" => 8,
        _ => 0,
    }
}

/// RS 3.5.0's base usage per tick of a device (its canonical id), before disks, patterns,
/// cards and upgrades.
pub fn base_usage(canon: &str) -> u64 {
    let n = canon.strip_prefix("refined_storage_horizon:").unwrap_or(canon);
    match n {
        "cable_red" | "controlador_red" | "controlador_creativo" => 0,
        "importador" | "exportador" | "detector_red" => 2,
        "interfaz_red" | "interfaz_fluidos" => 4,
        "almacenamiento_externo" => 6,
        "panel_almacen_1" | "panel_almacen_2" | "panel_almacen_3" | "panel_fluidos" => 10,
        "panel_crafteo" | "panel_patrones" => 14,
        "drive_almacen" => 10,
        "interfaz_discos" => 6,
        "constructor_red" | "destructor_red" => 3,
        "monitor_almacen" => 4,
        "receptor_red" => 8,
        "emisor_red" => 32,
        "gestor_seguridad" => 16,
        "relay_red" => 16,
        "autocrafteador" => 4,
        "gestor_autocrafteo" | "monitor_crafteo" => 16,
        "monitor_red" => 10,
        "transmisor_red" => 16,
        "bloque_almacen_1k" | "bloque_fluido_64k" => 2,
        "bloque_almacen_4k" | "bloque_fluido_256k" => 4,
        "bloque_almacen_16k" | "bloque_fluido_1024k" => 6,
        "bloque_almacen_64k" | "bloque_fluido_4096k" => 8,
        "bloque_almacen_creativo" | "bloque_fluido_creativo" => 16,
        _ => 0,
    }
}

/// What a device's contents add (RS 3.5.0): 4 per disk in a Disk Drive or Disk Interface, 2 per
/// pattern in an Autocrafter, 2 per Security Card and 4 for the fallback one, and each upgrade.
pub fn extra_usage(canon: &str, items: &[String]) -> u64 {
    let n = canon.strip_prefix("refined_storage_horizon:").unwrap_or(canon);
    let mut sum = 0;
    for id in items {
        sum += upgrade_usage(id);
        let disk = almacen::disk_capacity(id) > 0 || crate::fluidos::fluid_capacity(id) > 0;
        match n {
            "drive_almacen" | "interfaz_discos" if disk => sum += 4,
            "autocrafteador" if id == crate::autocraft::PATTERN_ENCODED || id == crate::autocraft::PATTERN_PROCESSING => sum += 2,
            "gestor_seguridad" if id == crate::rs2::SECURITY_CARD => sum += 2,
            "gestor_seguridad" if id == crate::rs2::FALLBACK_SECURITY_CARD => sum += 4,
            _ => {}
        }
    }
    sum
}

/// RS 3.5.0's energy usage per tick of the device at `pos` (0 for anything unknown).
pub fn usage_rs(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str) -> u64 {
    let canon = rsnet::canon(id).to_string();
    let base = base_usage(&canon);
    let items: Vec<String> = match host.block_entity(level, pos) {
        Some(e) => (0..16).filter_map(|k| almacen::be_slot(host, e, k)).map(|s| s.item().id(host)).collect(),
        None => Vec::new(),
    };
    base + extra_usage(&canon, &items)
}

/// The whole network's usage per tick (RS 3.5.0), cached for a second per network.
static NET_USAGE: Mutex<Option<HashMap<(String, [i32; 3]), (i64, u64)>>> = Mutex::new(None);

pub fn network_usage_rs(host: &dyn Host, level: LevelRef, net: &rsnet::Net, time: i64) -> u64 {
    let Some(&first) = net.shape.members.first() else { return 0 };
    let key = (net.dim.clone(), first);
    if let Some(v) = almacen::with(&NET_USAGE, |m| m.get(&key).filter(|(t, _)| (time - *t).abs() < 20).map(|x| x.1)) {
        return v;
    }
    let mut sum = 0u64;
    for &p in &net.shape.members {
        if let Some(b) = level.block(host, p) {
            sum += usage_rs(host, level, p, &b.id(host));
        }
    }
    almacen::with(&NET_USAGE, |m| {
        if m.len() > 256 {
            m.clear();
        }
        m.insert(key, (time, sum));
    });
    sum
}

/// Whether the Controller spends RS 3.5.0's energy usage (Options > Mods).
pub fn rs_energy(host: &dyn Host) -> bool {
    let spec = setting_spec();
    match spec.read(host.setting(crate::MOD_ID, &spec.key).as_deref()) {
        SettingValue::Toggle(v) => v,
        _ => false,
    }
}

pub fn setting_spec() -> SettingSpec {
    SettingSpec::toggle("energia_rs2", "refined_storage_horizon.setting.energia_rs2", false).tooltip("refined_storage_horizon.setting.energia_rs2.tooltip")
}

// ------------------------------------------------------------------ device categories

pub const CATEGORIES: usize = 8;

/// RS 2's `NetworkMonitorDeviceCategory` of a device: 0 networking, 1 storage, 2 monitoring,
/// 3 input and output, 4 wireless, 5 autocrafting, 6 security, 7 other.
pub fn category(canon: &str) -> u8 {
    let n = canon.strip_prefix("refined_storage_horizon:").unwrap_or(canon);
    match n {
        "controlador_red" | "controlador_creativo" | "cable_red" | "relay_red" => 0,
        "drive_almacen" | "almacenamiento_externo" => 1,
        _ if n.starts_with("bloque_almacen_") || n.starts_with("bloque_fluido_") => 1,
        "detector_red" | "monitor_almacen" | "monitor_red" => 2,
        "importador" | "exportador" | "interfaz_red" | "interfaz_fluidos" | "constructor_red" | "destructor_red" | "interfaz_discos" => 3,
        "transmisor_red" | "emisor_red" | "receptor_red" => 4,
        "autocrafteador" | "gestor_autocrafteo" | "monitor_crafteo" | "panel_patrones" => 5,
        "gestor_seguridad" => 6,
        _ => 7,
    }
}

pub fn category_key(c: u8) -> &'static str {
    match c {
        0 => "rsh.nm_cat_networking",
        1 => "rsh.nm_cat_storage",
        2 => "rsh.nm_cat_monitoring",
        3 => "rsh.nm_cat_input_and_output",
        4 => "rsh.nm_cat_wireless",
        5 => "rsh.nm_cat_autocrafting",
        6 => "rsh.nm_cat_security",
        _ => "rsh.nm_cat_other",
    }
}

/// The item a category shows (RS 2 draws one of its devices).
fn category_icon(c: u8) -> &'static str {
    match c {
        0 => "refined_storage_horizon:controlador_red",
        1 => "refined_storage_horizon:drive_almacen",
        2 => "refined_storage_horizon:monitor_red",
        3 => "refined_storage_horizon:importador",
        4 => "refined_storage_horizon:transmisor_red",
        5 => "refined_storage_horizon:autocrafteador",
        6 => "refined_storage_horizon:gestor_seguridad",
        _ => "refined_storage_horizon:panel_almacen_1",
    }
}

// ------------------------------------------------------------------ the list the server sends

const REC: char = '\u{1e}';
const FLD: char = '\u{1f}';
const SUB: char = ';';
/// Most devices sent (cables included).
pub const MAX_DEVICES: usize = 512;
/// Most storages listed on the Network page.
pub const MAX_STORAGES: usize = 64;

/// One device as the server describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub pos: [i32; 3],
    pub usage: u64,
    pub active: bool,
    pub insert_prio: Option<i32>,
    pub extract_prio: Option<i32>,
    /// `code=value` settings, shown in the details.
    pub details: Vec<(String, String)>,
}

/// The Network page: energy and storage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub stored: u64,
    pub capacity: u64,
    pub usage: u64,
    pub devices: u64,
    pub items: (u64, u64),
    pub fluids: (u64, u64),
    /// (block id, position, used, capacity, fluid).
    pub storages: Vec<(String, [i32; 3], u64, u64, bool)>,
    pub truncated: bool,
}

fn clean(s: &str) -> String {
    s.replace([REC, FLD, SUB, '=', '\u{1}', '\u{2}'], " ")
}

pub fn encode(summary: &Summary, devices: &[Device]) -> String {
    let mut out = Vec::new();
    out.push(
        [
            "N".to_string(),
            summary.stored.to_string(),
            summary.capacity.to_string(),
            summary.usage.to_string(),
            summary.devices.to_string(),
            summary.items.0.to_string(),
            summary.items.1.to_string(),
            summary.fluids.0.to_string(),
            summary.fluids.1.to_string(),
            (summary.truncated as u8).to_string(),
        ]
        .join(&FLD.to_string()),
    );
    for (id, p, used, cap, fluid) in &summary.storages {
        out.push(["S".to_string(), clean(id), format!("{},{},{}", p[0], p[1], p[2]), used.to_string(), cap.to_string(), (*fluid as u8).to_string()].join(&FLD.to_string()));
    }
    for d in devices {
        let det: Vec<String> = d.details.iter().map(|(k, v)| format!("{}={}", clean(k), clean(v))).collect();
        out.push(
            [
                "D".to_string(),
                clean(&d.id),
                format!("{},{},{}", d.pos[0], d.pos[1], d.pos[2]),
                d.usage.to_string(),
                (d.active as u8).to_string(),
                d.insert_prio.map(|p| p.to_string()).unwrap_or_default(),
                d.extract_prio.map(|p| p.to_string()).unwrap_or_default(),
                det.join(&SUB.to_string()),
            ]
            .join(&FLD.to_string()),
        );
    }
    out.join(&REC.to_string())
}

fn parse_pos(s: &str) -> Option<[i32; 3]> {
    let v: Vec<i32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

pub fn decode(text: &str) -> (Summary, Vec<Device>) {
    let mut s = Summary::default();
    let mut devs = Vec::new();
    for rec in text.split(REC).filter(|r| !r.is_empty()) {
        let f: Vec<&str> = rec.split(FLD).collect();
        let num = |i: usize| f.get(i).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
        match f.first().copied() {
            Some("N") => {
                s.stored = num(1);
                s.capacity = num(2);
                s.usage = num(3);
                s.devices = num(4);
                s.items = (num(5), num(6));
                s.fluids = (num(7), num(8));
                s.truncated = num(9) != 0;
            }
            Some("S") if f.len() >= 6 => {
                if let Some(p) = parse_pos(f[2]) {
                    s.storages.push((f[1].to_string(), p, num(3), num(4), num(5) != 0));
                }
            }
            Some("D") if f.len() >= 8 => {
                let Some(pos) = parse_pos(f[2]) else { continue };
                let details = f[7]
                    .split(SUB)
                    .filter(|x| !x.is_empty())
                    .filter_map(|kv| kv.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
                    .collect();
                devs.push(Device {
                    id: f[1].to_string(),
                    pos,
                    usage: num(3),
                    active: num(4) != 0,
                    insert_prio: f[5].parse().ok(),
                    extract_prio: f[6].parse().ok(),
                    details,
                });
            }
            _ => {}
        }
    }
    (s, devs)
}

// ------------------------------------------------------------------ server side

fn every(time: i64, pos: [i32; 3], n: i64) -> bool {
    (time + (pos[0] * 7 + pos[2] * 3 + pos[1]) as i64).rem_euclid(n) == 0
}

fn flag(b: bool) -> String {
    if b { "1".into() } else { "0".into() }
}

/// Reads one device for the monitor: its usage, whether it works and its settings.
fn describe(host: &dyn Host, level: LevelRef, net_ok: bool, dim: &str, pos: [i32; 3], id: &str) -> Device {
    let canon = rsnet::canon(id).to_string();
    let n = canon.strip_prefix("refined_storage_horizon:").unwrap_or("").to_string();
    let entity = host.block_entity(level, pos);
    let nbt = entity.and_then(|e| e.data(host)).unwrap_or_default();
    let items: Vec<ItemStack> = match entity {
        Some(e) => (0..16).filter_map(|k| almacen::be_slot(host, e, k)).collect(),
        None => Vec::new(),
    };
    let ids: Vec<String> = items.iter().map(|s| s.item().id(host)).collect();
    let usage = base_usage(&canon) + extra_usage(&canon, &ids);
    let int = |k: &str| almacen::read_int(&nbt, k);
    let rs_ok = crate::rscfg::redstone_ok(host, level, pos, &nbt);
    let active = net_ok && rs_ok;
    let mut d: Vec<(String, String)> = Vec::new();
    let is_port = crate::red::port_kind(&canon).is_some();
    let is_storage = rsnet::node_of(&canon) == Some(rsnet::Node::Drive) || canon == crate::rsextra::EXTERNAL;
    let filtered = is_port || is_storage || n == "interfaz_discos";
    let (mut insert_prio, mut extract_prio) = (None, None);
    if filtered {
        d.push(("rs".into(), int(crate::rscfg::K_RS).clamp(0, 2).to_string()));
        d.push(("fm".into(), flag(int("filtro_gen_modo") != 0)));
        d.push(("fz".into(), flag(int(almacen::FILTER_EXACT_KEY) == 0)));
    }
    if is_storage {
        insert_prio = Some(crate::rscfg::prio_insert(&nbt));
        extract_prio = Some(crate::rscfg::prio_extract(&nbt));
        d.push(("ac".into(), int(crate::rscfg::K_ACCESS).clamp(0, 2).to_string()));
        if int(crate::rscfg::K_VOID) != 0 {
            d.push(("vd".into(), "1".into()));
        }
    }
    match n.as_str() {
        "exportador" => d.push(("sc".into(), int(crate::rscfg::K_SCHED).clamp(0, 2).to_string())),
        "constructor_red" => d.push(("cd".into(), flag(int(crate::rscfg::K_DROP) != 0))),
        "destructor_red" => d.push(("pk".into(), flag(int(crate::rscfg::K_PICKUP) != 0))),
        "detector_red" => {
            d.push(("dm".into(), crate::rscfg::det_mode(&nbt).to_string()));
            d.push(("da".into(), crate::rscfg::det_amount(&nbt).to_string()));
            let lit = level.block_property(host, pos, "powered").or_else(|| level.block_property(host, pos, "lit"));
            d.push(("dp".into(), flag(lit.is_some_and(|v| v == "true"))));
        }
        "transmisor_red" => {
            let r = crate::rs2::wireless_transmitter_range(host, level, pos);
            d.push(("rg".into(), if r.is_finite() && r < 1.0e9 { (r as i64).to_string() } else { "-1".into() }));
        }
        "emisor_red" => {
            let dk = dim.trim_start_matches("minecraft:");
            let links = crate::rs2::links_of(dk, pos);
            d.push(("ts".into(), flag(!links.is_empty() && active)));
            if let Some(r) = links.first() {
                d.push(("rx".into(), format!("{},{},{}", r[0], r[1], r[2])));
            }
        }
        "gestor_seguridad" => {
            let cards = ids.iter().filter(|i| **i == crate::rs2::SECURITY_CARD || **i == crate::rs2::FALLBACK_SECURITY_CARD).count();
            d.push(("sk".into(), cards.to_string()));
        }
        "autocrafteador" => {
            let pats = ids.iter().filter(|i| **i == crate::autocraft::PATTERN_ENCODED || **i == crate::autocraft::PATTERN_PROCESSING).count();
            d.push(("pt".into(), pats.to_string()));
            d.push(("lk".into(), int(crate::autocraft::K_LOCK).to_string()));
            d.push(("vs".into(), flag(int(crate::autocraft::K_HIDDEN) == 0)));
            insert_prio = Some(int(crate::rscfg::K_PRIO));
        }
        "interfaz_discos" => {
            d.push(("tm".into(), int(crate::rscfg::K_TRANSFER).clamp(0, 1).to_string()));
            let disks = ids.iter().filter(|i| almacen::disk_capacity(i) > 0 || crate::fluidos::fluid_capacity(i) > 0).count();
            d.push(("dk".into(), disks.to_string()));
        }
        "relay_red" => {
            let (mode, pass) = crate::rsextra::relay_cfg(dim.trim_start_matches("minecraft:"), pos);
            d.push(("ps".into(), flag(pass & crate::rsextra::PASS_THROUGH != 0)));
            d.push(("pm".into(), (pass & rsnet::PASS_ALL as i32).to_string()));
            d.push(("rs".into(), mode.clamp(0, 2).to_string()));
        }
        _ => {}
    }
    if rsnet::node_of(&canon) == Some(rsnet::Node::Drive) {
        let (mut used, mut cap, mut disks) = (0u64, 0u64, 0u64);
        for st in &items {
            let sid = st.item().id(host);
            let c = almacen::disk_capacity(&sid);
            if c > 0 {
                used += almacen::disk_usage(st).1;
                cap += c;
                disks += 1;
            } else {
                let fc = crate::fluidos::fluid_capacity(&sid);
                if fc > 0 {
                    used += crate::fluidos::entries(st).iter().map(|(_, n)| n).sum::<u64>();
                    cap += fc;
                    disks += 1;
                }
            }
        }
        d.push(("dk".into(), disks.to_string()));
        d.push(("st".into(), format!("{used}/{cap}")));
    }
    // Upgrades (the ports' four slots, the transmitter's range upgrades).
    let ups: Vec<&String> = ids.iter().filter(|i| upgrade_usage(i) > 0 || i.contains("mejora_")).collect();
    if (is_port || n == "transmisor_red") && !ups.is_empty() {
        let list: Vec<String> = ups.iter().map(|s| s.to_string()).collect();
        d.push(("up".into(), list.join(",")));
    }
    Device { id: id.to_string(), pos, usage, active, insert_prio, extract_prio, details: d }
}

/// The storage of one Disk Drive or storage block: (used, capacity, fluid).
fn storage_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(u64, u64, bool)> {
    let e = host.block_entity(level, pos)?;
    let (mut iu, mut ic, mut fu, mut fc) = (0u64, 0u64, 0u64, 0u64);
    for k in 0..16 {
        let Some(st) = almacen::be_slot(host, e, k) else { continue };
        let id = st.item().id(host);
        let c = almacen::disk_capacity(&id);
        if c > 0 {
            iu += almacen::disk_usage(&st).1;
            ic += c;
            continue;
        }
        let f = crate::fluidos::fluid_capacity(&id);
        if f > 0 {
            fu += crate::fluidos::entries(&st).iter().map(|(_, n)| n).sum::<u64>();
            fc += f;
        }
    }
    if ic > 0 {
        Some((iu, ic, false))
    } else if fc > 0 {
        Some((fu, fc, true))
    } else {
        None
    }
}

/// Builds what the monitor shows for the network at `pos`.
pub fn build(host: &mut dyn ServerHost, level: LevelRef, dim: &str, pos: [i32; 3], time: i64) -> (bool, String, usize) {
    let net = rsnet::network(&*host, level, dim, pos, time);
    let ok = rsnet::active(&net, time) && rsnet::problem(&net, time).is_none();
    let mut devices = Vec::new();
    let mut usage = 0u64;
    for &p in net.shape.members.iter() {
        let Some(b) = level.block(&*host, p) else { continue };
        let id = b.id(&*host);
        if rsnet::node_of(&id).is_none() {
            continue;
        }
        let dev = describe(&*host, level, ok, dim, p, &id);
        usage += dev.usage;
        if devices.len() < MAX_DEVICES {
            devices.push(dev);
        }
    }
    let mut summary = Summary { usage, devices: net.shape.members.len() as u64, truncated: net.shape.truncated || net.shape.members.len() > MAX_DEVICES, ..Default::default() };
    if !net.shape.controllers.is_empty() {
        summary.stored = rsnet::stored(host, level, &net, time);
        summary.capacity = if net.shape.creative.is_empty() {
            crate::energia::CONTROLLER_CAPACITY as u64 * net.shape.controllers.len() as u64
        } else {
            rsnet::CREATIVE_ENERGY
        };
    }
    for &p in &net.shape.drives {
        let Some((used, cap, fluid)) = storage_of(&*host, level, p) else { continue };
        if fluid {
            summary.fluids.0 += used;
            summary.fluids.1 += cap;
        } else {
            summary.items.0 += used;
            summary.items.1 += cap;
        }
        if summary.storages.len() < MAX_STORAGES {
            let id = level.block(&*host, p).map(|b| b.id(&*host)).unwrap_or_default();
            summary.storages.push((id, p, used, cap, fluid));
        }
    }
    let n = devices.len();
    (ok, encode(&summary, &devices), n)
}

#[allow(dead_code)] // reserved menu button id
pub const MB_GROUP: i32 = 980;

/// The Network Monitor block (RS 2's Network Monitor).
pub struct NetworkMonitor;

#[mod_api::horizon_part]
impl BlockPart for NetworkMonitor {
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
    fn state_for_placement(&self, _l: &dyn LevelHost, _e: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        None
    }
    fn affect_neighbors_after_removal(&self, _l: &dyn LevelHost, _e: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for NetworkMonitor {
    fn block_entity_ticks(&self, _h: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else { return };
        let time = level.game_time(&*host).unwrap_or(0);
        if !every(time, pos, 10) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let key = (dim.clone(), pos);
        let net = rsnet::network(&*host, level, &dim, pos, time);
        let ok = rsnet::active(&net, time) && rsnet::problem(&net, time).is_none();
        rsnet::show_active(host, level, pos, ok);
        let watched = almacen::with(&almacen::VIEWERS, |v| v.get(&key).is_some_and(|&t| time - t <= 40 && time >= t));
        let mut data = vec![ok as i32, net.shape.members.len().min(32767) as i32];
        if watched {
            let (ok, status, n) = build(host, level, &dim, pos, time);
            let version = almacen::version_of(std::iter::once(status.as_str()));
            let listing = almacen::Listing { version, power: ok, items: Vec::new(), filter: Vec::new(), output: String::new(), status };
            almacen::with(&almacen::LISTINGS, |m| {
                m.insert(key, listing);
            });
            data[1] = n.min(32767) as i32;
        }
        data.resize(8, 0);
        if event.entity.data != data {
            event.entity.data = data;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
    fn menu_button(&self, _host: &mut dyn ServerHost, _event: &mut MenuButtonEvent<'_>) {}
    fn screen(&self, _h: &dyn Host, _e: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: SCREEN_W,
            height: SCREEN_H,
            slots: vec![],
            inventory_y: 1000.0,
            inventory_x: MAIN_X + 8.0,
            own_labels: true,
            own_background: true,
            recipe_book: None,
            recipe_book_toggle: None,
            ..Default::default()
        })
    }
    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let _ = almacen::client_touch();
        let mouse = *MOUSE.lock().unwrap_or_else(|e| e.into_inner());
        draw_screen(host, &mut *event.draw, event.origin, event.data, mouse);
    }
    fn screen_tooltip(&self, host: &dyn ClientHost, e: &mut ScreenTooltipEvent<'_>) {
        let start = e.lines.len();
        screen_tip(host, e.at, e.data, &mut e.lines);
        let _ = start;
    }
    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        click(host, event.at, event.right);
        None
    }
}


/// Menu part used only when the Wireless Network Monitor opens a blockless snapshot.
/// Physical Network Monitor blocks continue to use their BlockEntityPart screen above.
pub struct NetworkMonitorMenu;

#[mod_api::horizon_part]
impl MenuPart for NetworkMonitorMenu {
    fn menu_screen(
        &self,
        _host: &dyn ClientHost,
        event: &mut MenuScreenEvent<'_>,
    ) -> Option<Screen> {
        if event.menu != MENU {
            return None;
        }
        Some(Screen {
            width: SCREEN_W,
            height: SCREEN_H,
            slots: vec![],
            inventory_x: MAIN_X + 8.0,
            inventory_y: 1000.0,
            own_labels: true,
            own_background: true,
            ..Default::default()
        })
    }

    fn menu_screen_draw(&self, host: &dyn ClientHost, event: &mut MenuScreenDrawEvent<'_>) {
        if event.menu != MENU {
            return;
        }
        let extra = host.screen_extra_data().unwrap_or_default();
        let power = extra.first().copied().unwrap_or(0) != 0;
        let data = [power as i32];
        let mouse = *MOUSE.lock().unwrap_or_else(|e| e.into_inner());
        draw_screen(host, &mut *event.draw, event.origin, &data, mouse);
    }

    fn menu_screen_click(
        &self,
        host: &dyn ClientHost,
        event: &mut MenuScreenClickEvent<'_>,
    ) -> Option<i32> {
        if event.menu == MENU {
            click(host, event.at, event.right);
        }
        None
    }

    fn menu_screen_tooltip(
        &self,
        host: &dyn ClientHost,
        event: &mut MenuScreenTooltipEvent<'_>,
    ) {
        if event.menu == MENU {
            screen_tip(host, event.at, &[1], &mut event.lines);
        }
    }
}

// ------------------------------------------------------------------ client: layout

const MAIN_TEX: &str = "refined_storage_horizon:gui/rs/network_monitor";
const DEV_TEX: &str = "refined_storage_horizon:gui/rs/nm_devices";
const ICONS: &str = "refined_storage_horizon:gui/rs/nm_botones";
const SEARCH_ICON: &str = "refined_storage_horizon:gui/rs/search";
const DARK: u32 = 0xFF40_4040;
const LIGHT: u32 = 0xFFFF_FFFF;
const GRAY: u32 = 0xFF70_7070;
const HEAD: u32 = 0xFF1E_3A6E;

pub const ROWS: usize = 7;
const ROW_H: f32 = 18.0;
/// Side buttons live in 0..18; the devices panel and the main panel (193) follow.
const DEV_X: f32 = 22.0;
/// RS 2's devices panel is 91 wide, which leaves room for four or five letters of a name
/// next to the icon and the expand arrow. 2.5.0 stretches its plain middle (texture columns
/// 40..60, all identical) by this much so names like «Controlador» or «Unidad de disco» read whole.
const DEV_EXTRA: f32 = 40.0;
const DEV_W: f32 = 91.0 + DEV_EXTRA;
const MAIN_X: f32 = DEV_X + DEV_W;
const MAIN_W: f32 = 193.0;
pub const SCREEN_W: f32 = MAIN_X + MAIN_W;
pub const SCREEN_H: f32 = 20.0 + ROW_H * ROWS as f32 + 8.0;
const LIST: [f32; 4] = [DEV_X + 8.0, 20.0, 64.0 + DEV_EXTRA, ROW_H * ROWS as f32];
const LIST_BAR: [f32; 4] = [DEV_X + 74.0 + DEV_EXTRA, 20.0, 12.0, ROW_H * ROWS as f32];
const SEARCH: [f32; 4] = [DEV_X + 22.0, 6.0, 64.0 + DEV_EXTRA, 10.0];
/// Width of a row's expand arrow button.
const ARROW_W: f32 = 16.0;
/// Where a row's name starts (after the 16 px icon) and the gap kept before its right edge.
const NAME_X: f32 = 20.0;
const NAME_GAP: f32 = 3.0;

/// The name area of a list row `w` wide: (x offset, max width). A selected (pressed) row
/// moves its text one pixel right and down, so the width shrinks by that pixel to keep it
/// clear of the expand arrow.
pub fn name_area(w: f32, selected: bool) -> (f32, f32) {
    let shift = if selected { 1.0 } else { 0.0 };
    (NAME_X + shift, (w - NAME_X - NAME_GAP - shift).max(0.0))
}
const DETAILS: [f32; 4] = [MAIN_X + 8.0, 20.0, 160.0, ROW_H * ROWS as f32];
const DETAILS_BAR: [f32; 4] = [MAIN_X + 174.0, 20.0, 12.0, ROW_H * ROWS as f32];
const LINE_H: f32 = 10.0;

fn side_rect(i: usize) -> [f32; 4] {
    [0.0, 5.0 + 22.0 * i as f32, 18.0, 18.0]
}

// ------------------------------------------------------------------ client: state

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Sel {
    Group(String),
    Category(u8),
    Device([i32; 3]),
}

#[derive(Default)]
struct Client {
    search: String,
    focused: bool,
    /// 0 device type, 1 device category, 2 none (RS 2's group type).
    group: u8,
    /// 0 all, 1..=8 one category.
    view: u8,
    /// 0 name, 1 energy usage, 2 insert priority, 3 extract priority.
    sort: u8,
    descending: bool,
    sel: Option<Sel>,
    expanded: HashSet<String>,
    list_scroll: usize,
    details_scroll: usize,
    names: HashMap<String, String>,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

/// Mouse position relative to the screen origin, refreshed after every frame of our screen
/// (`screen_draw` does not carry the mouse, so the hover lags one frame).
static MOUSE: Mutex<[f32; 2]> = Mutex::new([-1000.0, -1000.0]);

pub fn set_mouse(screen: &ScreenView<'_>) {
    *MOUSE.lock().unwrap_or_else(|e| e.into_inner()) = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
}

fn client<R>(f: impl FnOnce(&mut Client) -> R) -> R {
    almacen::with(&CLIENT, f)
}

pub fn closed() {
    client(|c| {
        c.focused = false;
    });
    *MOUSE.lock().unwrap_or_else(|e| e.into_inner()) = [-1000.0, -1000.0];
}

/// A device's name as the player's game gives it (its block item), cached.
fn name_of(host: &dyn ClientHost, id: &str) -> String {
    if let Some(n) = client(|c| c.names.get(id).cloned()) {
        return n;
    }
    let n = Identifier::parse(id)
        .ok()
        .and_then(|i| host.item_key(&i))
        .and_then(|k| ItemStack::new(k, 1))
        .map(|st| host.hover_name(&st))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| tr!("rsh.nm_unknown_device").to_string());
    client(|c| {
        if c.names.len() > 1024 {
            c.names.clear();
        }
        c.names.insert(id.to_string(), n.clone());
    });
    n
}

/// One row of the device list.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Page,
    /// A device type (canonical id) with its devices' indices.
    Group(String, Vec<usize>, bool),
    Category(u8, Vec<usize>, bool),
    /// A device; `indent` under an expanded group.
    Device(usize, bool),
}

/// Sorts device indices as RS 2's sorting type and direction say.
pub fn sort_devices(devs: &[Device], names: &[String], idx: &mut [usize], sort: u8, descending: bool) {
    idx.sort_by(|&a, &b| {
        let o = match sort {
            1 => devs[a].usage.cmp(&devs[b].usage),
            2 => devs[a].insert_prio.unwrap_or(i32::MIN).cmp(&devs[b].insert_prio.unwrap_or(i32::MIN)),
            3 => devs[a].extract_prio.unwrap_or(i32::MIN).cmp(&devs[b].extract_prio.unwrap_or(i32::MIN)),
            _ => std::cmp::Ordering::Equal,
        };
        let o = o.then_with(|| names[a].to_lowercase().cmp(&names[b].to_lowercase())).then_with(|| devs[a].pos.cmp(&devs[b].pos));
        if descending { o.reverse() } else { o }
    });
}

/// The rows the list shows for a group type, view type, sort and search (RS 2's layout: the
/// Network page first, unless a search is typed).
#[allow(clippy::too_many_arguments)]
pub fn rows_for(devs: &[Device], names: &[String], group: u8, view: u8, sort: u8, descending: bool, search: &str, expanded: &HashSet<String>) -> Vec<Row> {
    let q = search.trim().to_lowercase();
    let mut idx: Vec<usize> = (0..devs.len())
        .filter(|&i| view == 0 || category(rsnet::canon(&devs[i].id)) + 1 == view)
        .filter(|&i| q.is_empty() || names[i].to_lowercase().contains(&q))
        .collect();
    sort_devices(devs, names, &mut idx, sort, descending);
    let mut rows = Vec::new();
    if q.is_empty() {
        rows.push(Row::Page);
    }
    match group {
        0 => {
            let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
            for &i in &idx {
                let c = rsnet::canon(&devs[i].id).to_string();
                match groups.iter_mut().find(|g| g.0 == c) {
                    Some(g) => g.1.push(i),
                    None => groups.push((c, vec![i])),
                }
            }
            // Groups by their (first device's) name; the direction applies to them too.
            groups.sort_by(|a, b| {
                let o = names[a.1[0]].to_lowercase().cmp(&names[b.1[0]].to_lowercase());
                if descending && sort == 0 { o.reverse() } else { o }
            });
            for (c, v) in groups {
                let open = expanded.contains(&c);
                rows.push(Row::Group(c.clone(), v.clone(), open));
                if open {
                    rows.extend(v.into_iter().map(|i| Row::Device(i, true)));
                }
            }
        }
        1 => {
            for cat in 0..CATEGORIES as u8 {
                let v: Vec<usize> = idx.iter().copied().filter(|&i| category(rsnet::canon(&devs[i].id)) == cat).collect();
                if v.is_empty() {
                    continue;
                }
                let key = format!("#cat{cat}");
                let open = expanded.contains(&key);
                rows.push(Row::Category(cat, v.clone(), open));
                if open {
                    rows.extend(v.into_iter().map(|i| Row::Device(i, true)));
                }
            }
        }
        _ => rows.extend(idx.into_iter().map(|i| Row::Device(i, false))),
    }
    rows
}

struct View {
    summary: Summary,
    devs: Vec<Device>,
    names: Vec<String>,
    rows: Vec<Row>,
}

fn view(host: &dyn ClientHost) -> View {
    let status = if host.screen_pos().is_none() {
        host.screen_extra_data()
            .and_then(|extra| extra.get(1..).map(|bytes| String::from_utf8_lossy(bytes).into_owned()))
            .unwrap_or_else(|| almacen::client_rows().1)
    } else {
        almacen::client_rows().1
    };
    let (summary, devs) = decode(&status);
    let names: Vec<String> = devs.iter().map(|d| name_of(host, &d.id)).collect();
    let rows = client(|c| rows_for(&devs, &names, c.group, c.view, c.sort, c.descending, &c.search, &c.expanded));
    View { summary, devs, names, rows }
}

// ------------------------------------------------------------------ client: details text

fn yes_no(v: &str) -> String {
    if v == "1" { tr!("rsh.yes_3").to_string() } else { tr!("rsh.no_3").to_string() }
}

/// The lines of one device's details (RS 2's element renderers, as text).
fn detail_lines(host: &dyn ClientHost, d: &Device) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    out.push((tr!("rsh.nm_position", d.pos[0], d.pos[1], d.pos[2]), DARK));
    if let Some(p) = d.insert_prio {
        if d.extract_prio.is_some_and(|e| e != p) {
            out.push((tr!("rsh.nm_insert_priority", p), DARK));
            out.push((tr!("rsh.nm_extract_priority", d.extract_prio.unwrap_or(0)), DARK));
        } else {
            out.push((tr!("rsh.nm_priority", p), DARK));
        }
    }
    for (k, v) in &d.details {
        let line = match k.as_str() {
            "rs" => tr!(
                "rsh.nm_redstone_mode",
                match v.as_str() {
                    "1" => tr!("rsh.works_only_with_a_signal"),
                    "2" => tr!("rsh.works_only_without_a_signal"),
                    _ => tr!("rsh.ignores_redstone"),
                }
            ),
            "fm" => tr!("rsh.nm_filter_mode", if v == "1" { tr!("rsh.nm_blocklist") } else { tr!("rsh.nm_allowlist") }),
            "fz" => tr!("rsh.nm_fuzzy_mode", yes_no(v)),
            "ac" => tr!(
                "rsh.nm_access_mode",
                match v.as_str() {
                    "1" => tr!("rsh.insert_only"),
                    "2" => tr!("rsh.extract_only"),
                    _ => tr!("rsh.insert_and_extract"),
                }
            ),
            "vd" => tr!("rsh.nm_void_excess").to_string(),
            "sc" => tr!(
                "rsh.nm_scheduling_mode",
                match v.as_str() {
                    "1" => tr!("rsh.nm_round_robin"),
                    "2" => tr!("rsh.nm_random"),
                    _ => tr!("rsh.nm_default"),
                }
            ),
            "cd" => tr!("rsh.nm_drop_items", yes_no(v)),
            "pk" => tr!("rsh.nm_pickup_items", yes_no(v)),
            "dm" => tr!(
                "rsh.nm_detector_mode",
                match v.as_str() {
                    "0" => tr!("rsh.nm_under_amount"),
                    "1" => tr!("rsh.nm_on_amount"),
                    _ => tr!("rsh.nm_above_amount"),
                }
            ),
            "da" => tr!("rsh.nm_amount", v),
            "dp" => tr!("rsh.nm_emitting_redstone", yes_no(v)),
            "rg" => {
                if v == "-1" {
                    tr!("rsh.nm_range_infinite").to_string()
                } else {
                    tr!("rsh.nm_range", v)
                }
            }
            "ts" => tr!("rsh.nm_status", if v == "1" { tr!("rsh.nm_transmitting") } else { tr!("rsh.nm_not_transmitting") }),
            "rx" => tr!("rsh.nm_receiver", v.replace(',', ", ")),
            "sk" => {
                if v == "0" {
                    tr!("rsh.nm_no_security_cards").to_string()
                } else {
                    tr!("rsh.nm_security_cards", v)
                }
            }
            "pt" => tr!("rsh.nm_patterns", v),
            "lk" => tr!("rsh.nm_lock_mode", lock_name(v)),
            "vs" => tr!("rsh.nm_visible_to_manager", yes_no(v)),
            "tm" => tr!("rsh.nm_transfer_mode", if v == "1" { tr!("rsh.nm_extract_from_network") } else { tr!("rsh.nm_insert_into_network") }),
            "dk" => tr!("rsh.nm_disks", v),
            "st" => {
                let (u, c) = v.split_once('/').unwrap_or(("0", "0"));
                let (u, c) = (u.parse::<u64>().unwrap_or(0), c.parse::<u64>().unwrap_or(0));
                tr!("rsh.nm_stored", almacen::thousands(u), almacen::thousands(c), percent(u, c))
            }
            "ps" => tr!("rsh.nm_pass_through", yes_no(v)),
            "pm" => {
                let m: i32 = v.parse().unwrap_or(0);
                let mut names = Vec::new();
                for (bit, key) in [(1, "rsh.nm_relay_energy"), (2, "rsh.nm_relay_security"), (4, "rsh.nm_relay_storage"), (8, "rsh.nm_relay_autocrafting")] {
                    if m & bit != 0 {
                        names.push(crate::lang::get(key).to_string());
                    }
                }
                tr!("rsh.nm_passing_through", if names.is_empty() { "-".to_string() } else { names.join(", ") })
            }
            "up" => {
                out.push((tr!("rsh.nm_upgrades").to_string(), DARK));
                for u in v.split(',').filter(|x| !x.is_empty()) {
                    out.push((format!("  {}", name_of(host, u)), GRAY));
                }
                continue;
            }
            _ => continue,
        };
        out.push((line, DARK));
    }
    out
}

fn lock_name(v: &str) -> String {
    let k = match v {
        "1" => "rsh.nm_lock_redstone_pulse",
        "2" => "rsh.nm_lock_connected_empty",
        "3" => "rsh.nm_lock_all_outputs",
        "4" => "rsh.nm_lock_high_redstone",
        "5" => "rsh.nm_lock_low_redstone",
        _ => "rsh.nm_lock_never",
    };
    crate::lang::get(k).to_string()
}

fn percent(u: u64, c: u64) -> u64 {
    if c == 0 { 0 } else { (u as u128 * 100 / c as u128) as u64 }
}

/// What the details panel shows now: (header left, header right, lines).
fn details(host: &dyn ClientHost, v: &View, power: bool) -> (String, String, Vec<(String, u32)>) {
    let sel = client(|c| c.sel.clone());
    let s = &v.summary;
    let net_page = || {
        let mut l: Vec<(String, u32)> = Vec::new();
        l.push((tr!("rsh.nm_energy").to_string(), HEAD));
        l.push((tr!("rsh.nm_stored", almacen::thousands(s.stored), almacen::thousands(s.capacity), percent(s.stored, s.capacity)), DARK));
        l.push((tr!("rsh.nm_usage_per_tick", almacen::thousands(s.usage)), DARK));
        l.push((tr!("rsh.nm_devices", s.devices), DARK));
        l.push((String::new(), DARK));
        l.push((tr!("rsh.nm_storage_disks_and_blocks").to_string(), HEAD));
        if s.items.1 > 0 {
            l.push((tr!("rsh.nm_items", almacen::thousands(s.items.0), almacen::thousands(s.items.1), percent(s.items.0, s.items.1)), DARK));
        }
        if s.fluids.1 > 0 {
            l.push((tr!("rsh.nm_fluids", almacen::fluid_amount(s.fluids.0), almacen::fluid_amount(s.fluids.1), percent(s.fluids.0, s.fluids.1)), DARK));
        }
        if s.storages.is_empty() {
            l.push((tr!("rsh.nm_no_storage").to_string(), GRAY));
        }
        for (id, p, used, cap, fluid) in &s.storages {
            l.push((format!("{} ({}, {}, {})", name_of(host, id), p[0], p[1], p[2]), DARK));
            let amount = if *fluid {
                format!("  {} / {} ({}%)", almacen::fluid_amount(*used), almacen::fluid_amount(*cap), percent(*used, *cap))
            } else {
                format!("  {} / {} ({}%)", almacen::thousands(*used), almacen::thousands(*cap), percent(*used, *cap))
            };
            l.push((amount, GRAY));
        }
        if s.truncated {
            l.push((tr!("rsh.nm_truncated").to_string(), 0xFFB0_2020));
        }
        l
    };
    if !power {
        return (tr!("rsh.nm_network").to_string(), tr!("rsh.nm_inactive").to_string(), vec![(tr!("rsh.the_network_is_not_working").to_string(), 0xFFB0_2020)]);
    }
    let group_lines = |idx: &[usize]| {
        let mut l: Vec<(String, u32)> = Vec::new();
        for &i in idx {
            let d = &v.devs[i];
            l.push((format!("{} ({}, {}, {})", v.names[i], d.pos[0], d.pos[1], d.pos[2]), if d.active { DARK } else { 0xFFB0_2020 }));
            l.push((format!("  {}", tr!("rsh.nm_usage_per_tick", d.usage)), GRAY));
        }
        l
    };
    match sel {
        Some(Sel::Device(p)) => match v.devs.iter().position(|d| d.pos == p) {
            Some(i) => {
                let d = &v.devs[i];
                let mut l = vec![(v.names[i].clone(), HEAD)];
                l.extend(detail_lines(host, d));
                (tr!("rsh.nm_energy_usage_per_tick", d.usage), if d.active { tr!("rsh.nm_active").to_string() } else { tr!("rsh.nm_inactive").to_string() }, l)
            }
            None => (tr!("rsh.nm_network").to_string(), String::new(), net_page()),
        },
        Some(Sel::Group(g)) => {
            let idx: Vec<usize> = (0..v.devs.len()).filter(|&i| rsnet::canon(&v.devs[i].id) == g).collect();
            if idx.is_empty() {
                return (tr!("rsh.nm_network").to_string(), String::new(), net_page());
            }
            let total: u64 = idx.iter().map(|&i| v.devs[i].usage).sum();
            let mut l = vec![(format!("{} ×{}", v.names[idx[0]], idx.len()), HEAD)];
            l.extend(group_lines(&idx));
            (tr!("rsh.nm_energy_usage_per_tick", total), String::new(), l)
        }
        Some(Sel::Category(c)) => {
            let idx: Vec<usize> = (0..v.devs.len()).filter(|&i| category(rsnet::canon(&v.devs[i].id)) == c).collect();
            let total: u64 = idx.iter().map(|&i| v.devs[i].usage).sum();
            let mut l = vec![(crate::lang::get(category_key(c)).to_string(), HEAD)];
            if idx.is_empty() {
                l.push((tr!("rsh.nm_no_devices_of_category").to_string(), GRAY));
            }
            l.extend(group_lines(&idx));
            (tr!("rsh.nm_energy_usage_per_tick", total), String::new(), l)
        }
        None => (tr!("rsh.nm_network").to_string(), String::new(), net_page()),
    }
}

// ------------------------------------------------------------------ client: drawing

const SMALL: f32 = 0.75;

/// Text at RS 2's small size (cut to `max_w` screen pixels).
fn small_text(draw: &mut dyn DrawContext, s: &str, at: [f32; 2], max_w: f32, color: u32, shadow: bool) {
    let mut t = s.to_string();
    if draw.text_width(&t) * SMALL > max_w {
        while !t.is_empty() && draw.text_width(&format!("{t}…")) * SMALL > max_w {
            t.pop();
        }
        t = format!("{}…", t.trim_end());
    }
    let ops = vec![mod_api::client::hud_layout::PoseOp::Translate(at[0], at[1]), mod_api::client::hud_layout::PoseOp::Scale(SMALL, SMALL)];
    let draws = [GuiDraw::Push(ops), GuiDraw::Text { text: Text::literal(&t), x: 0, y: 0, color, shadow }, GuiDraw::Pop];
    if draw.gui_paint(&draws).is_err() {
        text_fit(draw, s, at, max_w, color, shadow);
    }
}

/// A vanilla button (the game's own `widget/button` sprites) of any size.
fn button_bg(draw: &mut dyn DrawContext, r: [f32; 4], state: u8) {
    let sprite = match state {
        1 => "minecraft:widget/button_highlighted",
        2 => "minecraft:widget/button_disabled",
        _ => "minecraft:widget/button",
    };
    let hw = (r[2] / 2.0).floor();
    let rw = r[2] - hw;
    let h = r[3] - 1.0;
    let ok = draw.sprite(sprite, [0.0, 0.0, hw, h], [r[0], r[1], hw, h], None)
        && draw.sprite(sprite, [200.0 - rw, 0.0, rw, h], [r[0] + hw, r[1], rw, h], None)
        && draw.sprite(sprite, [0.0, 19.0, hw, 1.0], [r[0], r[1] + h, hw, 1.0], None)
        && draw.sprite(sprite, [200.0 - rw, 19.0, rw, 1.0], [r[0] + hw, r[1] + h, rw, 1.0], None);
    if !ok {
        let (outer, inner) = match state {
            1 => (0xFFFF_FFFF, 0xFF7E_88BF),
            2 => (0xFF20_2020, 0xFF4A_4A4A),
            _ => (0xFF00_0000, 0xFF6F_6F6F),
        };
        draw.fill(r, outer);
        draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], inner);
    }
}

fn icon(draw: &mut dyn DrawContext, i: u8, at: [f32; 2]) {
    if !draw.sprite(ICONS, [i as f32 * 16.0, 0.0, 16.0, 16.0], [at[0], at[1], 16.0, 16.0], None) {
        draw.text("?", [at[0] + 5.0, at[1] + 4.0], 0xFFFF_FFFF, true);
    }
}

fn side_button(draw: &mut dyn DrawContext, o: [f32; 2], i: usize, ic: u8) {
    let r = side_rect(i);
    let (x, y) = (o[0] + r[0], o[1] + r[1]);
    if !draw.sprite(crate::rscfg::SHEET, [0.0, 32.0, 18.0, 18.0], [x, y, 18.0, 18.0], None) {
        almacen::draw_side_button(draw, o, r, 14, false);
    }
    icon(draw, ic, [x + 1.0, y + 1.0]);
}

fn item_icon(host: &dyn ClientHost, draw: &mut dyn DrawContext, id: &str, at: [f32; 2]) {
    if let Some(key) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) {
        draw.item(key, at, 16.0);
    }
}

/// The main panel and the devices panel, stretched to [`ROWS`] rows as RS 2 stretches them.
fn backgrounds(draw: &mut dyn DrawContext, o: [f32; 2]) {
    let rows = ROWS as f32;
    let mx = o[0] + MAIN_X;
    let ok = draw.sprite(MAIN_TEX, [0.0, 0.0, MAIN_W, 20.0], [mx, o[1], MAIN_W, 20.0], None);
    if ok {
        for r in 0..ROWS {
            draw.sprite(MAIN_TEX, [0.0, 20.0, MAIN_W, ROW_H], [mx, o[1] + 20.0 + ROW_H * r as f32, MAIN_W, ROW_H], None);
        }
        draw.sprite(MAIN_TEX, [0.0, 72.0, MAIN_W, 8.0], [mx, o[1] + 20.0 + ROW_H * rows, MAIN_W, 8.0], None);
    } else {
        almacen::draw_panel_bg(draw, mx, o[1], MAIN_W, SCREEN_H);
        draw_inset(draw, [o[0] + DETAILS[0] - 1.0, o[1] + DETAILS[1] - 1.0, DETAILS[2] + 2.0, DETAILS[3] + 1.0], 0xFFDB_DBDB);
        draw_inset(draw, [o[0] + DETAILS_BAR[0] - 1.0, o[1] + DETAILS_BAR[1] - 1.0, 14.0, DETAILS_BAR[3] + 1.0], 0xFF8B_8B8B);
    }
    let dx = o[0] + DEV_X;
    let ok = dev_band(draw, dx, 0.0, 20.0, o[1]);
    if ok {
        for r in 0..ROWS {
            dev_band(draw, dx, 20.0, ROW_H, o[1] + 20.0 + ROW_H * r as f32);
        }
        dev_band(draw, dx, 38.0, 8.0, o[1] + 20.0 + ROW_H * rows);
    } else {
        almacen::draw_panel_bg(draw, dx, o[1], DEV_W + 3.0, SCREEN_H);
        draw_inset(draw, [o[0] + LIST[0] - 1.0, o[1] + LIST[1] - 1.0, LIST[2] + 2.0, LIST[3] + 1.0], 0xFFDB_DBDB);
        draw_inset(draw, [o[0] + LIST_BAR[0] - 1.0, o[1] + LIST_BAR[1] - 1.0, 14.0, LIST_BAR[3] + 1.0], 0xFF8B_8B8B);
        draw_inset(draw, [o[0] + SEARCH[0] - 1.0, o[1] + SEARCH[1] - 1.0, SEARCH[2], SEARCH[3] + 2.0], 0xFF8B_8B8B);
    }
}

/// One horizontal band (texture rows `sy..sy+h`) of the devices panel, widened by
/// [`DEV_EXTRA`]: columns 0..40, the plain middle 40..60 tiled, then 40..91.
fn dev_band(draw: &mut dyn DrawContext, dx: f32, sy: f32, h: f32, y: f32) -> bool {
    let mut ok = draw.sprite(DEV_TEX, [0.0, sy, 40.0, h], [dx, y, 40.0, h], None);
    let mut off = 0.0;
    while ok && off < DEV_EXTRA {
        let w = (DEV_EXTRA - off).min(20.0);
        ok = draw.sprite(DEV_TEX, [40.0, sy, w, h], [dx + 40.0 + off, y, w, h], None);
        off += w;
    }
    ok && draw.sprite(DEV_TEX, [40.0, sy, 51.0, h], [dx + 40.0 + DEV_EXTRA, y, 51.0, h], None)
}

fn scroll_knob(draw: &mut dyn DrawContext, o: [f32; 2], bar: [f32; 4], pos: usize, max: usize) {
    let t = if max > 0 { pos as f32 / max as f32 } else { 0.0 };
    let ky = o[1] + bar[1] + t * (bar[3] - 15.0);
    let knob = if max > 0 { "minecraft:container/creative_inventory/scroller" } else { "minecraft:container/creative_inventory/scroller_disabled" };
    if !draw.sprite(knob, [0.0, 0.0, 12.0, 15.0], [o[0] + bar[0], ky, 12.0, 15.0], None) {
        draw_inset(draw, [o[0] + bar[0], ky, 12.0, 15.0], if max > 0 { 0xFFC6_C6C6 } else { 0xFF9A_9A9A });
    }
}

/// How many detail lines fit under the header.
const DETAIL_LINES: usize = ((ROW_H * ROWS as f32 - 16.0) / LINE_H) as usize;

fn row_selected(row: &Row, sel: &Option<Sel>, devs: &[Device]) -> bool {
    match (row, sel) {
        (Row::Page, None) => true,
        (Row::Group(g, _, _), Some(Sel::Group(s))) => g == s,
        (Row::Category(c, _, _), Some(Sel::Category(s))) => c == s,
        (Row::Device(i, _), Some(Sel::Device(p))) => devs.get(*i).is_some_and(|d| d.pos == *p),
        _ => false,
    }
}

fn draw_screen(host: &dyn ClientHost, draw: &mut dyn DrawContext, o: [f32; 2], data: &[i32], mouse: [f32; 2]) {
    let power = data.first().copied().unwrap_or(0) != 0;
    let v = view(host);
    let (search, focused, group, viewt, sort, desc, sel) = client(|c| {
        let max = v.rows.len().saturating_sub(ROWS);
        c.list_scroll = c.list_scroll.min(max);
        (c.search.clone(), c.focused, c.group, c.view, c.sort, c.descending, c.sel.clone())
    });
    // Side buttons: group type, view type, sorting direction, sorting type (RS 2's order).
    side_button(draw, o, 0, group.min(2));
    side_button(draw, o, 1, if viewt == 0 { 3 } else { 4 });
    side_button(draw, o, 2, if desc { 6 } else { 5 });
    side_button(draw, o, 3, 7 + sort.min(3));
    backgrounds(draw, o);
    // Search field and its icon, as RS 2's devices panel.
    if !draw.sprite(SEARCH_ICON, [0.0, 0.0, 12.0, 12.0], [o[0] + DEV_X + 7.0, o[1] + 5.0, 12.0, 12.0], None) {
        draw.text("?", [o[0] + DEV_X + 10.0, o[1] + 7.0], DARK, false);
    }
    let shown = if focused { format!("{search}_") } else { search.clone() };
    text_fit(draw, &shown, [o[0] + SEARCH[0] + 3.0, o[1] + SEARCH[1] + 1.0], SEARCH[2] - 6.0, LIGHT, true);
    text_fit(draw, tr!("rsh.nm_title"), [o[0] + MAIN_X + 7.0, o[1] + 6.0], MAIN_W - 14.0, DARK, false);
    // The device list.
    let scroll = client(|c| c.list_scroll);
    let clipped = draw.push_clip([o[0] + LIST[0], o[1] + LIST[1], LIST[2], LIST[3]]).is_ok();
    if power {
        for r in 0..ROWS {
            let Some(row) = v.rows.get(scroll + r) else { break };
            let y = o[1] + LIST[1] + ROW_H * r as f32;
            let indent = matches!(row, Row::Device(_, true));
            let x = o[0] + LIST[0] + if indent { 4.0 } else { 0.0 };
            let expandable = matches!(row, Row::Group(..) | Row::Category(..));
            let w = LIST[2] - if indent { 4.0 } else { 0.0 } - if expandable { ARROW_W } else { 0.0 };
            let rect = [x, y, w, ROW_H];
            let hovered = inside_rect(rect, [mouse[0] + o[0], mouse[1] + o[1]]);
            let selected = row_selected(row, &sel, &v.devs);
            button_bg(draw, rect, if selected { 2 } else if hovered { 1 } else { 0 });
            let (nx, nw) = name_area(w, selected);
            let ny = y + 6.0 + if selected { 1.0 } else { 0.0 };
            if indent {
                draw.fill([x - 3.0, y, 1.0, ROW_H], 0xFF60_6060);
            }
            match row {
                Row::Page => small_text(draw, tr!("rsh.nm_network"), [x + 4.0 + nx - NAME_X, ny], w - 4.0 - NAME_GAP - (nx - NAME_X), LIGHT, true),
                Row::Group(g, idx, open) => {
                    let id = idx.first().map(|&i| v.devs[i].id.clone()).unwrap_or_else(|| g.clone());
                    item_icon(host, draw, &id, [x + 1.0, y + 1.0]);
                    almacen::small_count(draw, &idx.len().to_string(), x + 1.0, y + 1.0);
                    let name = idx.first().map(|&i| v.names[i].clone()).unwrap_or_default();
                    small_text(draw, &name, [x + nx, ny], nw, LIGHT, true);
                    let ex = [x + w, y, ARROW_W, ROW_H];
                    button_bg(draw, ex, if inside_rect(ex, [mouse[0] + o[0], mouse[1] + o[1]]) { 1 } else { 0 });
                    icon(draw, if *open { 12 } else { 11 }, [x + w, y + 1.0]);
                }
                Row::Category(c, idx, open) => {
                    item_icon(host, draw, category_icon(*c), [x + 1.0, y + 1.0]);
                    almacen::small_count(draw, &idx.len().to_string(), x + 1.0, y + 1.0);
                    small_text(draw, crate::lang::get(category_key(*c)), [x + nx, ny], nw, LIGHT, true);
                    let ex = [x + w, y, ARROW_W, ROW_H];
                    button_bg(draw, ex, if inside_rect(ex, [mouse[0] + o[0], mouse[1] + o[1]]) { 1 } else { 0 });
                    icon(draw, if *open { 12 } else { 11 }, [x + w, y + 1.0]);
                }
                Row::Device(i, _) => {
                    let d = &v.devs[*i];
                    item_icon(host, draw, &d.id, [x + 1.0, y + 1.0]);
                    small_text(draw, &v.names[*i], [x + nx, ny], nw, if d.active { LIGHT } else { 0xFFFF_8080 }, true);
                }
            }
        }
    }
    if clipped {
        let _ = draw.pop_clip();
    }
    scroll_knob(draw, o, LIST_BAR, scroll, v.rows.len().saturating_sub(ROWS));
    // The details.
    let (left, right, lines) = details(host, &v, power);
    let dscroll = client(|c| {
        c.details_scroll = c.details_scroll.min(lines.len().saturating_sub(DETAIL_LINES));
        c.details_scroll
    });
    let dx = o[0] + DETAILS[0] + 3.0;
    let dy = o[1] + DETAILS[1] + 4.0;
    small_text(draw, &left, [dx, dy], DETAILS[2] - 50.0, DARK, false);
    if !right.is_empty() {
        let w = draw.text_width(&right) * SMALL;
        let c = if right == tr!("rsh.nm_active") { 0xFF20_8020 } else { 0xFFB0_2020 };
        small_text(draw, &right, [o[0] + DETAILS[0] + DETAILS[2] - 3.0 - w, dy], 48.0, c, false);
    }
    draw.fill([o[0] + DETAILS[0] + 2.0, dy + 9.0, DETAILS[2] - 4.0, 1.0], 0xFFA0_A0A0);
    let clipped = draw.push_clip([o[0] + DETAILS[0], o[1] + DETAILS[1] + 14.0, DETAILS[2], DETAILS[3] - 14.0]).is_ok();
    for (k, (t, c)) in lines.iter().skip(dscroll).take(DETAIL_LINES).enumerate() {
        small_text(draw, t, [dx, dy + 13.0 + LINE_H * k as f32], DETAILS[2] - 6.0, *c, false);
    }
    if clipped {
        let _ = draw.pop_clip();
    }
    scroll_knob(draw, o, DETAILS_BAR, dscroll, lines.len().saturating_sub(DETAIL_LINES));
    if power && v.devs.is_empty() && viewt == 0 {
        small_text(draw, tr!("rsh.nm_waiting"), [o[0] + LIST[0] + 2.0, o[1] + LIST[1] + ROW_H + 6.0], LIST[2] - 4.0, GRAY, false);
    }
    if power && viewt > 0 && !v.devs.iter().any(|d| category(rsnet::canon(&d.id)) + 1 == viewt) && search.trim().is_empty() {
        small_text(draw, tr!("rsh.nm_no_devices_of_category"), [o[0] + LIST[0] + 2.0, o[1] + LIST[1] + ROW_H + 6.0], LIST[2] - 4.0, GRAY, false);
    }
}

// ------------------------------------------------------------------ client: tooltips and clicks

fn screen_tip(host: &dyn ClientHost, at: [f32; 2], _data: &[i32], lines: &mut Vec<String>) {
    let (group, viewt, sort, desc) = client(|c| (c.group, c.view, c.sort, c.descending));
    if inside_rect(side_rect(0), at) {
        lines.push(tr!("rsh.nm_group_type").into());
        lines.push(format!("§7{}", [tr!("rsh.nm_group_device_type"), tr!("rsh.nm_group_device_category"), tr!("rsh.nm_group_none")][group.min(2) as usize]));
        return;
    }
    if inside_rect(side_rect(1), at) {
        lines.push(tr!("rsh.nm_view_type").into());
        let t = if viewt == 0 { tr!("rsh.nm_view_all").to_string() } else { crate::lang::get(category_key(viewt - 1)).to_string() };
        lines.push(format!("§7{t}"));
        return;
    }
    if inside_rect(side_rect(2), at) {
        lines.push(tr!("rsh.nm_sorting_direction").into());
        lines.push(format!("§7{}", if desc { tr!("rsh.nm_descending") } else { tr!("rsh.nm_ascending") }));
        return;
    }
    if inside_rect(side_rect(3), at) {
        lines.push(tr!("rsh.nm_sorting_type").into());
        lines.push(format!("§7{}", [tr!("rsh.nm_sort_name"), tr!("rsh.nm_sort_energy"), tr!("rsh.nm_sort_insert"), tr!("rsh.nm_sort_extract")][sort.min(3) as usize]));
        return;
    }
    if inside_rect([SEARCH[0] - 16.0, SEARCH[1] - 1.0, 14.0, 14.0], at) {
        lines.push(tr!("rsh.nm_search_help").into());
        return;
    }
    if inside_rect(LIST, at) {
        let v = view(host);
        let scroll = client(|c| c.list_scroll);
        let r = ((at[1] - LIST[1]) / ROW_H) as usize;
        if let Some(Row::Device(i, _)) = v.rows.get(scroll + r) {
            let d = &v.devs[*i];
            lines.push(v.names[*i].clone());
            lines.push(format!("§7{}", tr!("rsh.nm_energy_usage_per_tick", d.usage)));
            if let Some(p) = d.insert_prio {
                lines.push(format!("§7{}", tr!("rsh.nm_insert_priority", p)));
            }
            if let Some(p) = d.extract_prio {
                lines.push(format!("§7{}", tr!("rsh.nm_extract_priority", p)));
            }
        } else if let Some(row @ (Row::Group(_, idx, _) | Row::Category(_, idx, _))) = v.rows.get(scroll + r) {
            // The full name first, in case the row had to shorten it.
            match row {
                Row::Group(..) => lines.push(idx.first().map(|&i| v.names[i].clone()).unwrap_or_default()),
                Row::Category(c, ..) => lines.push(crate::lang::get(category_key(*c)).to_string()),
                _ => {}
            }
            let total: u64 = idx.iter().map(|&i| v.devs[i].usage).sum();
            lines.push(format!("§7{}", tr!("rsh.nm_devices", idx.len())));
            lines.push(format!("§7{}", tr!("rsh.nm_energy_usage_per_tick", total)));
        }
    }
}

fn click(host: &dyn ClientHost, at: [f32; 2], right: bool) {
    if inside_rect(SEARCH, at) {
        client(|c| {
            c.focused = true;
            if right {
                c.search.clear();
                c.list_scroll = 0;
            }
        });
        return;
    }
    client(|c| c.focused = false);
    let step = |v: u8, n: u8| if right { (v + n - 1) % n } else { (v + 1) % n };
    for i in 0..4 {
        if inside_rect(side_rect(i), at) {
            client(|c| {
                match i {
                    0 => {
                        c.group = step(c.group, 3);
                        c.sel = None;
                    }
                    1 => c.view = step(c.view, CATEGORIES as u8 + 1),
                    2 => c.descending = !c.descending,
                    _ => c.sort = step(c.sort, 4),
                }
                c.list_scroll = 0;
            });
            return;
        }
    }
    let v = view(host);
    if inside_rect(LIST_BAR, at) {
        let max = v.rows.len().saturating_sub(ROWS);
        let f = ((at[1] - LIST_BAR[1]) / LIST_BAR[3]).clamp(0.0, 1.0);
        client(|c| c.list_scroll = (f * max as f32).round() as usize);
        return;
    }
    if inside_rect(DETAILS_BAR, at) {
        let (_, _, lines) = details(host, &v, true);
        let max = lines.len().saturating_sub(DETAIL_LINES);
        let f = ((at[1] - DETAILS_BAR[1]) / DETAILS_BAR[3]).clamp(0.0, 1.0);
        client(|c| c.details_scroll = (f * max as f32).round() as usize);
        return;
    }
    if inside_rect(LIST, at) {
        let scroll = client(|c| c.list_scroll);
        let r = ((at[1] - LIST[1]) / ROW_H) as usize;
        let Some(row) = v.rows.get(scroll + r).cloned() else { return };
        let on_arrow = at[0] >= LIST[0] + LIST[2] - ARROW_W;
        client(|c| {
            c.details_scroll = 0;
            match row {
                Row::Page => c.sel = None,
                Row::Group(g, _, _) if on_arrow => {
                    if !c.expanded.remove(&g) {
                        c.expanded.insert(g);
                    }
                }
                Row::Group(g, _, _) => c.sel = Some(Sel::Group(g)),
                Row::Category(cat, _, _) if on_arrow => {
                    let k = format!("#cat{cat}");
                    if !c.expanded.remove(&k) {
                        c.expanded.insert(k);
                    }
                }
                Row::Category(cat, _, _) => c.sel = Some(Sel::Category(cat)),
                Row::Device(i, _) => c.sel = v.devs.get(i).map(|d| Sel::Device(d.pos)),
            }
        });
    }
}

/// Mouse wheel: the list or the details, whichever is under the mouse.
pub fn scroll(host: &dyn ClientHost, screen: &ScreenView<'_>, amount: f64) -> bool {
    let at = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
    let v = view(host);
    let over_list = at[0] < MAIN_X;
    let max = if over_list {
        v.rows.len().saturating_sub(ROWS)
    } else {
        let (_, _, lines) = details(host, &v, true);
        lines.len().saturating_sub(DETAIL_LINES)
    };
    client(|c| {
        let s = if over_list { &mut c.list_scroll } else { &mut c.details_scroll };
        if amount > 0.0 {
            *s = s.saturating_sub(1);
        } else if amount < 0.0 {
            *s = (*s + 1).min(max);
        }
    });
    true
}

pub fn on_char(ch: char) -> bool {
    client(|c| {
        if !c.focused {
            return false;
        }
        if !ch.is_control() && c.search.chars().count() < 40 {
            c.search.push(ch);
            c.list_scroll = 0;
        }
        true
    })
}

pub fn on_key(key: &str) -> bool {
    let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
    client(|c| {
        if !c.focused {
            return false;
        }
        match name {
            "escape" | "enter" | "keypad.enter" | "tab" => c.focused = false,
            "backspace" => {
                c.search.pop();
                c.list_scroll = 0;
            }
            _ => {}
        }
        true
    })
}

// ------------------------------------------------------------------ Wireless Network Monitor

/// RS 2's Wireless Network Monitor: Shift + right click on a network block binds it; right
/// click (or its key) opens that network's Network Monitor while a Wireless Transmitter covers
/// the player.
pub struct WirelessNetworkMonitor;

#[mod_api::horizon_part]
impl ItemPart for WirelessNetworkMonitor {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let player = host.player(event.player)?;
        if !crate::red::sneaking(&*host, player) {
            return None;
        }
        let level = player.level(&*host)?;
        let id = level.block(&*host, event.pos)?.id(&*host);
        rsnet::node_of(&id)?;
        let dim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_string());
        let new = crate::red::with_link(event.stack, &dim, event.pos)?;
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
        if crate::red::sneaking(&*host, player) {
            return None;
        }
        let place = ItemPlace::PlayerHand { player: event.player, hand: event.hand };
        open_wireless(host, event.player, event.stack, place)
    }
}

/// Opens the Network Monitor of the network a Wireless Network Monitor is bound to.
pub fn open_wireless(host: &mut dyn ServerHost, who: u128, stack: &ItemStack, place: ItemPlace) -> Option<InteractionResult> {
    let player = host.player(who)?;
    let Some((dim, pos)) = crate::red::link_of(stack) else {
        let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.nm_unbound")));
        return Some(InteractionResult::SuccessServer);
    };
    let level = player.level(&*host)?;
    let pdim = player.dimension(&*host).map(|d| d.to_string()).unwrap_or_default();
    if !dim.is_empty() && !pdim.is_empty() && !almacen::same_dim(&dim, &pdim) {
        return Some(InteractionResult::SuccessServer);
    }
    let d = if pdim.is_empty() { dim.clone() } else { pdim };
    let time = level.game_time(&*host).unwrap_or(0);
    let net = rsnet::network(&*host, level, &d, pos, time);
    if !crate::rs2::permitted(host, level, &net, who, crate::rs2::PERM_OPEN) {
        let _ = player.action_bar(host, crate::lang::text_of(&crate::rs2::no_permission(crate::rs2::PERM_OPEN)));
        return Some(InteractionResult::SuccessServer);
    }
    let me = player.entity().position(&*host).unwrap_or([0.0; 3]);
    if crate::rs2::nearest_transmitter_covering(&*host, level, &net, me).is_none() {
        let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.no_transmitter_in_range")));
        return Some(InteractionResult::SuccessServer);
    }
    if !crate::item_energy::drain(host, &place, crate::item_energy::OPEN_COST) {
        let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.no_energy")));
        return Some(InteractionResult::SuccessServer);
    }
    // A Wireless Network Monitor is a self-contained, blockless view. Build its initial
    // network snapshot on the server and pass it to the menu screen as bounded extra data.
    let Some(menu) = host.menu_keys().into_iter().find(|key| key.id(host) == MENU) else {
        let _ = player.action_bar(host, crate::lang::text_of(&trs!("rsh.nm_no_monitor")));
        return Some(InteractionResult::SuccessServer);
    };
    let (network_ok, status, _) = build(host, level, &d, pos, time);
    let mut extra = Vec::with_capacity(status.len() + 1);
    extra.push(network_ok as u8);
    extra.extend_from_slice(status.as_bytes());
    let title = crate::lang::text_of(&trs!("rsh.nm_title"));
    let _ = player.open_mod_menu(host, menu, title, extra, None, MenuReplace::CloseFirst);
    Some(InteractionResult::SuccessServer)
}

/// The item tooltips (RS 2's help lines).
pub fn tooltip(stack: &ItemStack, id: &str) -> Vec<String> {
    if rsnet::canon(id) == BLOCK {
        return vec![tr!("rsh.nm_help").into()];
    }
    if id == WIRELESS || id == CREATIVE_WIRELESS {
        return match crate::red::link_of(stack) {
            Some((_, p)) => vec![tr!("rsh.linked_to_the_network_at", p[0], p[1], p[2]), tr!("rsh.nm_wireless_help").into()],
            None => vec![tr!("rsh.not_linked").into(), tr!("rsh.shift_right_click_a_network_block").into()],
        };
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, p: i32, usage: u64, prio: Option<i32>) -> Device {
        Device { id: format!("refined_storage_horizon:{id}"), pos: [p, 0, 0], usage, active: true, insert_prio: prio, extract_prio: prio, details: vec![("rs".into(), "1".into())] }
    }

    #[test]
    fn energy_usage_matches_rs_3_5_0() {
        assert_eq!(base_usage("refined_storage_horizon:panel_almacen_1"), 10);
        assert_eq!(base_usage("refined_storage_horizon:panel_crafteo"), 14);
        assert_eq!(base_usage("refined_storage_horizon:emisor_red"), 32);
        assert_eq!(base_usage("refined_storage_horizon:monitor_red"), 10);
        assert_eq!(base_usage("refined_storage_horizon:cable_red"), 0);
        let disks = vec!["refined_storage_horizon:disco_1k".to_string(), "refined_storage_horizon:disco_fluido_64k".to_string()];
        assert_eq!(base_usage("refined_storage_horizon:drive_almacen") + extra_usage("refined_storage_horizon:drive_almacen", &disks), 18);
        let ups = vec!["refined_storage_horizon:mejora_velocidad".to_string(), "refined_storage_horizon:mejora_pila".to_string()];
        assert_eq!(extra_usage("refined_storage_horizon:importador", &ups), 20);
        let pats = vec![crate::autocraft::PATTERN_ENCODED.to_string(); 3];
        assert_eq!(extra_usage("refined_storage_horizon:autocrafteador", &pats), 6);
    }

    #[test]
    fn categories_follow_rs() {
        assert_eq!(category("refined_storage_horizon:controlador_red"), 0);
        assert_eq!(category("refined_storage_horizon:bloque_almacen_4k"), 1);
        assert_eq!(category("refined_storage_horizon:detector_red"), 2);
        assert_eq!(category("refined_storage_horizon:interfaz_discos"), 3);
        assert_eq!(category("refined_storage_horizon:emisor_red"), 4);
        assert_eq!(category("refined_storage_horizon:panel_patrones"), 5);
        assert_eq!(category("refined_storage_horizon:gestor_seguridad"), 6);
        assert_eq!(category("refined_storage_horizon:panel_almacen_1"), 7);
    }

    #[test]
    fn encode_decode_round_trip() {
        let s = Summary { stored: 5, capacity: 32000, usage: 22, devices: 3, items: (10, 1024), fluids: (0, 0), storages: vec![("refined_storage_horizon:drive_almacen".into(), [1, 2, 3], 10, 1024, false)], truncated: false };
        let d = vec![dev("importador", 1, 2, None), dev("drive_almacen", 2, 18, Some(5))];
        let (s2, d2) = decode(&encode(&s, &d));
        assert_eq!(s, s2);
        assert_eq!(d, d2);
    }

    #[test]
    fn rows_group_sort_and_search() {
        let d = vec![dev("importador", 1, 2, None), dev("importador", 2, 4, None), dev("drive_almacen", 3, 18, Some(5))];
        let names: Vec<String> = vec!["Importer".into(), "Importer".into(), "Disk Drive".into()];
        let none = HashSet::new();
        let rows = rows_for(&d, &names, 0, 0, 0, false, "", &none);
        assert_eq!(rows[0], Row::Page);
        assert!(matches!(&rows[1], Row::Group(g, v, false) if g.ends_with("drive_almacen") && v.len() == 1));
        assert!(matches!(&rows[2], Row::Group(g, v, false) if g.ends_with("importador") && v.len() == 2));
        let mut open = HashSet::new();
        open.insert("refined_storage_horizon:importador".to_string());
        let rows = rows_for(&d, &names, 0, 0, 1, true, "", &open);
        // Energy usage, descending: the importer using 4 first.
        assert!(rows.contains(&Row::Device(1, true)));
        let pos1 = rows.iter().position(|r| *r == Row::Device(1, true)).unwrap();
        let pos0 = rows.iter().position(|r| *r == Row::Device(0, true)).unwrap();
        assert!(pos1 < pos0);
        // No grouping, searched: no Network page.
        let rows = rows_for(&d, &names, 2, 0, 0, false, "disk", &none);
        assert_eq!(rows, vec![Row::Device(2, false)]);
        // View type: only storage.
        let rows = rows_for(&d, &names, 2, 2, 0, false, "", &none);
        assert_eq!(rows, vec![Row::Page, Row::Device(2, false)]);
    }

    #[test]
    fn list_layout_keeps_names_readable() {
        // An expandable row: the name area ends before the arrow, also when pressed.
        let w = LIST[2] - ARROW_W;
        let (x, mw) = name_area(w, false);
        let (xs, mws) = name_area(w, true);
        assert!(x + mw <= w - 2.0 && xs + mws <= w - 2.0);
        assert!(xs > x);
        // Room for about 14 letters at the small size (6 px a letter × 0.75): «Unidad de disco».
        assert!(mw >= 14.0 * 4.5, "name area {mw}");
        // The widened panel still lines up: list, scroll bar and the main panel.
        assert_eq!(LIST_BAR[0] + LIST_BAR[2] + 5.0, MAIN_X);
        assert_eq!(SCREEN_W, DEV_X + 91.0 + DEV_EXTRA + MAIN_W);
        assert!(SCREEN_W <= 427.0);
    }
}
