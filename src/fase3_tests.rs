//! 1.46.0: tests of phase 3's pure logic (grid order and filters, permissions, relay,
//! Network Transmitter state).

use crate::almacen::{Row, bucket_of, fluid_amount, fluid_name, fluid_of_bucket, order_rows, shown};
use crate::rs2::{self, CardView, decide};
use crate::rsextra::{PASS_THROUGH, RELAY_DEFAULT_PASS, relay_active, relay_mask};
use crate::rsnet::{self, Node, PASS_ALL, PASS_ENERGY, PASS_SECURITY, PASS_STORAGE, flood_gated, pass_needed};

fn row<'a>(name: &'a str, id: &'a str, count: u64, craft: bool, fluid: bool, changed: u64) -> Row<'a> {
    Row { name, id, count, craft, fluid, changed }
}

fn rows() -> Vec<Row<'static>> {
    vec![
        row("Piedra", "minecraft:stone", 50, false, false, 5),
        row("Antorcha", "minecraft:torch", 0, true, false, 9),
        row("Agua", "minecraft:water", 3000, false, true, 1),
        row("Hierro", "minecraft:iron_ingot", 7, true, false, 7),
    ]
}

#[test]
fn sorting_types_and_direction() {
    let r = rows();
    assert_eq!(order_rows(&r, "", 0, false, 0, 0), vec![2, 0, 3, 1]);
    assert_eq!(order_rows(&r, "", 0, true, 0, 0), vec![1, 3, 0, 2]);
    assert_eq!(order_rows(&r, "", 1, false, 0, 0), vec![2, 1, 3, 0]);
    assert_eq!(order_rows(&r, "", 2, false, 0, 0), vec![3, 0, 1, 2]);
    // Last modified: newest first.
    assert_eq!(order_rows(&r, "", 3, false, 0, 0), vec![1, 3, 0, 2]);
    assert_eq!(order_rows(&r, "", 3, true, 0, 0), vec![2, 0, 3, 1]);
}

#[test]
fn view_and_resource_filters() {
    let r = rows();
    // Stored only (not just craftable), craftable only.
    assert_eq!(order_rows(&r, "", 1, false, 1, 0), vec![2, 3, 0]);
    assert_eq!(order_rows(&r, "", 1, false, 2, 0), vec![1, 3]);
    // Items only, fluids only.
    assert_eq!(order_rows(&r, "", 1, false, 0, 1), vec![1, 3, 0]);
    assert_eq!(order_rows(&r, "", 1, false, 0, 2), vec![2]);
    assert!(!shown(&r[2], 2, 0));
    assert!(shown(&r[3], 2, 1));
    // Search and @mod still work with the filters.
    assert_eq!(order_rows(&r, "@minecraft", 1, false, 0, 2), vec![2]);
    assert_eq!(order_rows(&r, "hier", 0, false, 0, 0), vec![3]);
}

#[test]
fn grid_sizes() {
    use crate::almacen::{rows_for, size_name};
    let k = crate::almacen::kind_of_block("refined_storage_horizon:panel_almacen_1");
    assert_eq!([rows_for(k, 0), rows_for(k, 1), rows_for(k, 2), rows_for(k, 3)], [3, 5, 7, 9]);
    assert_eq!(size_name(3), "stretch");
}

#[test]
fn fluid_helpers() {
    assert_eq!(bucket_of("minecraft:water"), "minecraft:water_bucket");
    assert_eq!(bucket_of("minecraft:flowing_lava"), "minecraft:lava_bucket");
    assert_eq!(fluid_of_bucket("minecraft:lava_bucket").as_deref(), Some("minecraft:lava"));
    assert_eq!(fluid_of_bucket("minecraft:bucket"), None);
    assert_eq!(fluid_of_bucket("minecraft:milk_bucket"), None);
    assert_eq!(fluid_amount(250), "250mB");
    assert_eq!(fluid_amount(3000), "3B");
    assert_eq!(fluid_name("minecraft:water"), "Water");
    assert_eq!(fluid_name("create:honey"), "Honey");
}

#[test]
fn permissions() {
    let me = "aa";
    // A Security Manager with no card fails closed.
    assert!(!decide(&[], me, rs2::PERM_EXTRACT));
    // Own card decides, over the fallback.
    let cards = vec![CardView::Fallback(rs2::PERM_ALL), CardView::Player(me.into(), rs2::PERM_OPEN | rs2::PERM_EXTRACT)];
    assert!(decide(&cards, me, rs2::PERM_OPEN));
    assert!(decide(&cards, me, rs2::PERM_EXTRACT));
    assert!(!decide(&cards, me, rs2::PERM_INSERT));
    assert!(!decide(&cards, me, rs2::PERM_SECURITY));
    // Others get the fallback card.
    assert!(decide(&cards, "bb", rs2::PERM_INSERT));
    // Cards but no fallback: everyone else is denied everything.
    let only = vec![CardView::Player(me.into(), rs2::PERM_ALL)];
    for p in rs2::PERMS {
        assert!(!decide(&only, "bb", p));
        assert!(decide(&only, me, p));
    }
    // A fallback with nothing.
    assert!(!decide(&[CardView::Fallback(0)], "bb", rs2::PERM_OPEN));
    assert_eq!(rs2::PERMS.iter().fold(0, |a, b| a | b), rs2::PERM_ALL);
    assert_eq!(rs2::perm_name(4), "Build");
    // Horizon operator level 0 is an ordinary player; positive levels bypass the policy.
    assert!(!rs2::operator_level_allows(None));
    assert!(!rs2::operator_level_allows(Some(0)));
    assert!(rs2::operator_level_allows(Some(1)));
    assert!(rs2::operator_level_allows(Some(4)));
}

