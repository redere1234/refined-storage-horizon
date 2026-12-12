//! Packing an item id into a menu's 16-bit data slots (two ASCII characters a slot).

/// The data slot where a packed item id starts, and how many slots it takes.
pub const DATA_FILTER_ID: usize = 17;
pub const FILTER_ID_SLOTS: usize = 20;

/// Packs an item id (ASCII, as resource ids are) into `FILTER_ID_SLOTS` data slots, two
/// 7-bit characters each, so the client can draw the ghost item. An id that is too long or not
/// ASCII packs as none.
pub fn pack_id(id: Option<&str>) -> Vec<i32> {
    let mut out = vec![0; FILTER_ID_SLOTS];
    let Some(id) = id else { return out };
    let bytes = id.as_bytes();
    if bytes.len() > FILTER_ID_SLOTS * 2 || !bytes.iter().all(|b| (1..128).contains(b)) {
        return out;
    }
    for (i, pair) in bytes.chunks(2).enumerate() {
        let hi = pair[0] as i32;
        let lo = pair.get(1).copied().unwrap_or(0) as i32;
        out[i] = hi << 7 | lo;
    }
    out
}

/// The id `pack_id` packed, read from the menu's data.
pub fn unpack_id(data: &[i32]) -> Option<String> {
    let mut s = String::new();
    for i in 0..FILTER_ID_SLOTS {
        let v = get(data, DATA_FILTER_ID + i);
        for c in [(v >> 7) & 0x7F, v & 0x7F] {
            if c == 0 {
                return (!s.is_empty()).then_some(s);
            }
            s.push(c as u8 as char);
        }
    }
    (!s.is_empty()).then_some(s)
}

fn get(data: &[i32], i: usize) -> i32 {
    data.get(i).copied().unwrap_or(0)
}
