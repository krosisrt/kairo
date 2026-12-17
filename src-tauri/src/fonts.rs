//! The installed font families, for Settings › Appearance › Fonts (theme-kit T7): WebKit has no
//! font-listing API, so the picker asks here. The same scan as Skein's (`appearance.rs`).

use serde::Serialize;
use std::sync::OnceLock;

/// theme-kit's `InstalledFont`.
#[derive(Clone, Serialize)]
pub struct InstalledFont {
    family: String,
    monospace: bool,
}

/// Read once, off the main thread; a family is monospace when any of its faces is.
#[tauri::command]
pub async fn fonts_list() -> Result<Vec<InstalledFont>, String> {
    static FONTS: OnceLock<Vec<InstalledFont>> = OnceLock::new();
    if let Some(f) = FONTS.get() {
        return Ok(f.clone());
    }
    let list = tauri::async_runtime::spawn_blocking(scan).await.map_err(|e| e.to_string())?;
    Ok(FONTS.get_or_init(|| list).clone())
}

fn scan() -> Vec<InstalledFont> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    families(&db)
}

fn families(db: &fontdb::Database) -> Vec<InstalledFont> {
    let mut by_name: std::collections::BTreeMap<String, InstalledFont> = Default::default();
    for face in db.faces() {
        // The English name when there is one, else the first.
        let name = face
            .families
            .iter()
            .find(|(_, lang)| *lang == fontdb::Language::English_UnitedStates)
            .or(face.families.first())
            .map(|(n, _)| n.trim().to_string());
        // A leading dot marks the system's private faces (".SF NS"): not for choosing.
        let Some(family) = name.filter(|n| !n.is_empty() && !n.starts_with('.')) else { continue };
        let e = by_name.entry(family.to_lowercase()).or_insert(InstalledFont { family, monospace: false });
        // Only parsed for a monospaced face not yet known good: most faces skip it.
        if face.monospaced && !e.monospace {
            e.monospace = db.with_face_data(face.id, draws_code).unwrap_or(false);
        }
    }
    by_name.into_values().collect()
}

/// A face fit for code: outlines (not bitmap-only, such as macOS's "GB18030 Bitmap") for the
/// letters, digits and brackets code is made of.
fn draws_code(data: &[u8], index: u32) -> bool {
    struct Nothing;
    impl ttf_parser::OutlineBuilder for Nothing {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }
    let Ok(face) = ttf_parser::Face::parse(data, index) else { return false };
    "aM0{".chars().all(|c| {
        face.glyph_index(c)
            .is_some_and(|g| face.outline_glyph(g, &mut Nothing).is_some())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_fonts_is_an_empty_list() {
        assert!(families(&fontdb::Database::new()).is_empty());
    }

    #[test]
    fn bytes_that_are_no_font_draw_no_code() {
        assert!(!draws_code(b"not a font", 0));
    }
}
