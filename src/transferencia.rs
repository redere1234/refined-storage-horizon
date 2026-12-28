//! 2.3.0: recipe transfer from a recipe viewer (JEI Horizon's "+") into the Crafting Grid and
//! the Pattern Grid, as RS 2's `CraftingGridRecipeTransferHandler` /
//! `PatternGridRecipeTransferHandler`.
//!
//! The viewer learns that our grids take recipes from
//! `assets/refined_storage_horizon/jei_horizon/transfer_targets.json` and sends the recipe id
//! through the game's `transfer_recipe_id`; the server asks the grid's `MenuPart::menu_transfer`
//! (here, `PanelMenu`). The answer is worked out from the recipe table; the items move on the
//! grid's next tick, where the network is in place (`apply`):
//! - the matrix goes back to the network (what doesn't fit, to the player), as the Clear button;
//! - each cell takes one item that fits the recipe's ingredient: from the network first (the
//!   one it holds most of, as RS 2), else from the player's inventory;
//! - in the Pattern Grid a cooking recipe switches to processing mode; stonecutting and
//!   smithing recipes switch to their own pattern modes while retaining their ordered inputs.
//!   Crafting recipes always switch back to crafting mode.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::serde_json::Value;
use mod_api::*;

use crate::almacen::{self, Key, Listed, Source};

/// Recipe types accepted as processing patterns by the Pattern Grid.
pub const COOKING: [&str; 4] = ["minecraft:smelting", "minecraft:blasting", "minecraft:smoking", "minecraft:campfire_cooking"];
pub const STONECUTTING: &str = "minecraft:stonecutting";
pub const SMITHING: [&str; 2] = ["minecraft:smithing_transform", "minecraft:smithing_trim"];

/// Pattern Grid modes persisted in the block entity. Non-crafting modes are encoded as
/// processing patterns for the autocrafter, while the mode number is retained for the editor.
pub const MODE_CRAFTING: u8 = 0;
pub const MODE_PROCESSING: u8 = 1;
pub const MODE_STONECUTTER: u8 = 2;
pub const MODE_SMITHING_TABLE: u8 = 3;

/// What a transfer puts in the grid: an ingredient per matrix cell (row by row), and for a
/// processing recipe its result.
#[derive(Clone)]
pub struct Plan {
    pub cells: Vec<Option<Ingredient>>,
    pub processing: Option<ItemStack>,
    /// 0 crafting, 1 processing, 2 stonecutter, 3 smithing table.
    pub mode: u8,
    /// 2.3.1: Shift + "+" (the viewer's max transfer): the Crafting Grid gets as many full
    /// sets as the network and the inventory give, up to each item's stack size.
    pub max: bool,
}

/// Transfers waiting for their grid's tick: (player, plan) by grid.
pub(crate) static TRANSFERS: Mutex<Option<HashMap<Key, (u128, Plan)>>> = Mutex::new(None);

/// Where the `n` filled cells of a shaped recipe go in a 3×3 matrix, from its `pattern` rows
/// (the game lists a shaped recipe's ingredients row by row, empty cells left out). None when
/// it does not fit 3×3 or the count does not match.
pub fn shaped_cells(pattern: &[String], n: usize) -> Option<Vec<usize>> {
    if pattern.is_empty() || pattern.len() > 3 || pattern.iter().any(|r| r.chars().count() > 3) {
        return None;
    }
    let mut out = Vec::new();
    for (row, line) in pattern.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            if ch != ' ' {
                out.push(row * 3 + col);
            }
        }
    }
    (out.len() == n).then_some(out)
}

/// The plan for recipe `id` in a Crafting Grid (`pattern` false) or a Pattern Grid. None when
/// the grid can't take it (unknown recipe, a type it doesn't take, a special recipe, larger
/// than 3×3).
fn processing_plan(ingredients: &[Ingredient], results: &[ItemStack], mode: u8, expected_inputs: usize) -> Option<Plan> {
    if ingredients.len() != expected_inputs || ingredients.len() > 9 {
        return None;
    }
    let output = results.first()?.clone();
    let mut cells: Vec<Option<Ingredient>> = vec![None; 9];
    for (cell, ingredient) in ingredients.iter().enumerate() {
        cells[cell] = Some(ingredient.clone());
    }
    Some(Plan { cells, processing: Some(output), mode, max: false })
}

