//! Renders the tray icon: a rounded badge showing the task count.

use crate::i18n::tr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayState {
    Loading,
    Tasks(usize),
    Error(String),
}

impl TrayState {
    pub fn tooltip(&self) -> String {
        match self {
            TrayState::Loading => {
                tr("Loading Trello tasks…", "Trello-Aufgaben werden geladen…").into()
            }
            TrayState::Tasks(0) => tr("No tasks in progress", "Keine Aufgaben in Arbeit").into(),
            TrayState::Tasks(1) => {
                tr("1 Trello task in progress", "1 Trello-Aufgabe in Arbeit").into()
            }
            TrayState::Tasks(n) => format!(
                "{n} {}",
                tr("Trello tasks in progress", "Trello-Aufgaben in Arbeit")
            ),
            TrayState::Error(e) => e.clone(),
        }
    }
}

// 3x5 pixel font, one row per byte (lowest 3 bits, MSB = left column).
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '!' => [0b010, 0b010, 0b010, 0b000, 0b010],
        _ => [0b000, 0b000, 0b111, 0b000, 0b000], // '-'
    }
}

/// Returns `size`×`size` straight RGBA pixels.
pub fn render(state: &TrayState, size: u32) -> Vec<u8> {
    let (bg, fg, text): ([u8; 3], [u8; 3], String) = match state {
        TrayState::Loading => ([0x49, 0x45, 0x4f], [0xca, 0xc4, 0xd0], "-".into()),
        TrayState::Tasks(0) => ([0x49, 0x45, 0x4f], [0xca, 0xc4, 0xd0], "0".into()),
        TrayState::Tasks(n) => (
            [0xd0, 0xbc, 0xff],
            [0x38, 0x1e, 0x72],
            (*n).min(99).to_string(),
        ),
        TrayState::Error(_) => ([0xf2, 0xb8, 0xb5], [0x60, 0x14, 0x10], "!".into()),
    };

    let s = size as f32;
    let radius = s * 0.24;
    let mut px = vec![0u8; (size * size * 4) as usize];

    // Rounded square background, 4x4 supersampled for smooth corners.
    for y in 0..size {
        for x in 0..size {
            let mut cover = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let fy = y as f32 + (sy as f32 + 0.5) / 4.0;
                    let dx = (radius - fx).max(fx - (s - radius)).max(0.0);
                    let dy = (radius - fy).max(fy - (s - radius)).max(0.0);
                    if dx * dx + dy * dy <= radius * radius {
                        cover += 1;
                    }
                }
            }
            let i = ((y * size + x) * 4) as usize;
            px[i..i + 3].copy_from_slice(&bg);
            px[i + 3] = (cover * 255 / 16) as u8;
        }
    }

    // Text in a scaled pixel font, centered.
    let chars: Vec<char> = text.chars().collect();
    let units_w = chars.len() as u32 * 4 - 1;
    let scale = ((size * 7 / 10) / units_w).min((size * 6 / 10) / 5).max(1);
    let x0 = (size - units_w * scale) / 2;
    let y0 = (size - 5 * scale) / 2;
    for (ci, c) in chars.iter().enumerate() {
        for (row, bits) in glyph(*c).iter().enumerate() {
            for col in 0..3u32 {
                if bits & (0b100 >> col) == 0 {
                    continue;
                }
                let gx = x0 + (ci as u32 * 4 + col) * scale;
                let gy = y0 + row as u32 * scale;
                for y in gy..gy + scale {
                    for x in gx..gx + scale {
                        let i = ((y * size + x) * 4) as usize;
                        px[i..i + 3].copy_from_slice(&fg);
                        px[i + 3] = 255;
                    }
                }
            }
        }
    }
    px
}
