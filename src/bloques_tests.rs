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
