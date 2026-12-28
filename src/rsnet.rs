//! 1.16.0: the storage network (Refined Storage style) formed **only by cable**.
//!
//! - No radius any more: a block belongs to a network when a chain of **Cable**
//!   (`cable_red`) or other network blocks joins it to the others. The network is found by a
//!   flood fill over the six sides ([`flood`]), at most [`MAX_NET`] positions (cables and
//!   blocks together).
//! - Every network block conducts (as in Refined Storage): a Drive touching a Panel is
//!   already one network.
//! - The **Controlador** powers the network: it takes its electricity from the mod's
//!   energy cables, generators and batteries (`energia`), never from the network cable. A
//!   network needs exactly one powered controller to work; with none (or two) nothing on it
//!   works.
//! - Storage is only the discs in the network's Unidades de Disco. Nothing of the network reads or fills
//!   chests, barrels, hoppers or helpers, except the Importador / Exportador / Interfaz (and
//!   the Constructor / Destructor with the world in front of them), which are the explicit
//!   bridge.
//! - The flood fill is cached per position and thrown away whenever a cable or a network
//!   block is placed or broken (the shared epoch of `energia`), or after [`NET_TTL`] ticks.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use mod_api::*;

use crate::almacen::{self, Key, Source, with};

pub const NET_CABLE: &str = "refined_storage_horizon:cable_red";
pub const TRANSMITTER: &str = "refined_storage_horizon:transmisor_red";
/// Most positions (cables + blocks) a network may have.
pub const MAX_NET: usize = 2048;
/// How long a cached network is trusted without a block change (pistons, other mods).
pub const NET_TTL: i64 = 100;
/// Base range of the wireless grid around each Transmisor inalámbrico (RS 2: 16 blocks, plus
/// 8 for each Range Upgrade in the transmitter itself).
pub const TRANSMITTER_RANGE: f64 = 16.0;
/// Extra electricity a controller takes every second for each block on its network.
pub const COST_PER_DEVICE: u32 = 1;

/// 1.41.0: what each kind of block costs the Controller per second, as RS 2 gives every block
/// its own usage (the Controller's own upkeep is `autocraft::CONTROLLER_IDLE`).
pub const COST_PANEL: u32 = 2;
pub const COST_DRIVE: u32 = 4;
pub const COST_CRAFTER: u32 = 4;
pub const COST_PATTERNS: u32 = 2;
pub const COST_MONITOR: u32 = 1;
pub const COST_PORT: u32 = 1;
pub const COST_EXTERNAL: u32 = 2;
pub const COST_TRANSMITTER: u32 = 4;
pub const COST_SECURITY: u32 = 2;
pub const COST_LINK: u32 = 1;

impl Shape {
    /// 1.41.0: what the blocks of the network (not the controllers) cost per second.
    pub fn upkeep(&self) -> u32 {
        let n = |v: &Vec<[i32; 3]>| v.len() as u32;
        n(&self.panels) * COST_PANEL
            + n(&self.drives) * COST_DRIVE
            + n(&self.crafters) * COST_CRAFTER
            + n(&self.storages) * COST_PATTERNS
            + n(&self.monitors) * COST_MONITOR
            + n(&self.ports) * COST_PORT
            + n(&self.externals) * COST_EXTERNAL
            + n(&self.transmitters) * COST_TRANSMITTER
            + n(&self.security) * COST_SECURITY
            + (n(&self.emitters) + n(&self.receivers)) * COST_LINK
            + n(&self.others) * COST_PER_DEVICE
    }
}

/// What a position is to the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    Cable,
    Controller,
    Drive,
    Panel,
    Crafter,
    Monitor,
    /// Importer, exporter, interface, constructor, destructor, detector.
    Port,
    Transmitter,
    /// 1.17.0: Almacenamiento externo.
    External,
    /// 1.27.0: Controlador creativo (a controller with endless energy).
    CreativeController,
    /// 1.27.0: Gestor de seguridad.
    Security,
    /// 1.27.0: Emisor de red (RS 2's Network Transmitter).
    Emitter,
    /// 1.27.0: Receptor de red (RS 2's Network Receiver).
    Receiver,
    /// 1.27.0: any other device (Interfaz de discos, Gestor de autofabricación, Monitor de almacenamiento).
    Device,
}

