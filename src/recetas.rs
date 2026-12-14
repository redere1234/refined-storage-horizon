//! 2.1.3: Refined Storage 2's `upgrade_with_enchanted_book` crafting recipes.
//!
//! RS 2 does not craft the Silk Touch / Fortune upgrades with a plain book: the recipe is a
//! shaped 3 x 3 pattern whose book must carry the exact enchantment and level, and the
//! serializer checks that enchantment itself (`UpgradeWithEnchantedBookRecipe`). Horizon's
//! mod API hands a crafting kind the whole grid, components included, so the check can be
//! reproduced exactly with our own ids.
//!
//! Pattern (row by row), as in RS 2:
//!
//! ```text
//! I B I     I = hierro_enriquecido (quartz enriched iron)
//! S U S     B = enchanted book (enchantment + level)
//! I I I     S = bookshelf, U = mejora_base (upgrade)
//! ```

use mod_api::*;

use crate::red;

/// The recipe serializer's own id, `refined_storage_horizon:upgrade_with_enchanted_book`.
pub const SERIALIZER: &str = "upgrade_with_enchanted_book";

/// The decoded recipe. Kept small and `Wire` so it crosses to the game and LAN clients.
#[derive(Clone, Debug, PartialEq, mod_api::Wire)]
struct BookUpgrade {
    enchantment: String,
    level: u32,
    /// The result item's id, as written in the recipe file.
    result: String,
}

/// `CraftingRecipeKind` owning the item keys the pattern needs and the four upgrades it may
/// produce. Keys are resolved once, at registration.
struct BookUpgradeKind {
    enriched_iron: ItemKey,
    enchanted_book: ItemKey,
    bookshelf: ItemKey,
    base_upgrade: ItemKey,
    results: Vec<(String, ItemKey)>,
}

/// Register the serializer. Every recipe of this type in `data/*/recipe/` is read by it.
pub fn register(r: &mut dyn Registrar) {
    let results = std::iter::once((red::UP_SILK, r.item_key(red::UP_SILK)))
        .chain(red::UP_FORTUNE.into_iter().map(|id| (id, r.item_key(id))))
        .map(|(id, key)| (id.to_string(), key))
        .collect();
    let kind = BookUpgradeKind {
        enriched_iron: r.item_key("refined_storage_horizon:hierro_enriquecido"),
        enchanted_book: r.item_key("minecraft:enchanted_book"),
        bookshelf: r.item_key("minecraft:bookshelf"),
        base_upgrade: r.item_key("refined_storage_horizon:mejora_base"),
        results,
    };
    r.register_crafting_recipe_serializer(SERIALIZER, kind);
}

impl CraftingRecipeKind for BookUpgradeKind {
    type Value = BookUpgrade;

    fn codec(&self) -> Option<CraftingRecipeCodec<Self::Value>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<Self::Value, String> {
        let enchantment = string_field(json, "enchantment")
            .ok_or_else(|| "missing \"enchantment\"".to_string())?;
        if !enchantment.contains(':') {
            return Err(format!("invalid enchantment {enchantment:?}"));
        }
        let result = json
            .find("\"result\"")
            .map(|at| &json[at..])
            .and_then(|tail| string_field(tail, "id"))
            .ok_or_else(|| "missing \"result.id\"".to_string())?;
        if !self.results.iter().any(|(id, _)| id == &result) {
            return Err(format!("unsupported upgrade result {result:?}"));
        }
        let level = int_field(json, "level").unwrap_or(1);
        if !(1..=255).contains(&level) {
            return Err(format!("invalid enchantment level {level}"));
        }
        Ok(BookUpgrade { enchantment, level, result })
    }

    fn write(&self, value: &Self::Value) -> Result<String, String> {
        Ok(format!(
            "{{\"enchantment\":\"{}\",\"level\":{},\"result\":{{\"id\":\"{}\"}}}}",
            value.enchantment, value.level, value.result
        ))
    }

    fn matches(&self, value: &Self::Value, grid: CraftingGrid) -> bool {
        if grid.width != 3 || grid.height != 3 || grid.cells.len() != 9 {
            return false;
        }
        let item = |i: usize, key: ItemKey| {
            grid.cells[i]
                .as_ref()
                .is_some_and(|stack| stack.item() == key && stack.count() > 0)
        };
        let book = grid.cells[1].as_ref().is_some_and(|stack| {
            stack.item() == self.enchanted_book
                && stack.count() > 0
                && book_has(stack, &value.enchantment, value.level)
        });
        book
            && item(0, self.enriched_iron)
            && item(2, self.enriched_iron)
            && item(3, self.bookshelf)
            && item(4, self.base_upgrade)
            && item(5, self.bookshelf)
            && item(6, self.enriched_iron)
            && item(7, self.enriched_iron)
            && item(8, self.enriched_iron)
    }

    fn assemble(&self, value: &Self::Value, _: CraftingGrid) -> Option<ItemStack> {
        let key = self
            .results
            .iter()
            .find(|(id, _)| id == &value.result)
            .map(|(_, key)| *key)?;
        ItemStack::new(key, 1)
    }
}

/// Whether the stack's `minecraft:stored_enchantments` component gives `enchantment` exactly
/// `level`. Enchanted books keep enchantments in that component; a plain book has none.
fn book_has(stack: &ItemStack, enchantment: &str, level: u32) -> bool {
    let Some(patch) = stack.components() else {
        return false;
    };
    let Some((_, stored)) = patch
        .as_nbt()
        .iter()
        .find(|(key, _)| key.to_string_lossy() == "minecraft:stored_enchantments")
    else {
        return false;
    };
    let Some(got) = stored.get(enchantment) else {
        return false;
    };
    let got = match got {
        Tag::Byte(v) => i64::from(*v),
        Tag::Short(v) => i64::from(*v),
        Tag::Int(v) => i64::from(*v),
        Tag::Long(v) => *v,
        _ => return false,
    };
    got == i64::from(level)
}

/// The string value of a `"key":"value"` member, without pulling a JSON parser into the mod.
fn string_field(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{key}\"");
    let at = json.find(&pattern)? + pattern.len();
    let rest = json[at..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// The integer value of a `"key":123` member.
fn int_field(json: &str, key: &str) -> Option<u32> {
    let pattern = format!("\"{key}\"");
    let at = json.find(&pattern)? + pattern.len();
    let rest = json[at..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}
