//! 2.1.3: host tests of the block fixes (Disk Interface paths and filter, storage block discs).

use mod_api::prelude::ItemsHost;
use mod_api::testing::FakeHost;
use mod_api::*;

use crate::almacen;
use crate::rs2::{self, DiskKind};

fn host() -> (FakeHost, impl Sized) {
    mod_api::__private::initialize().unwrap();
    let phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
    let mut host = FakeHost::new();
    let ids = [
        "minecraft:cobblestone",
        "minecraft:dirt",
        "minecraft:diamond",
        "refined_storage_horizon:disco_1k",
        "refined_storage_horizon:disco_fluido_64k",
        "refined_storage_horizon:bloque_almacen_1k",
    ]
    .map(|s| Identifier::parse(s).unwrap());
    let _ = host.registries.resolve_items(ids);
    (host, phase)
}

fn stack(host: &FakeHost, id: &str, n: u32) -> ItemStack {
    ItemStack::new(host.item_key(&Identifier::parse(id).unwrap()).unwrap(), n).unwrap()
}

#[test]
fn fluid_discs_take_the_fluid_path_of_the_disk_interface() {
    assert_eq!(rs2::disk_if_kind("refined_storage_horizon:disco_1k"), DiskKind::Items);
    assert_eq!(rs2::disk_if_kind("refined_storage_horizon:disco_creativo"), DiskKind::Items);
    // A fluid disc is a storage disc too, but never goes down the item path.
    assert!(almacen::is_storage_disk_id("refined_storage_horizon:disco_fluido_64k"));
    assert_eq!(rs2::disk_if_kind("refined_storage_horizon:disco_fluido_64k"), DiskKind::Fluids);
    assert_eq!(rs2::disk_if_kind("refined_storage_horizon:disco_fluido_creativo"), DiskKind::Fluids);
    assert_eq!(rs2::disk_if_kind("refined_storage_horizon:disco_patrones"), DiskKind::Other);
    assert_eq!(rs2::disk_if_kind("minecraft:dirt"), DiskKind::Other);
}

#[test]
fn a_filtered_disc_is_done_only_when_nothing_on_it_passes() {
    let (host, _p) = host();
    let disk = stack(&host, "refined_storage_horizon:disco_1k", 1);
    let cob = stack(&host, "minecraft:cobblestone", 1);
    let dia = stack(&host, "minecraft:diamond", 1);
    let (disk, put) = almacen::disk_add(&host, &disk, &cob, 10).expect("cobblestone fits");
    assert_eq!(put, 10);
    let (disk, put) = almacen::disk_add(&host, &disk, &dia, 3).expect("diamonds fit");
    assert_eq!(put, 3);
    let h = &host;
    let is = |id: &'static str| move |p: &ItemStack| p.item().id(h) == id;
    // The first entry (cobblestone) is filtered out: the diamonds behind it are still found.
    let (key, proto, n) = almacen::disk_first_where(&host, &disk, is("minecraft:diamond")).expect("diamonds pass");
    assert_eq!(proto.item().id(&host), "minecraft:diamond");
    assert_eq!(n, 3);
    // Once they are out, nothing passes: the disc is done though it still holds cobblestone.
    let disk = almacen::disk_sub(&disk, &key, 3).unwrap();
    assert!(almacen::disk_first_where(&host, &disk, is("minecraft:diamond")).is_none());
    assert!(almacen::disk_first_where(&host, &disk, |_| true).is_some());
    assert!(almacen::disk_first_where(&host, &disk, is("minecraft:dirt")).is_none());
}

#[test]
fn the_filter_applies_to_fluid_discs() {
    let e = vec![("minecraft:water".to_string(), 1000), ("minecraft:lava".to_string(), 500)];
    assert_eq!(rs2::first_fluid_passing(&e, |_| true), Some(0));
    assert_eq!(rs2::first_fluid_passing(&e, |f| f == "minecraft:lava"), Some(1));
    assert_eq!(rs2::first_fluid_passing(&e, |f| f == "minecraft:milk"), None);
    let drained = vec![("minecraft:water".to_string(), 0), ("minecraft:lava".to_string(), 5)];
    assert_eq!(rs2::first_fluid_passing(&drained, |f| f == "minecraft:water"), None);
}