/// The network role of a block id.
/// 1.20.0: the 16 colours of Refined Storage's blocks (light blue is the plain block).
pub const COLORS: [&str; 16] = [
    "blanco", "naranja", "magenta", "azul_claro", "amarillo", "lima", "rosa", "gris",
    "gris_claro", "cian", "morado", "azul", "marron", "verde", "rojo", "negro",
];
/// The blocks that come in every colour (`<block>_<colour>`, light blue being `<block>`).
pub const COLORABLE: [&str; 17] = [
    "refined_storage_horizon:controlador_red",
    "refined_storage_horizon:panel_almacen_1",
    "refined_storage_horizon:panel_crafteo",
    "refined_storage_horizon:panel_fluidos",
    "refined_storage_horizon:autocrafteador",
    "refined_storage_horizon:monitor_crafteo",
    "refined_storage_horizon:relay_red",
    // 1.27.0: every block Refined Storage 2 colours.
    "refined_storage_horizon:controlador_creativo",
    "refined_storage_horizon:gestor_autocrafteo",
    "refined_storage_horizon:panel_patrones",
    "refined_storage_horizon:interfaz_discos",
    "refined_storage_horizon:receptor_red",
    "refined_storage_horizon:emisor_red",
    "refined_storage_horizon:gestor_seguridad",
    "refined_storage_horizon:detector_red",
    "refined_storage_horizon:transmisor_red",
    // 2.5.0: RS 3.5.0's Network Monitor.
    "refined_storage_horizon:monitor_red",
];
/// 1.27.0: the cable-type blocks, whose plain block is gray as in RS 2 (`<block>_azul_claro`
/// exists, `<block>_gris` does not).
pub const COLORABLE_GRAY: [&str; 6] = [
    "refined_storage_horizon:cable_red",
    "refined_storage_horizon:importador",
    "refined_storage_horizon:exportador",
    "refined_storage_horizon:almacenamiento_externo",
    "refined_storage_horizon:constructor_red",
    "refined_storage_horizon:destructor_red",
];

/// 1.20.0: a coloured block's plain id (`panel_crafteo_rojo` is `panel_crafteo`); any other
/// id as it is. 1.27.0: also the gray-plain cable-type blocks.
pub fn canon(id: &str) -> &str {
    for (list, plain) in [(&COLORABLE[..], "azul_claro"), (&COLORABLE_GRAY[..], "gris")] {
        for b in list {
            if let Some(rest) = id.strip_prefix(b)
                && let Some(c) = rest.strip_prefix('_')
                && COLORS.contains(&c)
                && c != plain
            {
                return &id[..b.len()];
            }
        }
    }
    id
}

/// 1.27.0: the colour of a cable-type block (index in [`COLORS`] + 1), 0 for the plain gray one
/// and for every other block. Two cables of different colours do not join (RS 2).
pub fn cable_color(id: &str) -> u8 {
    for b in COLORABLE_GRAY {
        if let Some(rest) = id.strip_prefix(b)
            && let Some(c) = rest.strip_prefix('_')
            && let Some(i) = COLORS.iter().position(|x| *x == c)
            && c != "gris"
        {
            return i as u8 + 1;
        }
    }
    0
}

/// 1.27.0: the names of a gray-plain block and its 15 coloured copies.
pub fn colored_names_gray(base: &str) -> Vec<String> {
    let name = base.trim_start_matches("refined_storage_horizon:");
    let mut v = vec![name.to_string()];
    v.extend(COLORS.iter().filter(|c| **c != "gris").map(|c| format!("{name}_{c}")));
    v
}

/// The names (without the mod id) of a colourable block and its 15 coloured copies.
pub fn colored_names(base: &str) -> Vec<String> {
    let name = base.trim_start_matches("refined_storage_horizon:");
    let mut v = vec![name.to_string()];
    v.extend(COLORS.iter().filter(|c| **c != "azul_claro").map(|c| format!("{name}_{c}")));
    v
}

pub fn node_of(id: &str) -> Option<Node> {
    let id = canon(id);
    Some(match id {
        NET_CABLE => Node::Cable,
        crate::rsextra::RELAY => Node::Cable,
        crate::rsextra::EXTERNAL => Node::External,
        crate::fluidos::FLUID_GRID | crate::fluidos::FLUID_INTERFACE => Node::Port,
        _ if crate::rsextra::is_storage_block(id) => Node::Drive,
        TRANSMITTER => Node::Transmitter,
        crate::autocraft::CONTROLLER => Node::Controller,
        crate::rs2::CREATIVE_CONTROLLER => Node::CreativeController,
        crate::rs2::SECURITY_MANAGER => Node::Security,
        crate::rs2::EMITTER => Node::Emitter,
        crate::rs2::RECEIVER => Node::Receiver,
        crate::rs2::DISK_INTERFACE | crate::rs2::AUTOCRAFTER_MANAGER | crate::rs2::STORAGE_MONITOR | crate::nmonitor::BLOCK => Node::Device,
        almacen::DRIVE_BLOCK => Node::Drive,
        // 1.30.0: the Rejilla portátil is not part of a network (as in RS 2).
        crate::autocraft::BLOCK => Node::Crafter,
        crate::autocraft::MONITOR => Node::Monitor,
        _ if almacen::panel_tier(id).is_some() => Node::Panel,
        _ if crate::red::port_kind(id).is_some() => Node::Port,
        _ => return None,
    })
}

