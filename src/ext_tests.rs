//! 2.1.2: host tests of the External Storage (the API's `FakeHost`): the inventory it reaches
//! joins the network's storage, the grids list it, and taking and storing go through it.

use std::collections::BTreeMap;

use mod_api::prelude::ItemsHost;
use mod_api::testing::FakeHost;
use mod_api::*;

use crate::almacen::{self, Filter, Source};
use crate::rsextra::{self, SRC_EXTERNAL};

const EXT: [i32; 3] = [0, 64, 0];
const CHEST: [i32; 3] = [1, 64, 0];

/// A world in place (block entities readable) with a 27-slot chest beside the external storage.
fn world() -> (FakeHost, impl Sized) {
    mod_api::__private::initialize().unwrap();
    let phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
    let mut host = FakeHost::new();
    let ids = ["minecraft:cobblestone", "minecraft:dirt", "minecraft:diamond", "refined_storage_horizon:mejora_pila"].map(|s| Identifier::parse(s).unwrap());
    // The item table is per process: a second test finds it resolved already.
    let _ = host.registries.resolve_items(ids);
    host.level.set_block(CHEST, "minecraft:chest");
    host.level.block_entity(CHEST).with_items(27);
    rsextra::TEST_TARGETS.with(|m| m.borrow_mut().insert(EXT, CHEST));
    (host, phase)
}

fn stack(host: &FakeHost, id: &str, n: u32) -> ItemStack {
    ItemStack::new(host.item_key(&Identifier::parse(id).unwrap()).unwrap(), n).unwrap()
}

fn count(host: &FakeHost, id: &str) -> u32 {
    host.level.block_entity_at(CHEST).unwrap().items.as_ref().unwrap().count(id)
}

fn put(host: &mut FakeHost, slot: usize, s: ItemStack) {
    host.level.block_entity(CHEST).items.as_mut().unwrap().slots[slot] = Some(s);
}

#[test]
fn the_chest_behind_it_is_the_target() {
    // Placed against the chest (east of it): facing west draws the head east, onto the chest.
    let cands = crate::red::port_targets(EXT, "west");
    assert_eq!(cands, vec![CHEST, [-1, 64, 0]]);
    assert_eq!(rsextra::pick_target(cands.clone(), |t| t == CHEST), Some(CHEST));
    // Nothing behind: the inventory in front.
    assert_eq!(rsextra::pick_target(cands.clone(), |t| t == [-1, 64, 0]), Some([-1, 64, 0]));
    assert_eq!(rsextra::pick_target(cands, |_| false), None);
    // A port has no target without a facing.
    assert!(crate::red::port_targets(EXT, "").is_empty());
}

#[test]
fn the_side_it_touches_is_the_face_toward_it() {
    assert_eq!(crate::red::face_toward(CHEST, EXT), Some(Direction::West));
    assert_eq!(crate::red::face_toward([0, 63, 0], EXT), Some(Direction::Up));
    assert_eq!(crate::red::face_toward([5, 64, 0], EXT), None);
}

#[test]
fn a_chest_is_listed_through_it() {
    let (mut host, _p) = world();
    let cob = stack(&host, "minecraft:cobblestone", 40);
    put(&mut host, 0, cob.clone());
    { let s = stack(&host, "minecraft:cobblestone", 24); put(&mut host, 5, s); }
    { let s = stack(&host, "minecraft:dirt", 3); put(&mut host, 7, s); }
    let level = host.level.level();
    let list = rsextra::contents_at(&mut host, level, EXT, CHEST, &Filter::default());
    // The same item in two slots is one entry.
    assert_eq!(list.len(), 2);
    let total: BTreeMap<String, u64> = list.iter().map(|(k, _, n)| (k.clone(), *n)).collect();
    assert_eq!(total.get(&almacen::stack_key(&host, &cob).unwrap()), Some(&64));
    // Through the network: the grid's aggregate sees it.
    let sources = vec![Source { pos: EXT, kind: SRC_EXTERNAL }];
    let all = almacen::aggregate(&mut host, level, &sources);
    assert_eq!(all.get(&almacen::stack_key(&host, &cob).unwrap()).map(|e| e.1), Some(64));
    assert_eq!(all.values().map(|e| e.1).sum::<u64>(), 67);
}