#[test]
fn multiple_security_managers_deny_overrides_grant() {
    let me = "aa";
    let grant = vec![CardView::Player(me.into(), rs2::PERM_ALL)];
    let deny = vec![CardView::Player(me.into(), rs2::PERM_OPEN)];
    let fallback_grant = vec![CardView::Fallback(rs2::PERM_ALL)];
    let fallback_deny = vec![CardView::Fallback(rs2::PERM_OPEN)];

    assert!(!rs2::decide_managers(&[grant.clone(), deny], me, rs2::PERM_INSERT));
    assert!(!rs2::decide_managers(&[fallback_grant.clone(), fallback_deny.clone()], "bb", rs2::PERM_INSERT));
    // Player-specific rules are evaluated before fallbacks; a manager with no player rule is PASS.
    assert!(rs2::decide_managers(&[grant.clone(), fallback_deny], me, rs2::PERM_INSERT));
    assert!(rs2::decide_managers(&[grant, Vec::new()], me, rs2::PERM_INSERT));
    // If no manager grants or denies and no fallback exists, the secured network stays locked.
    assert!(!rs2::decide_managers(&[Vec::new(), Vec::new()], me, rs2::PERM_INSERT));
}

#[test]
fn relay_modes_and_pass() {
    // Ignore, with a signal, without one (the relay before 1.46.0).
    assert!(relay_active(0, true) && relay_active(0, false));
    assert!(relay_active(1, true) && !relay_active(1, false));
    assert!(!relay_active(2, true) && relay_active(2, false));
    assert_eq!(relay_mask(RELAY_DEFAULT_PASS), PASS_ALL);
    assert_eq!(relay_mask(PASS_THROUGH), PASS_ALL);
    assert_eq!(relay_mask(PASS_ENERGY as i32 | PASS_STORAGE as i32), PASS_ENERGY | PASS_STORAGE);
    assert_eq!(relay_mask(0), 0);
    assert_eq!(pass_needed(Node::Controller), PASS_ENERGY);
    assert_eq!(pass_needed(Node::Security), PASS_SECURITY);
    assert_eq!(pass_needed(Node::Panel), 0);
}

#[test]
fn relay_splits_what_it_holds_back() {
    // Panel (0) - cable (1) - relay (2) - drive (3) - controller (4) - security (5), in a row.
    let nodes = [Node::Panel, Node::Cable, Node::Cable, Node::Drive, Node::Controller, Node::Security];
    let lookup = |p: [i32; 3]| if p[1] == 0 && p[2] == 0 && (0..6).contains(&p[0]) { Some((nodes[p[0] as usize], 0)) } else { None };
    let gate = |mask: u8| move |p: [i32; 3]| if p == [2, 0, 0] { mask } else { PASS_ALL };
    let all = flood_gated([0, 0, 0], lookup, |_| Vec::new(), gate(PASS_ALL), 100);
    assert_eq!(all.drives.len(), 1);
    assert_eq!(all.controllers.len(), 1);
    assert_eq!(all.security.len(), 1);
    assert!(all.partial.is_empty());
    let energy = flood_gated([0, 0, 0], lookup, |_| Vec::new(), gate(PASS_ENERGY), 100);
    assert_eq!(energy.members.len(), 6);
    assert!(energy.drives.is_empty());
    assert_eq!(energy.controllers.len(), 1);
    assert!(energy.security.is_empty());
    assert_eq!(energy.partial.len(), 3);
    // Seen from the other side, the far side is whole.
    let back = flood_gated([4, 0, 0], lookup, |_| Vec::new(), gate(PASS_ENERGY), 100);
    assert_eq!(back.drives.len(), 1);
    assert_eq!(back.panels.len(), 1);
    let _ = rsnet::PASS_AUTOCRAFTING;
}

#[test]
fn transmitter_states() {
    assert_eq!(rs2::transmitter_state(false, false, false, true), rs2::TX_MISSING_CARD);
    assert_eq!(rs2::transmitter_state(true, true, false, true), rs2::TX_OTHER_DIMENSION);
    assert_eq!(rs2::transmitter_state(true, false, false, true), rs2::TX_UNREACHABLE);
    assert_eq!(rs2::transmitter_state(true, false, true, false), rs2::TX_INACTIVE);
    assert_eq!(rs2::transmitter_state(true, false, true, true), rs2::TX_TRANSMITTING);
    assert_eq!(rs2::distance([0, 0, 0], [3, 4, 0]), 5);
    assert_eq!(rs2::transmitter_status(rs2::TX_TRANSMITTING, 12).0, "Transmitting: 12 block(s)");
    assert_eq!(rs2::transmitter_status(rs2::TX_MISSING_CARD, 0).0, "Missing Network Card");
}