/// A network as the flood fill found it (positions sorted).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub controllers: Vec<[i32; 3]>,
    pub drives: Vec<[i32; 3]>,
    pub panels: Vec<[i32; 3]>,
    pub crafters: Vec<[i32; 3]>,
    pub storages: Vec<[i32; 3]>,
    pub monitors: Vec<[i32; 3]>,
    pub ports: Vec<[i32; 3]>,
    pub transmitters: Vec<[i32; 3]>,
    pub externals: Vec<[i32; 3]>,
    /// 1.27.0: the creative controllers (also in `controllers`).
    pub creative: Vec<[i32; 3]>,
    pub security: Vec<[i32; 3]>,
    pub emitters: Vec<[i32; 3]>,
    pub receivers: Vec<[i32; 3]>,
    pub others: Vec<[i32; 3]>,
    pub cables: usize,
    /// Every position of the network (cables too).
    pub members: Vec<[i32; 3]>,
    /// The network had more than the limit; the rest was left out.
    pub truncated: bool,
    /// 1.46.0: members reached only through a Relay that holds something back.
    pub partial: Vec<[i32; 3]>,
}

impl Shape {
    /// Blocks on the network that are not cable.
    pub fn devices(&self) -> usize {
        self.members.len() - self.cables
    }

    #[allow(dead_code)]
    pub fn contains(&self, pos: [i32; 3]) -> bool {
        self.members.binary_search(&pos).is_ok()
    }
}

const SIDES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}



// 1.46.0: what a Relay lets through when it is not in pass-through mode (RS 2).
pub const PASS_ENERGY: u8 = 1;
pub const PASS_SECURITY: u8 = 2;
pub const PASS_STORAGE: u8 = 4;
pub const PASS_AUTOCRAFTING: u8 = 8;
pub const PASS_ALL: u8 = 15;

/// What a device needs to be seen through relays: 0 for what always passes.
pub fn pass_needed(node: Node) -> u8 {
    match node {
        Node::Controller | Node::CreativeController => PASS_ENERGY,
        Node::Security => PASS_SECURITY,
        Node::Drive | Node::External => PASS_STORAGE,
        Node::Crafter => PASS_AUTOCRAFTING,
        _ => 0,
    }
}

