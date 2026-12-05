//! The Windows-31J mapping used by XHR's Shift_JIS label.
//!
//! cp932.bin is generated from Python's standard cp932 codec: for lead bytes
//! 81–9F/E0–FC and trail bytes 40–7E/80–FC, in ascending order, append the
//! decoded scalar as little-endian u16 (zero for undefined pairs). Runtime
//! reads and writes use this mapping directly and require no system codec.

use anyhow::{anyhow, ensure, Result};
use std::{collections::HashMap, sync::LazyLock};

const WIDTH: usize = 188;
const TABLE: &[u8; 60 * WIDTH * 2] = include_bytes!("cp932.bin");

fn indexed(byte: u8, low: u8, high: u8, next_low: u8, next_high: u8) -> Option<usize> {
    match byte {
        n if (low..=high).contains(&n) => Some(usize::from(n - low)),
        n if (next_low..=next_high).contains(&n) => {
            Some(usize::from(n - next_low + high - low + 1))
        }
        _ => None,
    }
}

fn scalar(index: usize) -> u16 {
    u16::from_le_bytes([TABLE[2 * index], TABLE[2 * index + 1]])
}

pub(super) fn decode(raw: &[u8]) -> Result<(String, Vec<usize>)> {
    let mut source = String::new();
    let mut offsets = vec![0];
    let mut at = 0;
    while let Some(&byte) = raw.get(at) {
        let n = match byte {
            0..=0x80 => u32::from(byte),
            0xa1..=0xdf => u32::from(byte - 0xa1) + 0xff61,
            _ => {
                let lead = indexed(byte, 0x81, 0x9f, 0xe0, 0xfc);
                let trail = raw
                    .get(at + 1)
                    .and_then(|&byte| indexed(byte, 0x40, 0x7e, 0x80, 0xfc));
                let n = lead
                    .zip(trail)
                    .map_or(0, |(lead, trail)| scalar(lead * WIDTH + trail));
                ensure!(n != 0, "invalid Shift_JIS sequence at byte {at}");
                at += 1;
                u32::from(n)
            }
        };
        at += 1;
        let ch = char::from_u32(n).ok_or_else(|| anyhow!("invalid Shift_JIS scalar"))?;
        source.push(ch);
        offsets.resize(source.len() + 1, at);
    }
    Ok((source, offsets))
}

pub(super) fn encode(text: &str) -> Result<Vec<u8>> {
    static REVERSE: LazyLock<HashMap<char, [u8; 2]>> = LazyLock::new(|| {
        let mut map = HashMap::new();
        for (lead_index, lead) in (0x81..=0x9f).chain(0xe0..=0xfc).enumerate() {
            for (trail_index, trail) in (0x40..=0x7e).chain(0x80..=0xfc).enumerate() {
                let n = scalar(lead_index * WIDTH + trail_index);
                if n != 0 {
                    if let Some(ch) = char::from_u32(n.into()) {
                        map.entry(ch).or_insert([lead, trail]);
                    }
                }
            }
        }
        map
    });
    let mut bytes = Vec::new();
    for ch in text.chars() {
        match ch {
            '\0'..='\u{80}' => bytes.push(ch as u8),
            '\u{ff61}'..='\u{ff9f}' => bytes.push((u32::from(ch) - 0xff61) as u8 + 0xa1),
            _ => bytes.extend_from_slice(
                REVERSE
                    .get(&ch)
                    .ok_or_else(|| anyhow!("translation requires a different CSV encoding"))?,
            ),
        }
    }
    Ok(bytes)
}