#[test]
fn a_storage_block_makes_its_disc_only_once() {
    use crate::rsextra::{self, Carry, K_HAS_HAD_DISC};
    let mut nbt = Compound::new();
    assert!(rsextra::should_make_disc(&nbt, false), "a new block makes its disc");
    assert!(!rsextra::should_make_disc(&nbt, true));
    nbt.insert(K_HAS_HAD_DISC.into(), Tag::Byte(1));
    assert!(!rsextra::should_make_disc(&nbt, false), "a block that had a disc never makes another");
    // Removed with the disc still inside (the container drops it) or already gone: the item is
    // empty. A block that never had a disc drops plain.
    assert!(matches!(rsextra::removal_carry(true, false), Some(Carry::Empty)));
    assert!(matches!(rsextra::removal_carry(false, true), Some(Carry::Empty)));
    assert!(rsextra::removal_carry(false, false).is_none());
}

#[test]
fn the_storage_block_item_carries_its_disc() {
    use crate::rsextra::{self, Carry};
    let (host, _p) = host();
    let disk = stack(&host, "refined_storage_horizon:disco_1k", 1);
    let dia = stack(&host, "minecraft:diamond", 1);
    let (disk, _) = almacen::disk_add(&host, &disk, &dia, 37).unwrap();
    let block = stack(&host, "refined_storage_horizon:bloque_almacen_1k", 1);
    // A crafted block brings nothing: it makes its disc when placed.
    assert!(rsextra::placed_carry(&host, &block).is_none());
    // Broken: the block item carries the disc, contents included, and gives it back.
    let carry = Carry::Disc(disk.to_nbt(&host).unwrap(), disk.clone());
    let mut drops = vec![ItemDrop::new(block.clone(), [0.5, 64.5, 0.5], [0.0; 3], 10)];
    let block_key = block.item();
    rsextra::apply_carry(&mut drops, carry.clone(), |s| s.item() == block_key, [0.5, 64.5, 0.5]);
    assert_eq!(drops.len(), 1, "no extra disc drops");
    assert_eq!(drops[0].stack.item(), block_key);
    let back = rsextra::placed_carry(&host, &drops[0].stack).expect("carries something").expect("a disc");
    assert_eq!(back.item().id(&host), "refined_storage_horizon:disco_1k");
    assert_eq!(almacen::disk_usage(&back), (1, 37));
    // Broken another way: the disc dropped by itself and the item is empty (makes none).
    let empty = rsextra::mark_block_item(&block, &Carry::Empty).unwrap();
    assert!(matches!(rsextra::placed_carry(&host, &empty), Some(None)));
    // Marking again replaces what it carried.
    let again = rsextra::mark_block_item(&drops[0].stack, &Carry::Empty).unwrap();
    assert!(matches!(rsextra::placed_carry(&host, &again), Some(None)));
    // The block item missing from the drops: the disc drops itself, nothing is lost.
    let mut none: Vec<ItemDrop> = Vec::new();
    rsextra::apply_carry(&mut none, carry, |s| s.item() == block_key, [0.5, 64.5, 0.5]);
    assert_eq!(none.len(), 1);
    assert_eq!(almacen::disk_usage(&none[0].stack), (1, 37));
}

#[test]
fn port_upgrade_slots_take_only_upgrades() {
    use crate::red::{MENU_INTERFACE, MENU_PORT, UP_SILK, UP_SPEED, UP_STACK, upgrade_slot_limit};
    let none: Vec<(String, u32)> = Vec::new();
    assert_eq!(upgrade_slot_limit(MENU_PORT, "minecraft:dirt", &none), 0);
    assert_eq!(upgrade_slot_limit(MENU_PORT, "refined_storage_horizon:disco_1k", &none), 0);
    assert_eq!(upgrade_slot_limit(MENU_PORT, UP_SPEED, &none), 4);
    assert_eq!(upgrade_slot_limit(MENU_PORT, UP_SILK, &none), 1);
    // At most 4 speed and one of each other kind across the slots.
    let three = vec![(UP_SPEED.to_string(), 3)];
    assert_eq!(upgrade_slot_limit(MENU_PORT, UP_SPEED, &three), 1);
    let stack = vec![(UP_STACK.to_string(), 1)];
    assert_eq!(upgrade_slot_limit(MENU_PORT, UP_STACK, &stack), 0);
    // The Interface reads only speed and stack.
    assert_eq!(upgrade_slot_limit(MENU_INTERFACE, UP_SILK, &none), 0);
    assert_eq!(upgrade_slot_limit(MENU_INTERFACE, UP_STACK, &none), 1);
}
