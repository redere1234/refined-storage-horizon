//! Energy stored by portable and wireless items, using Horizon's native ITEM_ENERGY capability.
use mod_api::*;

use crate::{nmonitor, red, rs2};

pub const CAPACITY: u32 = 1_000;
pub const OPEN_COST: u32 = 5;
pub const OPERATION_COST: u32 = 5;
const ENERGY_COMPONENT: &str = "refined_storage_horizon:energy";

const REGULAR_ITEMS: [&str; 4] = [
    rs2::PORTABLE_GRID,
    red::TERMINAL,
    nmonitor::WIRELESS,
    rs2::WIRELESS_MONITOR,
];
const CREATIVE_ITEMS: [&str; 4] = [
    rs2::CREATIVE_PORTABLE_GRID,
    rs2::CREATIVE_TERMINAL,
    nmonitor::CREATIVE_WIRELESS,
    rs2::CREATIVE_WIRELESS_MONITOR,
];

/// Registers the 1,000 FE item buffer. Creative variants answer with an infinite provider.
pub fn register(registrar: &mut dyn Registrar) {
    let component = ComponentId::new(ENERGY_COMPONENT)
        .expect("the refined_storage_horizon energy component id must be valid");

    for item in REGULAR_ITEMS {
        let item_component = component.clone();
        registrar.item_capability(&ITEM_ENERGY, item, move |_, place| {
            Some(Box::new(ItemComponentEnergy::new(
                place.clone(),
                item_component.clone(),
                CAPACITY,
                CAPACITY,
                CAPACITY,
            )))
        });
    }

    for item in CREATIVE_ITEMS {
        registrar.item_capability(&ITEM_ENERGY, item, |_, _| {
            Some(Box::new(InfiniteEnergyHandler))
        });
    }
}

/// Checks whether this item place can pay an energy cost without changing it.
pub fn can_drain(host: &mut dyn ServerHost, place: &ItemPlace, amount: u32) -> bool {
    let Some(energy) = place.capability(host, &ITEM_ENERGY) else {
        return false;
    };
    energy.amount(host) >= amount
}

/// Removes energy in a transaction. Returns false without a partial debit when it cannot pay.
pub fn drain(host: &mut dyn ServerHost, place: &ItemPlace, amount: u32) -> bool {
    let Some(energy) = place.capability(host, &ITEM_ENERGY) else {
        return false;
    };

    host.transaction(|transaction_host, tx| {
        if energy.amount(transaction_host) < amount {
            return Err(());
        }
        if energy.extract(transaction_host, tx, amount) == amount {
            Ok(())
        } else {
            Err(())
        }
    })
    .is_ok()
}

/// Finds the first wireless grid held by a player, preferring the hotbar.
/// The returned place is resolved again for every operation, so moving the item does not
/// leave a stale fixed inventory index in the wireless-menu state.
pub fn wireless_grid_place(host: &dyn Host, player_id: u128) -> Option<ItemPlace> {
    let player = host.player(player_id)?;
    let mut slots = player.inventory_slots(host).ok()?;
    slots.sort_by_key(|(slot, _)| if *slot < 9 { *slot } else { 100 + *slot });

    for (slot, stack) in slots {
        let raw_id = stack.item().id(host);
        let id = crate::rsnet::canon(&raw_id);
        if id == red::TERMINAL || id == rs2::CREATIVE_TERMINAL {
            return Some(ItemPlace::PlayerSlot {
                player: player_id,
                slot: slot as i32,
            });
        }
    }
    None
}

/// Returns whether a player's wireless terminal has any remaining energy.
pub fn wireless_grid_has_energy(host: &mut dyn ServerHost, player_id: u128) -> bool {
    wireless_grid_place(host, player_id).is_some_and(|place| can_drain(host, &place, 1))
}

/// Checks whether the selected wireless item can pay one complete operation.
pub fn wireless_grid_can_pay(host: &mut dyn ServerHost, player_id: u128, amount: u32) -> bool {
    wireless_grid_place(host, player_id).is_some_and(|place| can_drain(host, &place, amount))
}

/// Charges the player's wireless grid for one successful insert/extract operation.
pub fn drain_wireless_grid(host: &mut dyn ServerHost, player_id: u128, amount: u32) -> bool {
    wireless_grid_place(host, player_id).is_some_and(|place| drain(host, &place, amount))
}