/// 1.46.0: the flood fill with relays: `gate` gives what each position lets past it
/// (`PASS_ALL` for everything but a Relay out of pass-through mode). A device reached only
/// through relays that hold back its kind is connected but not part of the network's
/// energy, security, storage or autocrafting (as seen from `start`).
pub fn flood_gated(
    start: [i32; 3],
    mut lookup: impl FnMut([i32; 3]) -> Option<(Node, u8)>,
    links: impl Fn([i32; 3]) -> Vec<[i32; 3]>,
    gate: impl Fn([i32; 3]) -> u8,
    limit: usize,
) -> Shape {
    let mut s = Shape::default();
    let Some(first) = lookup(start) else { return s };
    let mut known: HashMap<[i32; 3], Option<(Node, u8)>> = HashMap::from([(start, Some(first))]);
    // The best mask each position was reached with (they only grow).
    let mut best: HashMap<[i32; 3], u8> = HashMap::from([(start, PASS_ALL)]);
    let mut order: Vec<[i32; 3]> = vec![start];
    let mut queue = VecDeque::from([(start, first, PASS_ALL)]);
    while let Some((at, (node, color), mask)) = queue.pop_front() {
        if best.get(&at).copied().unwrap_or(0) != mask {
            continue;
        }
        let out = mask & gate(at);
        let mut next: Vec<([i32; 3], bool)> = SIDES.iter().map(|off| (add(at, *off), false)).collect();
        if matches!(node, Node::Emitter | Node::Receiver) {
            next.extend(links(at).into_iter().map(|p| (p, true)));
        }
        for (n, wireless) in next {
            let k = *known.entry(n).or_insert_with(|| lookup(n));
            let Some((kn, kc)) = k else { continue };
            if wireless && !matches!(kn, Node::Emitter | Node::Receiver) {
                continue;
            }
            // 1.27.0: a coloured cable meets its own colour and the plain one only.
            if !wireless && color != 0 && kc != 0 && color != kc {
                continue;
            }
            let had = best.get(&n).copied();
            let now = had.unwrap_or(0) | out;
            if had == Some(now) {
                continue;
            }
            if had.is_none() {
                if order.len() >= limit {
                    s.truncated = true;
                    continue;
                }
                order.push(n);
            }
            best.insert(n, now);
            queue.push_back((n, (kn, kc), now));
        }
    }
    for at in order {
        let Some(Some((node, _))) = known.get(&at).copied() else { continue };
        let mask = best.get(&at).copied().unwrap_or(0);
        s.members.push(at);
        if mask != PASS_ALL {
            s.partial.push(at);
        }
        let need = pass_needed(node);
        if need != 0 && mask & need == 0 {
            s.others.push(at);
            continue;
        }
        match node {
            Node::Cable => s.cables += 1,
            Node::Controller => s.controllers.push(at),
            Node::CreativeController => {
                s.controllers.push(at);
                s.creative.push(at);
            }
            Node::Drive => s.drives.push(at),
            Node::Panel => s.panels.push(at),
            Node::Crafter => s.crafters.push(at),
            Node::Monitor => s.monitors.push(at),
            Node::Port => s.ports.push(at),
            Node::Transmitter => s.transmitters.push(at),
            Node::External => s.externals.push(at),
            Node::Security => s.security.push(at),
            Node::Emitter => s.emitters.push(at),
            Node::Receiver => s.receivers.push(at),
            Node::Device => s.others.push(at),
        }
    }
    for v in [
        &mut s.controllers, &mut s.drives, &mut s.panels, &mut s.crafters, &mut s.storages, &mut s.monitors, &mut s.ports,
        &mut s.transmitters, &mut s.externals, &mut s.members, &mut s.creative, &mut s.security, &mut s.emitters,
        &mut s.receivers, &mut s.others, &mut s.partial,
    ] {
        v.sort();
    }
    s
}

/// A network found in a level.
#[derive(Debug)]
pub struct Net {
    /// The dimension, as the block that asked first named it.
    pub dim: String,
    pub shape: Shape,
    epoch: u64,
    time: i64,
}

impl Net {
    /// The network's storage: its Unidades de Disco.
    pub fn sources(&self) -> Vec<Source> {
        self.shape
            .drives
            .iter()
            .map(|&pos| Source { pos, kind: almacen::SRC_DRIVE })
            .chain(self.shape.externals.iter().map(|&pos| Source { pos, kind: crate::rsextra::SRC_EXTERNAL }))
            .collect()
    }
}

struct Cache {
    epoch: u64,
    by_pos: HashMap<(String, [i32; 3]), Arc<Net>>,
}