#[test]
fn two_external_storages_on_one_chest_count_it_once() {
    let (mut host, _p) = world();
    { let s = stack(&host, "minecraft:dirt", 10); put(&mut host, 0, s); }
    rsextra::TEST_TARGETS.with(|m| m.borrow_mut().insert([2, 64, 0], CHEST));
    let level = host.level.level();
    let sources = vec![Source { pos: EXT, kind: SRC_EXTERNAL }, Source { pos: [2, 64, 0], kind: SRC_EXTERNAL }];
    let all = almacen::aggregate(&mut host, level, &sources);
    assert_eq!(all.values().map(|e| e.1).sum::<u64>(), 10);
}

#[test]
fn the_network_takes_from_the_chest() {
    let (mut host, _p) = world();
    { let s = stack(&host, "minecraft:cobblestone", 10); put(&mut host, 0, s); }
    { let s = stack(&host, "minecraft:cobblestone", 10); put(&mut host, 3, s); }
    let level = host.level.level();
    let sources = vec![Source { pos: EXT, kind: SRC_EXTERNAL }];
    let one = stack(&host, "minecraft:cobblestone", 1);
    assert_eq!(almacen::extract(&mut host, level, &sources, &one, 15), 15);
    assert_eq!(count(&host, "minecraft:cobblestone"), 5);
    // Never more than there is; another item is not taken.
    let level = host.level.level();
    assert_eq!(almacen::extract(&mut host, level, &sources, &one, 64), 5);
    let dirt = stack(&host, "minecraft:dirt", 1);
    let level = host.level.level();
    assert_eq!(almacen::extract(&mut host, level, &sources, &dirt, 1), 0);
    // The exporters find the item to export there.
    { let s = stack(&host, "minecraft:diamond", 2); put(&mut host, 0, s); }
    let level = host.level.level();
    assert!(almacen::find_proto(&mut host, level, &sources, one.item()).is_none());
    let dia = stack(&host, "minecraft:diamond", 1);
    assert!(almacen::find_proto(&mut host, level, &sources, dia.item()).is_some());
}

#[test]
fn the_network_stores_in_the_chest() {
    let (mut host, _p) = world();
    let level = host.level.level();
    let sources = vec![Source { pos: EXT, kind: SRC_EXTERNAL }];
    let d = stack(&host, "minecraft:dirt", 50);
    let left = almacen::insert(&mut host, level, &sources, d);
    assert!(left.is_none(), "all of it fits");
    assert_eq!(count(&host, "minecraft:dirt"), 50);
    // A full chest gives back what does not fit.
    for slot in 0..27 {
        { let s = stack(&host, "minecraft:cobblestone", 64); put(&mut host, slot, s); }
    }
    let level = host.level.level();
    let d = stack(&host, "minecraft:dirt", 7);
    let back = almacen::insert(&mut host, level, &sources, d).expect("nothing fits");
    assert_eq!(back.count(), 7);
}

#[test]
fn its_filter_decides_what_it_shows_takes_and_stores() {
    let (mut host, _p) = world();
    { let s = stack(&host, "minecraft:cobblestone", 8); put(&mut host, 0, s); }
    { let s = stack(&host, "minecraft:dirt", 8); put(&mut host, 1, s); }
    let level = host.level.level();
    let white = Filter { ids: vec!["minecraft:dirt".into()], except: false };
    let black = Filter { ids: vec!["minecraft:dirt".into()], except: true };
    let shown = |host: &mut FakeHost, f: &Filter| rsextra::contents_at(host, level, EXT, CHEST, f).into_iter().map(|e| e.1.item().id(&*host)).collect::<Vec<_>>();
    assert_eq!(shown(&mut host, &white), vec!["minecraft:dirt".to_string()]);
    assert_eq!(shown(&mut host, &black), vec!["minecraft:cobblestone".to_string()]);
    let cob = stack(&host, "minecraft:cobblestone", 1);
    assert_eq!(rsextra::extract_at(&mut host, level, EXT, CHEST, &white, &cob, 8), 0);
    assert_eq!(rsextra::extract_at(&mut host, level, EXT, CHEST, &black, &cob, 8), 8);
    let dirt = stack(&host, "minecraft:dirt", 5);
    assert_eq!(rsextra::insert_at(&mut host, level, EXT, CHEST, &black, &dirt, 5), 5, "a black-listed item is not stored");
    assert_eq!(rsextra::insert_at(&mut host, level, EXT, CHEST, &white, &dirt, 5), 0);
    assert_eq!(count(&host, "minecraft:dirt"), 13);
}

