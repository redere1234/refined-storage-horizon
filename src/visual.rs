//! 1.21.0: blocks whose look follows what they hold, as in Refined Storage. The server keeps
//! one number per block in its saved compound ([`VIS`]) and sends it to clients; the block
//! entity renderer draws over the block's model from it.
//!
//! - **Controlador**: red (casi sin energía, < 15 %) or orange (< 40 %) with RS's own
//!   textures; on and off are the model's own (`lit`).
//! - **Batería**: its five bars light up with the charge.
//! - **Unidad de Disco**: each disc sticks out of its slot, with RS's LED: blue normal,
//!   orange at 75 %, red when full, dark when the network is off.

use mod_api::*;

pub const VIS: &str = "vis_estado";

/// Reads the look number.
pub fn get(nbt: &Compound) -> i32 {
    match nbt.get(&VIS.into()) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

/// Saves the look number; true when it changed (the caller writes the entity back and the
/// client gets it).
pub fn set(host: &mut dyn ServerHost, pos: [i32; 3], nbt: &mut Compound, value: i32) -> bool {
    if get(nbt) == value && nbt.get(&VIS.into()).is_some() {
        return false;
    }
    nbt.insert(VIS.into(), Tag::Int(value));
    host.block_entity_sync(pos);
    true
}

/// What clients get: only the look.
pub fn update_tag(nbt: &Compound) -> Option<Compound> {
    let mut c = Compound::new();
    c.insert(VIS.into(), Tag::Int(get(nbt)));
    Some(c)
}

/// The Controller's energy look: 0 off, 1 nearly off (red), 2 nearly on (orange), 3 on.
pub fn controller_level(powered: bool, stored: u64, cap: u64) -> i32 {
    if !powered || cap == 0 {
        return 0;
    }
    let f = stored as f64 / cap as f64;
    if f < 0.15 {
        1
    } else if f < 0.40 {
        2
    } else {
        3
    }
}

/// 1.22.0: [`controller_level`] with hysteresis, so a network fed by a battery that is
/// charging and draining at the same time does not flick between colours: the look only goes
/// up once the charge is 5 points past the line it crossed going down.
pub fn controller_level_steady(prev: i32, powered: bool, stored: u64, cap: u64) -> i32 {
    let now = controller_level(powered, stored, cap);
    if now == 0 || prev <= 0 || now <= prev {
        return now;
    }
    let f = stored as f64 / cap.max(1) as f64;
    let up = |line: f64| f >= line + 0.05;
    match prev {
        1 if up(0.15) => controller_level(powered, stored, cap),
        2 if up(0.40) => 3,
        _ => prev,
    }
}

/// One Drive slot: 0 empty, 1 normal, 2 near capacity, 3 full, 4 network off.
pub fn disc_state(used: u64, cap: u64, online: bool) -> i32 {
    if cap == 0 {
        return 0;
    }
    if !online {
        return 4;
    }
    if used >= cap {
        3
    } else if used * 4 >= cap * 3 {
        2
    } else {
        1
    }
}

/// The eight slots packed 3 bits each.
pub fn pack_discs(states: &[i32]) -> i32 {
    states.iter().take(8).enumerate().fold(0, |acc, (i, s)| acc | ((s & 7) << (3 * i)))
}

fn unpack_disc(v: i32, i: usize) -> i32 {
    (v >> (3 * i)) & 7
}


/// Turns what is drawn next so that the model's north is where the block faces.
fn face_pose(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let facing = event.state.property(&host.block_states(), "facing").ok().flatten().unwrap_or("north").to_string();
    let deg = match facing.as_str() {
        "east" => -90.0,
        "south" => 180.0,
        "west" => 90.0,
        _ => 0.0,
    };
    if deg != 0.0 {
        event.draw.rotate_about([0.0, 1.0, 0.0], deg, [0.5, 0.5, 0.5]);
    }
}

pub fn draw_controller(event: &mut BlockEntitySubmitEvent<'_>) {
    let sprite = match get(&event.entity.nbt) {
        1 => "refined_storage_horizon:block/controlador_red_casi_apagado",
        2 => "refined_storage_horizon:block/controlador_red_casi_encendido",
        _ => return,
    };
    // 1.25.1: the overlay cube drew the controller's faces as tilted planes (an «X») in the
    // game; the block's own model already shows on/off, so nothing more is drawn here.
    let _ = sprite;
}


pub fn draw_drive(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let v = get(&event.entity.nbt);
    if v == 0 {
        return;
    }
    // The discs stick out of the front, but the helpers light them with the drive's own light,
    // which inside a solid block is none: they came out black. Light them with the light of
    // the block in front, as RS does.
    let facing = event.state.property(&host.block_states(), "facing").ok().flatten().unwrap_or("north").to_string();
    let off = crate::logic::facing_offset(&facing).unwrap_or([0, 0, -1]);
    let front = [event.pos[0] + off[0], event.pos[1] + off[1], event.pos[2] + off[2]];
    let own = event.draw.light();
    let lit = host
        .client_session()
        .client_level()
        .and_then(|lv| {
            let sky = lv.brightness(host, LightLayer::Sky, front)?.clamp(0, 15) as u32;
            let blk = lv.brightness(host, LightLayer::Block, front)?.clamp(0, 15) as u32;
            // The helpers read 16 x sky light in bits 0..8 and 16 x block light in bits 8..16.
            Some((sky * 16) | ((blk * 16) << 8))
        })
        .unwrap_or(0x0000_00F0 | (own & 0xFF00));
    event.draw.set_light(lit);
    event.draw.push();
    face_pose(host, event);
    let disk = "refined_storage_horizon:block/rs_disco";
    let leds = "refined_storage_horizon:block/rs_leds";
    for i in 0..8 {
        let s = unpack_disc(v, i);
        if s == 0 {
            continue;
        }
        // RS's layout: two columns (left as you look at it first), four rows from the top.
        let x0 = if i % 2 == 0 { 9.0 } else { 2.0 };
        let y0 = 12.0 - (i / 2) as f32 * 3.0;
        let (x1, y1) = (x0 + 5.0, y0 + 2.0);
        let base = |uv: [f32; 4]| Some(CubeFace::new(disk).with_uv(uv));
        event.draw.cube(
            [x0, y0, -1.0],
            [x1, y1, 0.0],
            [base([3.0, 3.0, 8.0, 4.0]), base([3.0, 2.0, 8.0, 3.0]), base([3.0, 0.0, 8.0, 2.0]), base([9.0, 0.0, 14.0, 2.0]), base([8.0, 0.0, 9.0, 2.0]), base([2.0, 0.0, 3.0, 2.0])],
            0xFFFFFF,
        );
        let u = match s {
            2 => 0.0,
            3 => 1.0,
            4 => 3.0,
            _ => 2.0,
        };
        let led = Some(CubeFace::new(leds).with_uv([u, 0.0, u + 1.0, 1.0]));
        let light = event.draw.light();
        if s != 4 {
            event.draw.set_light(0x00F0_00F0);
        }
        event.draw.cube([x0 + 1.0, y0 - 0.05, -1.05], [x0 + 2.0, y0 + 1.0, -0.1], [led, led, led, led, led, led], 0xFFFFFF);
        event.draw.set_light(light);
    }
    event.draw.pop();
    event.draw.set_light(own);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        assert_eq!(controller_level(false, 10, 10), 0);
        assert_eq!(controller_level(true, 1, 100), 1);
        assert_eq!(controller_level(true, 30, 100), 2);
        assert_eq!(controller_level(true, 90, 100), 3);
        assert_eq!(disc_state(80, 100, true), 2);
        assert_eq!(unpack_disc(pack_discs(&[1, 2, 3, 4, 0, 1, 1, 3]), 3), 4);
    }
}