impl Default for Cache {
    fn default() -> Self {
        Cache { epoch: 0, by_pos: HashMap::new() }
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn dim_key(dim: &str) -> String {
    dim.trim_start_matches("minecraft:").to_string()
}

/// Whether a cached network is still good.
pub fn fresh(net_epoch: u64, net_time: i64, now_epoch: u64, now: i64) -> bool {
    net_epoch == now_epoch && now >= net_time && now - net_time < NET_TTL
}

/// The network the block at `pos` is part of (empty when it touches none).
pub fn network(host: &dyn Host, level: LevelRef, dim: &str, pos: [i32; 3], time: i64) -> Arc<Net> {
    let e = crate::energia::epoch();
    let dk = dim_key(dim);
    let hit = with(&CACHE, |c| {
        if c.epoch != e {
            c.epoch = e;
            c.by_pos.clear();
        }
        c.by_pos.get(&(dk.clone(), pos)).filter(|n| fresh(n.epoch, n.time, e, time)).cloned()
    });
    if let Some(n) = hit {
        return n;
    }
    let relays = std::cell::RefCell::new(HashMap::new());
    let shape = flood_gated(
        pos,
        |p| {
            let id = level.block(host, p)?.id(host);
            // 1.17.0: a relay with a redstone signal (`lit`) does not carry the network.
            // 1.46.0: as its redstone mode says (ignore / with signal / without signal).
            if canon(&id) == crate::rsextra::RELAY {
                let (mode, pass) = crate::rsextra::relay_cfg(&dk, p);
                let powered = level.block_property(host, p, "powered").is_some_and(|v| v == "true");
                if !crate::rsextra::relay_active(mode, powered) {
                    return None;
                }
                relays.borrow_mut().insert(p, crate::rsextra::relay_mask(pass));
            }
            node_of(&id).map(|n| (n, cable_color(&id)))
        },
        |p| crate::rs2::links_of(&dk, p),
        |p| relays.borrow().get(&p).copied().unwrap_or(PASS_ALL),
        MAX_NET,
    );
    let net = Arc::new(Net { dim: dim.to_string(), shape, epoch: e, time });
    with(&CACHE, |c| {
        if c.by_pos.len() > 65_536 {
            c.by_pos.clear();
        }
        // 1.46.0: who sees it through a Relay that holds something back has its own view.
        for m in &net.shape.members {
            if net.shape.partial.binary_search(m).is_err() {
                c.by_pos.insert((dk.clone(), *m), net.clone());
            }
        }
        if net.shape.members.is_empty() {
            c.by_pos.insert((dk.clone(), pos), net.clone());
        }
    });
    net
}

/// The network of a block entity's key.
pub fn network_of(host: &dyn Host, level: LevelRef, key: &Key, time: i64) -> Arc<Net> {
    network(host, level, &key.0, key.1, time)
}

/// Why a network does not work, or None when it does.
/// 1.27.0: as in RS 2, several controllers may share a network: it works while any of them
/// has energy (a Controlador creativo always has).
pub fn problem(net: &Net, time: i64) -> Option<&'static str> {
    if net.shape.controllers.is_empty() {
        return Some(trs!("rsh.no_controller"));
    }
    if !net.shape.creative.is_empty() {
        return None;
    }
    if net.shape.controllers.iter().any(|c| crate::autocraft::controller_powered(&net.dim, *c, time)) {
        None
    } else {
        Some(trs!("rsh.controller_has_no_energy"))
    }
}

/// The network works: a controller, and it has electricity.
pub fn active(net: &Net, time: i64) -> bool {
    problem(net, time).is_none()
}

/// Whether a block may work now: its network is active and one of its controllers has energy.
/// As in RS 2 every block pays a steady usage through the controller's upkeep
/// (`autocraft::Controller`), so an operation costs nothing on top: `amount` is kept for the
/// callers and ignored.
pub fn draw(host: &mut dyn ServerHost, _level: LevelRef, net: &Net, time: i64, _amount: u32) -> bool {
    let _ = &host;
    if !active(net, time) {
        return false;
    }
    if !net.shape.creative.is_empty() {
        return true;
    }
    net.shape.controllers.iter().any(|&c| crate::autocraft::controller_powered(&net.dim, c, time))
}

/// `draw` for the network of the block at `key`.
pub fn draw_at(host: &mut dyn ServerHost, level: LevelRef, key: &Key, time: i64, amount: u32) -> bool {
    let net = network_of(&*host, level, key, time);
    draw(host, level, &net, time, amount)
}

/// The energy the network's controllers hold (a creative one: plenty).
pub fn stored(host: &mut dyn ServerHost, level: LevelRef, net: &Net, _time: i64) -> u64 {
    if !net.shape.creative.is_empty() {
        return CREATIVE_ENERGY;
    }
    let mut sum = 0u64;
    // 2.2.0: read through the 64-bit energy capability (`ENERGY_LONG`): the controller's own
    // 32-bit buffer answers it too (the SDK bridges both keys), and nothing saturates.
    for c in net.shape.controllers.clone() {
        if let Some(cap) = level.capability(host, &ENERGY_LONG, c, None) {
            sum = sum.saturating_add(cap.amount(host));
        } else if let Some(cap) = level.capability(host, &ENERGY, c, None) {
            sum = sum.saturating_add(cap.amount(host) as u64);
        }
    }
    sum
}

/// 1.27.0: what a Controlador creativo shows as stored (RS 2 shows it full).
pub const CREATIVE_ENERGY: u64 = 32_000_000;

/// 1.16.0: the front of a network block glows (`lit`) while its network works.
pub fn show_active(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], on: bool) {
    let want = if on { "true" } else { "false" };
    // 1.24.0: the 6-way blocks (barrel template) keep it as `open`.
    for prop in ["active", "lit", "open"] {
        if let Some(v) = level.block_property(&*host, pos, prop) {
            if v != want {
                host.set_block_property(pos, prop, want);
            }
            return;
        }
    }
}