#[test]
fn without_an_inventory_it_holds_nothing() {
    let (mut host, _p) = world();
    host.level.remove_block_entity(CHEST);
    let level = host.level.level();
    assert!(rsextra::contents_at(&mut host, level, EXT, CHEST, &Filter::default()).is_empty());
    let dirt = stack(&host, "minecraft:dirt", 5);
    assert_eq!(rsextra::insert_at(&mut host, level, EXT, CHEST, &Filter::default(), &dirt, 5), 5);
    assert_eq!(rsextra::extract_at(&mut host, level, EXT, CHEST, &Filter::default(), &dirt, 5), 0);
}

#[test]
fn mixed_processing_patterns_plan_items_and_fluids() {
    use crate::autocraft::{self, fluid_resource_key};

    let (mut host, _phase) = world();
    let ids = [
        "minecraft:iron_ore",
        "minecraft:iron_ingot",
        "minecraft:water_bucket",
        "minecraft:lava_bucket",
        autocraft::PATTERN_PROCESSING,
    ].map(|id| Identifier::parse(id).unwrap());
    let _ = host.registries.resolve_items(ids);
    let _ = host.registries.resolve_fluids(["minecraft:empty", "minecraft:water", "minecraft:lava"]);

    let ore = stack(&host, "minecraft:iron_ore", 1);
    let ingots = stack(&host, "minecraft:iron_ingot", 2);
    let mixed = autocraft::encode_processing_pattern_mixed(
        &host,
        &[Some(ore.clone())],
        &[ingots],
        &[("minecraft:water".into(), 1_000)],
        &[("minecraft:lava".into(), 250)],
    ).expect("mixed processing pattern encodes");
    let parsed = autocraft::read_pattern(&host, &mixed).expect("mixed pattern parses");
    assert!(parsed.is_processing);
    assert_eq!(parsed.fluid_inputs, vec![("minecraft:water".into(), 1_000)]);
    assert_eq!(parsed.fluid_output_targets(), vec![("minecraft:lava".into(), 250)]);
    assert_eq!(parsed.output_amounts().iter().find(|(key, _)| key == &fluid_resource_key("minecraft:lava")).map(|(_, n)| *n), Some(250));

    let ore_key = almacen::stack_key(&host, &ore).unwrap();
    let recipes = autocraft::recipes_of(&[(("overworld".into(), [0, 64, 0]), parsed.clone())]);
    let stock = std::collections::HashMap::from([
        (ore_key, 2),
        (fluid_resource_key("minecraft:water"), 2_000),
    ]);
    assert_eq!(autocraft::plan(&parsed.out_key, 3, &stock, &recipes, 0, 100), Ok(vec![(0, 2)]));
    assert_eq!(autocraft::plan(&fluid_resource_key("minecraft:lava"), 500, &stock, &recipes, 0, 100), Ok(vec![(0, 2)]));

    let fluid_only = autocraft::encode_processing_pattern_mixed(
        &host,
        &[],
        &[],
        &[("minecraft:water".into(), 1_000)],
        &[("minecraft:lava".into(), 250)],
    ).expect("fluid-only pattern encodes");
    let parsed_fluid = autocraft::read_pattern(&host, &fluid_only).expect("fluid-only pattern parses");
    let recipes = autocraft::recipes_of(&[(("overworld".into(), [1, 64, 0]), parsed_fluid.clone())]);
    let stock = std::collections::HashMap::from([(fluid_resource_key("minecraft:water"), 2_000)]);
    assert_eq!(parsed_fluid.out_key, fluid_resource_key("minecraft:lava"));
    assert_eq!(autocraft::plan(&parsed_fluid.out_key, 500, &stock, &recipes, 0, 100), Ok(vec![(0, 2)]));
}

