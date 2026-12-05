use super::super::DisplayMode;
use std::fs;
use std::path::Path;

pub(in crate::platform) fn native_display_mode() -> Option<DisplayMode> {
    connected_mode(Path::new("/sys/class/drm"))
}

fn connected_mode(drm: &Path) -> Option<DisplayMode> {
    fs::read_dir(drm)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|connector| {
            fs::read_to_string(connector.join("status"))
                .is_ok_and(|status| status.trim() == "connected")
        })
        .filter_map(|connector| preferred_mode(&fs::read(connector.join("edid")).ok()?))
        .max_by_key(|mode| mode.preference())
}

fn preferred_mode(bytes: &[u8]) -> Option<DisplayMode> {
    let base = bytes.get(..128)?;
    if !base.starts_with(&[0, 255, 255, 255, 255, 255, 255, 0])
        || base.iter().copied().fold(0u8, u8::wrapping_add) != 0
    {
        return None;
    }
    // EDID's base block places the preferred detailed timing first. Zero
    // pixel clock identifies a descriptor such as the display name.
    let timing = base[54..126]
        .as_chunks::<18>()
        .0
        .iter()
        .find(|timing| timing[0] != 0 || timing[1] != 0)?;
    let clock = u32::from(u16::from_le_bytes([timing[0], timing[1]])) * 10_000;
    let width = u32::from(timing[2]) | (u32::from(timing[4] & 0xf0) << 4);
    let hblank = u32::from(timing[3]) | (u32::from(timing[4] & 0x0f) << 8);
    let height = u32::from(timing[5]) | (u32::from(timing[7] & 0xf0) << 4);
    let vblank = u32::from(timing[6]) | (u32::from(timing[7] & 0x0f) << 8);
    let interlaced = timing[17] & 0x80 != 0;
    if width == 0 || height == 0 {
        return None;
    }
    let total = (width + hblank) * (height + vblank);
    let refresh = (clock + total / 2) / total;
    (refresh > 0).then_some(DisplayMode {
        size: (width, if interlaced { 2 * height } else { height }),
        refresh,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_preferred_timing_and_rejects_invalid_edid() {
        let mut edid = [0u8; 128];
        edid[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        // Preferred timing from a connected display, with identification
        // fields left out of the synthetic base block.
        edid[54..72].copy_from_slice(&[
            0x56, 0x5e, 0x00, 0xa0, 0xa0, 0xa0, 0x29, 0x50, 0x30, 0x20, 0x35, 0x00, 0x56, 0x50,
            0x21, 0x00, 0x00, 0x1a,
        ]);
        edid[127] = 0u8.wrapping_sub(edid.iter().copied().fold(0u8, u8::wrapping_add));
        assert_eq!(
            preferred_mode(&edid),
            Some(DisplayMode {
                size: (2560, 1440),
                refresh: 60
            })
        );
        assert_eq!(preferred_mode(&edid[..100]), None);
        edid[56] ^= 1;
        assert_eq!(preferred_mode(&edid), None);
    }
}
