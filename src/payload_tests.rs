//! 2.6.1: the panel list payload always encodes. 2.6.0 sent the Network Monitor's whole device
//! list in one payload string; past 4096 bytes (a dozen devices with settings) the reply could
//! not be encoded, the server's handler returned the error and Horizon disconnected the player
//! («a mod's payload handler failed (refined_storage_horizon)»).

use mod_api::*;

use crate::almacen::{self, PanelEntry, PanelReply, PreviewRow, TreeRow};
use crate::nmonitor::{self, Device, Summary};

fn monitor_status(n: usize) -> String {
    let devices: Vec<Device> = (0..n)
        .map(|i| Device {
            id: "refined_storage_horizon:unidad_disco".into(),
            pos: [i as i32 * 3 - 1000, 64, -29_999_000],
            usage: 10 + i as u64,
            active: i % 3 != 0,
            insert_prio: Some(i as i32 - 50),
            extract_prio: Some(-(i as i32)),
            details: vec![
                ("rs".into(), "1".into()),
                ("fm".into(), "0".into()),
                ("dk".into(), "8".into()),
                ("st".into(), format!("{}/{}", i * 1000, 64_000_000u64)),
                ("up".into(), "refined_storage_horizon:mejora_velocidad,refined_storage_horizon:mejora_apilado".into()),
            ],
        })
        .collect();
    let mut summary = Summary { stored: 1_000, capacity: 32_000, usage: 500, devices: n as u64, ..Default::default() };
    for i in 0..nmonitor::MAX_STORAGES {
        summary.storages.push(("refined_storage_horizon:unidad_disco".into(), [i as i32, 64, 0], 5, 64_000, i % 2 == 0));
    }
    nmonitor::encode(&summary, &devices)
}

fn reply_with(status: String) -> PanelReply {
    PanelReply {
        fluids: Vec::new(),
        pos: vec![0, 64, 0],
        version: VarInt(3),
        power: true,
        items: Vec::new(),
        filter: Vec::new(),
        output: String::new(),
        status,
        prev_tag: String::new(),
        prev_state: VarInt(0),
        prev_qty: VarLong(0),
        prev_rows: Vec::new(),
        prev_tree: Vec::new(),
        status_more: Vec::new(),
    }
}

#[test]
fn monitor_list_of_a_real_network_used_to_fail_to_encode() {
    let status = monitor_status(nmonitor::MAX_DEVICES);
    assert!(status.len() > PAYLOAD_MAX_STRING_BYTES, "{}", status.len());
    // What 2.6.0 sent: refused by the codec (the error that disconnected the player).
    assert!(encode_payload(&reply_with(status.clone()), PAYLOAD_DECODE_BUDGET).is_err());
}

#[test]
fn monitor_list_fits_and_reads_back_whole() {
    for n in [0, 1, 20, 100, nmonitor::MAX_DEVICES] {
        let status = monitor_status(n);
        let mut reply = reply_with(status.clone());
        almacen::fit_reply(&mut reply);
        let body = encode_payload(&reply, PAYLOAD_DECODE_BUDGET).expect("the fitted reply encodes");
        assert!(body.len() <= almacen::REPLY_BUDGET, "{n}: {}", body.len());
        let back: PanelReply = decode_payload(&body).expect("and decodes");
        assert_eq!(almacen::reply_status(&back), status);
        let (summary, devs) = nmonitor::decode(&almacen::reply_status(&back));
        assert_eq!(devs.len(), n);
        assert_eq!(summary.devices, n as u64);
        assert_eq!(summary.storages.len(), nmonitor::MAX_STORAGES);
    }
}

#[test]
fn string_limit_matches_the_sdk() {
    assert_eq!(almacen::PAYLOAD_STRING_MAX, PAYLOAD_MAX_STRING_BYTES);
}

#[test]
fn split_text_keeps_characters_whole() {
    let s = "Monitor de red — ñandú ✓ ".repeat(500);
    let parts = almacen::split_text(&s, PAYLOAD_MAX_STRING_BYTES);
    assert!(parts.len() > 1);
    assert!(parts.iter().all(|p| p.len() <= PAYLOAD_MAX_STRING_BYTES));
    assert_eq!(parts.concat(), s);
    assert_eq!(almacen::split_text("", 4096), vec![String::new()]);
    assert_eq!(almacen::split_text("abc", 4096), vec!["abc".to_string()]);
}

#[test]
fn over_long_keys_are_blanked_in_place_and_big_lists_cut() {
    let mut reply = reply_with("ok".into());
    let huge = format!("{{id:\"minecraft:written_book\",components:{{x:\"{}\"}}}}", "a".repeat(10_000));
    reply.items = vec![
        PanelEntry { snbt: "{id:\"minecraft:stone\",count:1}".into(), count: VarLong(5), craft: false },
        PanelEntry { snbt: huge.clone(), count: VarLong(1), craft: false },
        PanelEntry { snbt: "{id:\"minecraft:dirt\",count:1}".into(), count: VarLong(7), craft: true },
    ];
    reply.filter = vec![huge.clone(), "minecraft:stone".into()];
    reply.output = huge.clone();
    reply.prev_tag = huge.clone();
    reply.prev_rows = vec![PreviewRow { snbt: huge.clone(), available: VarLong(0), craft: VarLong(1), missing: VarLong(0) }];
    reply.prev_tree = vec![TreeRow { snbt: huge.clone(), depth: VarInt(0), qty: VarLong(1), kind: VarInt(0) }];
    almacen::fit_reply(&mut reply);
    assert!(encode_payload(&reply, PAYLOAD_DECODE_BUDGET).is_ok());
    // Indexes the clicks send stay the same: the long one is blank, the third still third.
    assert_eq!(reply.items.len(), 3);
    assert!(reply.items[1].snbt.is_empty());
    assert_eq!(reply.items[2].count, VarLong(7));
    assert_eq!(reply.filter[1], "minecraft:stone");

    // A storage with more item types than one packet carries: cut from the end, never an error.
    let mut big = reply_with(monitor_status(nmonitor::MAX_DEVICES));
    big.items = (0..40_000).map(|i| PanelEntry { snbt: format!("{{id:\"minecraft:item_{i}\",count:1,components:{{\"minecraft:custom_name\":\"'{}'\"}}}}", "n".repeat(20)), count: VarLong(i), craft: false }).collect();
    almacen::fit_reply(&mut big);
    let body = encode_payload(&big, PAYLOAD_DECODE_BUDGET).expect("encodes");
    assert!(body.len() <= almacen::REPLY_BUDGET, "{}", body.len());
    assert!(!big.items.is_empty());
    assert_eq!(big.items[0].count, VarLong(0));
}