pub fn plan(host: &dyn ServerHost, id: &str, pattern: bool) -> Option<Plan> {
    if let Some(r) = host.recipes_of_type("minecraft:crafting").iter().find(|r| r.id == id) {
        if r.ingredients.is_empty() || r.ingredients.len() > 9 {
            return None;
        }
        let mut cells: Vec<Option<Ingredient>> = vec![None; 9];
        match r.json.get("pattern").and_then(Value::as_array) {
            Some(rows) => {
                let rows: Vec<String> = rows.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
                let at = shaped_cells(&rows, r.ingredients.len())?;
                for (cell, ing) in at.into_iter().zip(r.ingredients.iter()) {
                    cells[cell] = Some(ing.clone());
                }
            }
            None => {
                for (cell, ing) in r.ingredients.iter().enumerate() {
                    cells[cell] = Some(ing.clone());
                }
            }
        }
        return Some(Plan { cells, processing: None, mode: MODE_CRAFTING, max: false });
    }
    if !pattern {
        return None;
    }
    for kind in COOKING {
        if let Some(r) = host.recipes_of_type(kind).iter().find(|r| r.id == id) {
            return processing_plan(&r.ingredients, &r.results, MODE_PROCESSING, 1);
        }
    }
    if let Some(r) = host.recipes_of_type(STONECUTTING).iter().find(|r| r.id == id) {
        return processing_plan(&r.ingredients, &r.results, MODE_STONECUTTER, 1);
    }
    for kind in SMITHING {
        if let Some(r) = host.recipes_of_type(kind).iter().find(|r| r.id == id) {
            return processing_plan(&r.ingredients, &r.results, MODE_SMITHING_TABLE, 3);
        }
    }
    None
}

/// Whether `stack` fits `ing`: first by the ingredient's listed ids (cheap), then the game's
/// own test (components, custom ingredients).
fn fits(host: &dyn Host, ing: &Ingredient, stack: &ItemStack) -> bool {
    if !ing.items.is_empty() && ing.custom.is_none() && ing.children.is_none() && !ing.items.contains(&stack.item().id(host)) {
        return false;
    }
    ing.test(host, stack)
}

/// A representative item for a Pattern Grid ghost input. Prefer what the network actually
/// stores and otherwise fall back to the ingredient's first advertised item id. No item is taken.
fn ghost_stack(host: &dyn Host, listing: &[Listed], ing: &Ingredient) -> Option<ItemStack> {
    let mut found: Vec<&Listed> = listing
        .iter()
        .filter(|entry| entry.count > 0 && fits(host, ing, &entry.proto))
        .collect();
    found.sort_by(|a, b| b.count.cmp(&a.count));
    if let Some(entry) = found.first() {
        return almacen::keep_count(entry.proto.clone(), 1);
    }
    for id in &ing.items {
        let Some(identifier) = Identifier::parse(id).ok() else { continue };
        let Some(item) = host.item_key(&identifier) else { continue };
        if let Some(stack) = ItemStack::new(item, 1) {
            return Some(stack);
        }
    }
    None
}

/// One item for `ing`: the network's (the one it holds most of), else the player's inventory.
fn take_one(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], listing: &[Listed], ing: &Ingredient, player: PlayerRef) -> Option<ItemStack> {
    let mut found: Vec<&Listed> = listing.iter().filter(|l| l.count > 0 && fits(&*host, ing, &l.proto)).collect();
    found.sort_by(|a, b| b.count.cmp(&a.count));
    for l in found {
        if almacen::extract(host, level, sources, &l.proto, 1) == 1 {
            return almacen::keep_count(l.proto.clone(), 1);
        }
    }
    let inv = player.entity().capability(host, &ENTITY_ITEMS, ())?;
    let size = inv.size(host).min(36);
    for i in 0..size {
        let Some(r) = inv.resource(host, i) else { continue };
        if inv.amount(host, i) == 0 {
            continue;
        }
        let Some(one) = r.to_stack(1) else { continue };
        if !fits(&*host, ing, &one) {
            continue;
        }
        let got = host.transaction(|h, tx| Ok::<u32, ()>(inv.extract(h, tx, i, &r, 1))).unwrap_or(0);
        if got == 1 {
            return Some(one);
        }
    }
    None
}

/// 2.3.1: one more of exactly `proto` (same components): the network's, else the player's
/// inventory.
fn take_same(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], proto: &ItemStack, player: PlayerRef) -> Option<ItemStack> {
    let one = almacen::keep_count(proto.clone(), 1)?;
    if almacen::extract(host, level, sources, &one, 1) == 1 {
        return Some(one);
    }
    let key = almacen::stack_key(&*host, &one)?;
    let inv = player.entity().capability(host, &ENTITY_ITEMS, ())?;
    let size = inv.size(host).min(36);
    for i in 0..size {
        let Some(r) = inv.resource(host, i) else { continue };
        if inv.amount(host, i) == 0 || r.item() != one.item() {
            continue;
        }
        if r.to_stack(1).and_then(|st| almacen::stack_key(&*host, &st)).as_deref() != Some(key.as_str()) {
            continue;
        }
        let got = host.transaction(|h, tx| Ok::<u32, ()>(inv.extract(h, tx, i, &r, 1))).unwrap_or(0);
        if got == 1 {
            return Some(one);
        }
    }
    None
}