#[test]
fn storage_settings_as_rs2() {
    use crate::rscfg::StoreCfg;
    let on = StoreCfg { on: true, ..Default::default() };
    assert!(on.visible() && on.can_extract() && on.can_insert("minecraft:dirt"));
    let insert_only = StoreCfg { access: 1, ..on.clone() };
    assert!(insert_only.can_insert("minecraft:dirt") && !insert_only.can_extract());
    let extract_only = StoreCfg { access: 2, ..on.clone() };
    assert!(!extract_only.can_insert("minecraft:dirt") && extract_only.can_extract());
    let off = StoreCfg { on: false, ..on.clone() };
    assert!(!off.visible() && !off.can_extract() && !off.can_insert("minecraft:dirt"));
    let white = StoreCfg { filter: Filter { ids: vec!["minecraft:dirt".into()], except: false }, void: true, ..on };
    assert!(white.can_insert("minecraft:dirt") && !white.can_insert("minecraft:stone"));
    assert!(white.voids("minecraft:dirt") && !white.voids("minecraft:stone"));
}

#[test]
fn it_reaches_a_tank_for_liquids() {
    let (mut host, _p) = world();
    let _ = host.registries.resolve_fluids(["minecraft:empty", "minecraft:water"]);
    let tank_pos = [0, 64, 5];
    rsextra::TEST_TARGETS.with(|m| m.borrow_mut().insert([0, 64, 4], tank_pos));
    host.level.block_entity(tank_pos).tanks.push(mod_api::testing::FakeTank::new(8000));
    let level = host.level.level();
    let found = rsextra::external_tanks(&mut host, level, [0, 64, 4]);
    assert_eq!(found.as_ref().map(|f| f.0), Some(tank_pos));
    // The chest has no tank: nothing for liquids there.
    assert!(rsextra::external_tanks(&mut host, level, EXT).is_none());
}

#[test]
fn the_autocrafting_upgrade_is_read_and_asks_for_what_is_missing() {
    use crate::red::{PortUps, missing_to_craft};
    let mut u = PortUps::default();
    u.add(crate::rs2::AUTOCRAFTING_UPGRADE, 1);
    assert!(u.autocraft);
    assert_eq!(PortUps::unpack(u.pack()), u);
    let white = Filter { ids: vec!["minecraft:torch".into(), "minecraft:chest".into()], except: false };
    // In stock: nothing to ask. Missing and craftable: that one.
    assert_eq!(missing_to_craft(&white, |_| true, |_| true), None);
    assert_eq!(missing_to_craft(&white, |i| i == "minecraft:torch", |_| true), Some("minecraft:chest".into()));
    assert_eq!(missing_to_craft(&white, |_| false, |i| i == "minecraft:chest"), Some("minecraft:chest".into()));
    assert_eq!(missing_to_craft(&white, |_| false, |_| false), None);
    // A black list asks for nothing.
    let black = Filter { except: true, ..white };
    assert_eq!(missing_to_craft(&black, |_| false, |_| true), None);
}

#[test]
fn upgrades_are_only_read_from_the_upgrade_slots() {
    let (host, _p) = world();
    // An Interfaz exporting a Stack Upgrade: it is not an upgrade of the Interfaz.
    let mut items: Vec<Option<ItemStack>> = vec![None; crate::red::PORT_UPGRADE_SLOTS + crate::red::IF_N];
    items[crate::red::PORT_UPGRADE_SLOTS] = Some(stack(&host, "refined_storage_horizon:mejora_pila", 1));
    assert!(crate::red::PortUps::read(&host, &items).stack, "the whole list sees it");
    let ups = crate::red::PortUps::read(&host, &items[..crate::red::PORT_UPGRADE_SLOTS]);
    assert_eq!(ups, crate::red::PortUps::default());
}
