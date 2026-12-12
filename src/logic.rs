//! Small shared rules of the Refined Storage 2 port: directions and the furnace table the
//! Pattern Grid uses to pre-fill a processing pattern's output.

/// Horizontal offset of a `facing` property value.
pub fn facing_offset(facing: &str) -> Option<[i32; 3]> {
    Some(match facing {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        "up" => [0, 1, 0],
        "down" => [0, -1, 0],
        _ => return None,
    })
}

pub fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// What the smelter cooks one item into.
pub fn smelt_result(item_id: &str) -> Option<&'static str> {
    if item_id.ends_with("_log") || item_id.ends_with("_wood") || item_id.ends_with("_stem") || item_id.ends_with("_hyphae") {
        return Some("minecraft:charcoal");
    }
    Some(match item_id {
        "minecraft:raw_iron" | "minecraft:iron_ore" | "minecraft:deepslate_iron_ore" => "minecraft:iron_ingot",
        "minecraft:raw_gold" | "minecraft:gold_ore" | "minecraft:deepslate_gold_ore" | "minecraft:nether_gold_ore" => "minecraft:gold_ingot",
        "minecraft:raw_copper" | "minecraft:copper_ore" | "minecraft:deepslate_copper_ore" => "minecraft:copper_ingot",
        "minecraft:sand" | "minecraft:red_sand" => "minecraft:glass",
        "minecraft:cobblestone" => "minecraft:stone",
        "minecraft:stone" => "minecraft:smooth_stone",
        "minecraft:cobbled_deepslate" => "minecraft:deepslate",
        "minecraft:clay_ball" => "minecraft:brick",
        "minecraft:clay" => "minecraft:terracotta",
        "minecraft:netherrack" => "minecraft:nether_brick",
        "minecraft:cactus" => "minecraft:green_dye",
        "minecraft:kelp" => "minecraft:dried_kelp",
        "minecraft:wet_sponge" => "minecraft:sponge",
        "minecraft:potato" => "minecraft:baked_potato",
        "minecraft:beef" => "minecraft:cooked_beef",
        "minecraft:porkchop" => "minecraft:cooked_porkchop",
        "minecraft:chicken" => "minecraft:cooked_chicken",
        "minecraft:mutton" => "minecraft:cooked_mutton",
        "minecraft:rabbit" => "minecraft:cooked_rabbit",
        "minecraft:cod" => "minecraft:cooked_cod",
        "minecraft:salmon" => "minecraft:cooked_salmon",
        "minecraft:sea_pickle" => "minecraft:lime_dye",
        "minecraft:chorus_fruit" => "minecraft:popped_chorus_fruit",
        "minecraft:sandstone" => "minecraft:smooth_sandstone",
        "minecraft:red_sandstone" => "minecraft:smooth_red_sandstone",
        "minecraft:quartz_block" => "minecraft:smooth_quartz",
        "minecraft:stone_bricks" => "minecraft:cracked_stone_bricks",
        "minecraft:deepslate_bricks" => "minecraft:cracked_deepslate_bricks",
        "minecraft:deepslate_tiles" => "minecraft:cracked_deepslate_tiles",
        "minecraft:polished_blackstone_bricks" => "minecraft:cracked_polished_blackstone_bricks",
        "minecraft:raw_iron_block" => "minecraft:iron_block",
        "minecraft:raw_gold_block" => "minecraft:gold_block",
        "minecraft:raw_copper_block" => "minecraft:copper_block",
        "minecraft:ancient_debris" => "minecraft:netherite_scrap",
        _ => return None,
    })
}
