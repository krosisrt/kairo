//! Positions in a text, from an engine's unit to UTF-16 units (the editor's).

use super::Unit;
use std::sync::OnceLock;

/// Tables built on first use and shared by every engine of one check.
#[derive(Default)]
pub struct Converter {
    /// UTF-16 offset of each byte offset (meaningful at character boundaries).
    bytes: OnceLock<Vec<u32>>,
    /// UTF-16 offset of each code point offset.
    chars: OnceLock<Vec<u32>>,
}

impl Converter {
    pub fn to_utf16(&self, text: &str, pos: usize, unit: Unit) -> usize {
        match unit {
            Unit::Utf16 => pos,
            Unit::Bytes => {
                let t = self.bytes.get_or_init(|| byte_table(text));
                t.get(pos).copied().unwrap_or_else(|| *t.last().unwrap_or(&0)) as usize
            }
            Unit::CodePoints => {
                let t = self.chars.get_or_init(|| char_table(text));
                t.get(pos).copied().unwrap_or_else(|| *t.last().unwrap_or(&0)) as usize
            }
        }
    }
}

fn byte_table(text: &str) -> Vec<u32> {
    let mut t = vec![0u32; text.len() + 1];
    let mut u16pos = 0u32;
    for (b, ch) in text.char_indices() {
        let w = ch.len_utf8();
        for k in 0..w {
            t[b + k] = u16pos;
        }
        u16pos += ch.len_utf16() as u32;
    }
    t[text.len()] = u16pos;
    t
}

fn char_table(text: &str) -> Vec<u32> {
    let mut t = Vec::with_capacity(text.len() + 1);
    let mut u16pos = 0u32;
    for ch in text.chars() {
        t.push(u16pos);
        u16pos += ch.len_utf16() as u32;
    }
    t.push(u16pos);
    t
}

/// The character offset of a byte offset in `s` (for pattern error positions).
pub fn byte_to_char(s: &str, byte: usize) -> usize {
    s.char_indices().take_while(|(b, _)| *b < byte).count()
}
