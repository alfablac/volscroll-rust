//! Font discovery and loading: installed system fonts, the user's custom font folders,
//! and individual font files. Variable fonts are instanced at the requested weight.

use crate::settings::{self, FontSpec};
use ab_glyph::{FontArc, FontVec, VariableFont};
use std::collections::HashMap;
use std::path::Path;

/// Tried in order when the requested family is missing.
const FALLBACKS: &[&str] =
    &["Segoe UI Variable Display", "Segoe UI Variable Text", "Segoe UI", "Inter", "Arial", "DejaVu Sans"];

pub struct FontCache {
    db: fontdb::Database,
    cache: HashMap<String, FontArc>,
}

impl Default for FontCache {
    fn default() -> Self {
        Self::new()
    }
}

impl FontCache {
    pub fn new() -> FontCache {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        // User fonts installed per-user on Windows 10 1809+.
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            db.load_fonts_dir(Path::new(&local).join("Microsoft").join("Windows").join("Fonts"));
        }
        db.load_fonts_dir(settings::fonts_dir());
        if let Some(dir) = settings::exe_dir() {
            db.load_fonts_dir(dir.join("fonts"));
        }
        FontCache { db, cache: HashMap::new() }
    }

    /// Sorted, de-duplicated family names available for selection.
    pub fn families(&self) -> Vec<String> {
        let mut v: Vec<String> = self.db.faces().filter_map(|f| f.families.first().map(|(n, _)| n.clone())).collect();
        v.sort_by_key(|a| a.to_lowercase());
        v.dedup();
        v
    }

    /// Family names contained in a font file (used after "Load font file…").
    pub fn families_in_file(path: &Path) -> Vec<String> {
        let mut db = fontdb::Database::new();
        if db.load_font_file(path).is_err() {
            return vec![];
        }
        db.faces().filter_map(|f| f.families.first().map(|(n, _)| n.clone())).collect()
    }

    /// Raw bytes and face index of an installed family (to use it in the egui windows too).
    pub fn face_bytes(&self, family: &str) -> Option<(Vec<u8>, u32)> {
        let query = fontdb::Query { families: &[fontdb::Family::Name(family)], ..Default::default() };
        let id = self.db.query(&query)?;
        if !self.db.face(id)?.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(family)) {
            return None;
        }
        self.db.with_face_data(id, |d, i| (d.to_vec(), i))
    }

    /// Like `face_bytes`, for a specific weight (e.g. "Segoe UI" 600 = Segoe UI Semibold).
    pub fn face_bytes_weight(&self, family: &str, weight: u16) -> Option<(Vec<u8>, u32)> {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: fontdb::Weight(weight),
            ..Default::default()
        };
        let id = self.db.query(&query)?;
        let face = self.db.face(id)?;
        if !face.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(family)) {
            return None;
        }
        // Avoid a variable font (egui would render it at its default weight).
        if weight >= 550 && face.weight.0 < 550 {
            return None;
        }
        self.db.with_face_data(id, |d, i| (d.to_vec(), i))
    }

    pub fn resolve(&mut self, spec: &FontSpec) -> FontArc {
        let key = format!("{}|{}|{}|{:?}", spec.family, spec.weight, spec.italic, spec.file);
        if let Some(f) = self.cache.get(&key) {
            return f.clone();
        }
        let font = self
            .load_file(spec)
            .or_else(|| self.load_family(&spec.family, spec.weight, spec.italic))
            .or_else(|| FALLBACKS.iter().find_map(|fam| self.load_family(fam, spec.weight, spec.italic)))
            .or_else(|| {
                let id = self.db.faces().next()?.id;
                self.load_face(id, spec.weight)
            })
            .expect("no usable font found on this system");
        self.cache.insert(key, font.clone());
        font
    }

    fn load_file(&self, spec: &FontSpec) -> Option<FontArc> {
        let path = spec.file.as_ref()?;
        let data = std::fs::read(path).ok()?;
        // Pick the face in a collection whose family matches, else the first one.
        let mut db = fontdb::Database::new();
        db.load_font_data(data.clone());
        let index = db
            .faces()
            .find(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(&spec.family)))
            .map(|f| f.index)
            .unwrap_or(0);
        let mut fv = FontVec::try_from_vec_and_index(data, index).ok()?;
        fv.set_variation(b"wght", spec.weight as f32);
        Some(FontArc::new(fv))
    }

    fn load_family(&self, family: &str, weight: u16, italic: bool) -> Option<FontArc> {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: fontdb::Weight(weight),
            stretch: fontdb::Stretch::Normal,
            style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
        };
        let id = self.db.query(&query)?;
        // fontdb matches loosely; make sure the family really matches.
        let face = self.db.face(id)?;
        if !face.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(family)) {
            return None;
        }
        self.load_face(id, weight)
    }

    fn load_face(&self, id: fontdb::ID, weight: u16) -> Option<FontArc> {
        self.db
            .with_face_data(id, |data, index| {
                let mut fv = FontVec::try_from_vec_and_index(data.to_vec(), index).ok()?;
                fv.set_variation(b"wght", weight as f32);
                Some(FontArc::new(fv))
            })
            .flatten()
    }
}

/// Copy a font file into the per-user custom font folder; returns the new path.
pub fn import_font_file(src: &Path) -> std::io::Result<std::path::PathBuf> {
    let dir = settings::fonts_dir();
    std::fs::create_dir_all(&dir)?;
    let dst = dir.join(src.file_name().unwrap_or_default());
    if dst != src {
        std::fs::copy(src, &dst)?;
    }
    Ok(dst)
}