/// The nearest transmitter of the network to `at`, with its distance.
#[allow(dead_code)]
pub fn nearest_transmitter(net: &Net, at: [f64; 3]) -> Option<([i32; 3], f64)> {
    net.shape
        .transmitters
        .iter()
        .map(|p| {
            let c = [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5];
            (*p, ((at[0] - c[0]).powi(2) + (at[1] - c[1]).powi(2) + (at[2] - c[2]).powi(2)).sqrt())
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The block part of the network cable and the transmitter: placing or breaking one changes
/// the networks.
/// Blocks drawn as a head on an arm (Importador, Exportador, Almacenamiento externo,
/// Constructor, Destructor). Their models put the head on the `facing` side.
pub const ARMED: [&str; 5] = [
    "refined_storage_horizon:importador",
    "refined_storage_horizon:exportador",
    "refined_storage_horizon:almacenamiento_externo",
    "refined_storage_horizon:constructor_red",
    "refined_storage_horizon:destructor_red",
];

/// 1.24.0: placed as in Refined Storage, the head toward where the player looks, up and down
/// included (the barrel template turns the front toward the player: flip it).
pub fn orient(level: &dyn LevelHost, event: &StateForPlacementEvent<'_>) -> Option<BlockState> {
    let id = canon(level.state_block(event.state)?);
    // 1.35.0: the Autofabricador, as in RS 2, puts its top toward the block clicked on (on a
    // furnace from above: the top looks down at it), like the Constructor.
    let crafter = id == "refined_storage_horizon:autocrafteador";
    if !ARMED.contains(&id) && !crafter {
        return None;
    }
    // Importer, exporter and external storage draw their head opposite `facing`: the
    // template's choice (facing the player) already puts it where the player looks.
    if id != "refined_storage_horizon:constructor_red" && id != "refined_storage_horizon:destructor_red" && !crafter {
        return None;
    }
    // 1.38.4: `event.state` is the block's DEFAULT state (always facing=north), so flipping it
    // left every Constructor/Destructor/Autofabricador facing south. Work out where the player
    // looks from the placement context instead, exactly as the barrel template does for the
    // Importador/Exportador (nearest looking direction, up and down included).
    let s = level.state_string(event.state)?;
    let start = s.find("facing=")? + "facing=".len();
    let end = s[start..].find([',', ']']).map(|e| start + e)?;
    let want = if crafter { crafter_facing(level, event.context) } else { { let (y, p) = crate::placer_yaw_pitch(event.context); looking_direction(y, p) } };
    let new = format!("{}{}{}", &s[..start], want, &s[end..]);
    level.block_state_id(&new)
}

/// 2.1.5: the Autocrafter faces the machine it is placed against (a furnace, a chest, a
/// barrel, another mod's block with an inventory...), on any side, so on top of a furnace it
/// looks down at it. Placed against anything else (the floor, a wall) it faces where the player
/// looks, level with the ground, instead of always looking down.
fn crafter_facing(level: &dyn LevelHost, ctx: &mod_api::PlacementContext) -> &'static str {
    let toward = match ctx.face {
        Direction::Up => "down",
        Direction::Down => "up",
        Direction::North => "south",
        Direction::South => "north",
        Direction::West => "east",
        _ => "west",
    };
    let hit = [ctx.hit_pos.x, ctx.hit_pos.y, ctx.hit_pos.z];
    let machine = level.block_state(hit).and_then(|st| level.state_block(st)).is_some_and(is_machine_block);
    if machine {
        return toward;
    }
    // 2.4.1: on the floor or against a wall it stands upright, top up, as in RS 2 (2.1.5 laid
    // it on its side toward where the player looked).
    "up"
}

/// 2.1.5: blocks an Autocrafter would serve: vanilla blocks with an inventory, and any other
/// mod's block (Refined Storage's own blocks and plain building blocks excluded).
fn is_machine_block(id: &str) -> bool {
    const VANILLA: [&str; 14] = [
        "furnace", "blast_furnace", "smoker", "chest", "trapped_chest", "barrel", "hopper", "dispenser",
        "dropper", "brewing_stand", "crafter", "shulker_box", "smithing_table", "stonecutter",
    ];
    match id.split_once(':') {
        Some(("minecraft", name)) => VANILLA.contains(&name) || name.ends_with("_shulker_box"),
        Some((ns, _)) => ns != "refined_storage_horizon",
        None => false,
    }
}

/// 1.38.4: the side the player looks toward (`Entity.getNearestViewDirection` for placement):
/// pitch past 45 degrees is up/down, otherwise the horizontal side of the yaw
/// (0 = south, 90 = west, 180 = north, 270 = east).
pub fn looking_direction(yaw: f32, pitch: f32) -> &'static str {
    if pitch <= -45.0 {
        return "up";
    }
    if pitch >= 45.0 {
        return "down";
    }
    let y = yaw.rem_euclid(360.0);
    match ((y + 45.0) / 90.0) as i32 % 4 {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    }
}

pub struct NetPart;

/// 1.31.3: Receptor de red. As in RS 2 it has no screen: an empty-hand click does nothing
/// (the furnace template would try to open a menu, «… is not available yet»), and a click
/// holding the Tarjeta de red goes on to the card, which links to it.
pub struct ReceiverPart;

#[mod_api::horizon_part]
impl BlockPart for ReceiverPart {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
    fn use_without_item(&self, _host: &mut dyn ServerHost, _event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        Some(InteractionResult::Pass)
    }

    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        NetPart.state_for_placement(level, event)
    }

    fn affect_neighbors_after_removal(&self, level: &dyn LevelHost, event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        NetPart.affect_neighbors_after_removal(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockPart for NetPart {
    /// 2.1.3: RS 2's «Construir» when a player breaks it.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        crate::rs2::guard_break(host, event.player, event.pos)
    }
    fn state_for_placement(&self, _level: &dyn LevelHost, _event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        crate::energia::bump();
        None
    }

    fn affect_neighbors_after_removal(&self, _level: &dyn LevelHost, _event: &mut AffectNeighborsAfterRemovalEvent<'_>) {
        crate::energia::bump();
    }
}

#[cfg_attr(not(test), allow(dead_code))]
/// Breadth-first flood fill from `start` over every position `lookup` says is part of a
/// network (cables and network blocks), at most `limit` positions. Empty when `start` is not
/// part of a network.
pub fn flood(start: [i32; 3], mut lookup: impl FnMut([i32; 3]) -> Option<Node>, limit: usize) -> Shape {
    flood_with(start, |p| lookup(p).map(|n| (n, 0)), |_| Vec::new(), limit)
}

#[cfg_attr(not(test), allow(dead_code))]
/// 1.27.0: the flood fill with RS 2's cable colours (`lookup` gives each position's node and
/// its cable colour, 0 for the plain cable and every device: two different colours never
/// join) and wireless links (`links`: the Receptor de red an Emisor de red sends to, and back).
pub fn flood_with(
    start: [i32; 3],
    lookup: impl FnMut([i32; 3]) -> Option<(Node, u8)>,
    links: impl Fn([i32; 3]) -> Vec<[i32; 3]>,
    limit: usize,
) -> Shape {
    flood_gated(start, lookup, links, |_| PASS_ALL, limit)
}

#[allow(dead_code)]
/// 1.38.3: the cable arms (`north`..`down`) a cable part wants, toward each network block
/// beside it, never on its head's side.
pub fn arm_sides(mut node_at: impl FnMut([i32; 3]) -> bool, pos: [i32; 3], head: &str) -> [(&'static str, bool); 6] {
    const DIRS: [(&str, [i32; 3]); 6] = [
        ("north", [0, 0, -1]),
        ("south", [0, 0, 1]),
        ("east", [1, 0, 0]),
        ("west", [-1, 0, 0]),
        ("up", [0, 1, 0]),
        ("down", [0, -1, 0]),
    ];
    DIRS.map(|(name, d)| {
        let p = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        (name, name != head && node_at(p))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(blocks: &[([i32; 3], Node)]) -> HashMap<[i32; 3], Node> {
        blocks.iter().copied().collect()
    }

    #[test]
    fn flood_follows_cables_only() {
        // controller — cable — cable — drive, a panel two blocks away from the cable (gap).
        let w = world(&[
            ([0, 0, 0], Node::Controller),
            ([1, 0, 0], Node::Cable),
            ([2, 0, 0], Node::Cable),
            ([3, 0, 0], Node::Drive),
            ([5, 0, 0], Node::Panel),
        ]);
        let s = flood([3, 0, 0], |p| w.get(&p).copied(), MAX_NET);
        assert_eq!(s.controllers, vec![[0, 0, 0]]);
        assert_eq!(s.drives, vec![[3, 0, 0]]);
        assert!(s.panels.is_empty(), "no cable, no network: the radius is gone");
        assert_eq!(s.cables, 2);
        assert_eq!(s.devices(), 2);
        assert_eq!(s.controllers.first().copied().filter(|_| s.controllers.len() == 1), Some([0, 0, 0]));
        assert!(s.contains([2, 0, 0]) && !s.contains([5, 0, 0]));
        assert!(!s.truncated);
    }

    #[test]
    fn blocks_conduct_and_diagonals_do_not() {
        let w = world(&[
            ([0, 0, 0], Node::Controller),
            ([0, 1, 0], Node::Drive),
            ([0, 2, 0], Node::Panel),
            ([1, 3, 0], Node::Panel), // diagonal: not joined
            ([0, 0, 1], Node::Port),
        ]);
        let s = flood([0, 2, 0], |p| w.get(&p).copied(), MAX_NET);
        assert_eq!(s.panels, vec![[0, 2, 0]]);
        assert_eq!(s.ports, vec![[0, 0, 1]]);
        assert_eq!(s.members.len(), 4);
    }

    #[test]
    fn start_outside_a_network_is_empty() {
        let w = world(&[([0, 0, 0], Node::Cable)]);
        let s = flood([9, 9, 9], |p| w.get(&p).copied(), MAX_NET);
        assert_eq!(s, Shape::default());
        assert_eq!(s.controllers.first().copied().filter(|_| s.controllers.len() == 1), None);
    }

    #[test]
    fn two_controllers_have_no_single_controller() {
        let w = world(&[([0, 0, 0], Node::Controller), ([1, 0, 0], Node::Cable), ([2, 0, 0], Node::Controller)]);
        let s = flood([1, 0, 0], |p| w.get(&p).copied(), MAX_NET);
        assert_eq!(s.controllers.len(), 2);
        assert_eq!(s.controllers.first().copied().filter(|_| s.controllers.len() == 1), None);
    }

    #[test]
    fn the_limit_stops_a_huge_network() {
        // A straight cable 5000 long.
        let s = flood([0, 0, 0], |p| (p[1] == 0 && p[2] == 0 && (0..5000).contains(&p[0])).then_some(Node::Cable), 100);
        assert!(s.truncated);
        assert!(s.members.len() <= 100);
        // A loop is visited once per position.
        let ring = |p: [i32; 3]| (p[1] == 0 && (0..3).contains(&p[0]) && (0..3).contains(&p[2]) && !(p[0] == 1 && p[2] == 1)).then_some(Node::Cable);
        let s = flood([0, 0, 0], ring, MAX_NET);
        assert_eq!(s.members.len(), 8);
        assert!(!s.truncated);
    }

    #[test]
    fn cache_rules_and_roles() {
        assert!(fresh(3, 100, 3, 150));
        assert!(!fresh(3, 100, 4, 101), "placing or breaking a block invalidates at once");
        assert!(!fresh(3, 100, 3, 100 + NET_TTL));
        assert_eq!(node_of(NET_CABLE), Some(Node::Cable));
        assert_eq!(node_of("refined_storage_horizon:cable"), None, "the energy cable does not carry the network");
        assert_eq!(node_of("refined_storage_horizon:controlador_red"), Some(Node::Controller));
        assert_eq!(node_of("refined_storage_horizon:drive_almacen"), Some(Node::Drive));
        assert_eq!(node_of("refined_storage_horizon:panel_almacen_2"), Some(Node::Panel));
        assert_eq!(node_of("refined_storage_horizon:panel_crafteo"), Some(Node::Panel));
        assert_eq!(node_of("refined_storage_horizon:importador"), Some(Node::Port));
        assert_eq!(node_of("refined_storage_horizon:detector_red"), Some(Node::Port));
        assert_eq!(node_of(TRANSMITTER), Some(Node::Transmitter));
        assert_eq!(node_of("minecraft:chest"), None);
    }

    #[test]
    fn nearest_transmitter_distance() {
        let net = Net {
            dim: "overworld".into(),
            shape: Shape { transmitters: vec![[0, 0, 0], [100, 0, 0]], ..Default::default() },
            epoch: 0,
            time: 0,
        };
        let (p, d) = nearest_transmitter(&net, [90.5, 0.5, 0.5]).unwrap();
        assert_eq!(p, [100, 0, 0]);
        assert!((d - 10.0).abs() < 1e-9);
        assert_eq!(net.sources().len(), 0);
    }
}


/// 1.38.3: the side opposite `side` (`up` for anything unknown).
pub fn opposite(side: &str) -> &'static str {
    match side {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        "west" => "east",
        "up" => "down",
        _ => "up",
    }
}

pub fn facing_static(side: &str) -> &'static str {
    opposite(opposite(side))
}