/// 2.3.1: after one set is in the matrix, adds whole sets (one more in every filled cell per
/// round) while every cell gets its item and stays within its stack size. A round that can't
/// be completed is given back, so the matrix always holds full sets. How many sets it added.
fn fill_max(host: &mut dyn ServerHost, level: LevelRef, sources: &[Source], items: &mut [Option<ItemStack>], player: PlayerRef) -> u32 {
    let cells: Vec<usize> = almacen::MATRIX.filter(|&s| items.get(s).is_some_and(|i| i.is_some())).collect();
    if cells.is_empty() {
        return 0;
    }
    let mut added = 0;
    'rounds: for _ in 0..64 {
        // Room in every cell first.
        for &s in &cells {
            let Some(st) = items[s].as_ref() else { break 'rounds };
            let max = host.max_stack_size(st.item()).unwrap_or(64).max(1);
            if st.count() >= max {
                break 'rounds;
            }
        }
        let mut taken: Vec<ItemStack> = Vec::new();
        for &s in &cells {
            let Some(proto) = items[s].clone() else { break };
            match take_same(host, level, sources, &proto, player) {
                Some(one) => taken.push(one),
                None => break,
            }
        }
        if taken.len() < cells.len() {
            // Not a whole set: back to the network (what doesn't fit, to the player).
            for one in taken {
                if let Some(left) = almacen::insert(host, level, sources, one) {
                    let _ = player.give_stack(host, left);
                }
            }
            break;
        }
        for &s in &cells {
            if let Some(st) = items[s].take() {
                let n = st.count() + 1;
                items[s] = almacen::keep_count(st, n);
            }
        }
        added += 1;
    }
    added
}

/// Carries out a waiting transfer on the grid's tick: the matrix `items` (the grid's own
/// slots) and, for the Pattern Grid, its mode and processing outputs in `nbt`. How many cells
/// it filled.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply(
    host: &mut dyn ServerHost,
    level: LevelRef,
    sources: &[Source],
    listing: &[Listed],
    items: &mut Vec<Option<ItemStack>>,
    nbt: &mut Compound,
    pattern: bool,
    player: PlayerRef,
    plan: &Plan,
) -> usize {
    if items.len() < almacen::CRAFT_SLOTS {
        items.resize(almacen::CRAFT_SLOTS, None);
    }
    almacen::clear_matrix(host, level, sources, items, Some(player));
    if pattern {
        nbt.insert("modo_patron".into(), Tag::Int(plan.mode as i32));
        // Keep the legacy flag so existing code and saved-world readers remain compatible.
        nbt.insert("modo_proc".into(), Tag::Int(plan.processing.is_some() as i32));
        for i in 0..9 {
            nbt.remove(&format!("proc_salida_{i}").as_str().into());
            nbt.remove(&format!("patron_entrada_{i}").as_str().into());
        }
        if let Some(out) = plan.processing.as_ref().and_then(|o| o.to_nbt(&*host)) {
            nbt.insert("proc_salida_0".into(), Tag::Compound(out));
        }
    }
    let mut filled = 0;
    for (k, slot) in almacen::MATRIX.enumerate() {
        let Some(ing) = plan.cells.get(k).cloned().flatten() else { continue };
        if items[slot].is_some() {
            continue;
        }
        if pattern {
            if let Some(one) = ghost_stack(&*host, listing, &ing)
                && let Some(tag) = one.to_nbt(&*host)
            {
                nbt.insert(format!("patron_entrada_{k}").as_str().into(), Tag::Compound(tag));
                filled += 1;
            }
        } else if let Some(one) = take_one(host, level, sources, listing, &ing, player) {
            items[slot] = Some(one);
            filled += 1;
        }
    }
    if plan.max && !pattern && filled > 0 {
        let _ = fill_max(host, level, sources, items, player);
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::shaped_cells;

    fn p(rows: &[&str]) -> Vec<String> {
        rows.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn shaped_recipes_keep_their_layout() {
        // A pickaxe: three on top, the sticks down the middle.
        assert_eq!(shaped_cells(&p(&["###", " | ", " | "]), 5), Some(vec![0, 1, 2, 4, 7]));
        // A 2×2 recipe (crafting table) sits top left.
        assert_eq!(shaped_cells(&p(&["##", "##"]), 4), Some(vec![0, 1, 3, 4]));
        // Larger than 3×3, or the wrong count: not ours.
        assert_eq!(shaped_cells(&p(&["####"]), 4), None);
        assert_eq!(shaped_cells(&p(&["##"]), 3), None);
    }
}
