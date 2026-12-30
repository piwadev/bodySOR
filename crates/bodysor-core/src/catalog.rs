//! 6,312-item GTA VI clothing & cosmetic catalog derived from ACDevkit/Kerosene (MIT License).
//! Provides clean category mapping, search, filtering, deterministic pricing,
//! curated pre-made outfits, and Admin catalog overrides.

use std::collections::{BTreeMap, BTreeSet};

static CATALOG_BIN: &[u8] = include_bytes!("../data/catalog.bin");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gender {
    Any = 0,
    Male = 1,
    Female = 2,
}

impl Gender {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Gender::Male,
            2 => Gender::Female,
            _ => Gender::Any,
        }
    }

    pub fn matches(self, target: Gender) -> bool {
        self == Gender::Any || target == Gender::Any || self == target
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SectionKind {
    Clothing,
    Hairstyles,
    Makeup,
    FaceDetails,
    Accessories,
}

#[derive(Debug, Clone)]
pub struct CatalogCategory {
    pub index: u16,
    pub key: String,
    pub group: u8,
    pub male_label: String,
    pub female_label: String,
    pub section: SectionKind,
}

impl CatalogCategory {
    pub fn label_for(&self, g: Gender) -> &str {
        match g {
            Gender::Female => &self.female_label,
            _ => &self.male_label,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CatalogItem {
    pub id: u32,
    pub cat: u16,
    pub name: String,
    pub variant: String,
    pub description: String,
    pub gender: Gender,
    pub flags: u8,
    pub parts: u16,
    pub base_price: u32,
    pub enabled: bool,
    pub featured: bool,
    pub new_arrival: bool,
    pub popular: bool,
    pub custom_admin_item: bool,
}

impl CatalogItem {
    pub fn display_name(&self) -> String {
        if self.variant.is_empty() {
            self.name.clone()
        } else {
            format!("{} - {}", self.name, self.variant)
        }
    }
}

#[derive(Debug, Clone)]
pub struct PreMadeOutfit {
    pub id: String,
    pub name: String,
    pub description: String,
    pub gender: Gender,
    pub price: u32,
    pub items: Vec<u32>,
    pub enabled: bool,
    pub featured: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ItemOverride {
    pub name: Option<String>,
    pub description: Option<String>,
    pub price: Option<u32>,
    pub cat: Option<u16>,
    pub enabled: Option<bool>,
    pub featured: Option<bool>,
}

pub struct Catalog {
    pub categories: Vec<CatalogCategory>,
    pub items: Vec<CatalogItem>,
    pub by_id: BTreeMap<u32, usize>,
    pub premade_outfits: Vec<PreMadeOutfit>,
}

fn classify_section(cat_key: &str) -> SectionKind {
    match cat_key {
        "Hairstyles"
        | "Hair Color"
        | "Facial Hair"
        | "Facial Hair & Brow Color"
        | "Eyebrows"
        | "Chest Hair" => SectionKind::Hairstyles,
        "Makeup" | "Nails" => SectionKind::Makeup,
        "Tattoos" | "Piercings & Earrings" | "Grills" => SectionKind::FaceDetails,
        "Hats & Caps"
        | "Helmets"
        | "Masks"
        | "Glasses"
        | "Headphones & Earbuds"
        | "Necklaces & Chains"
        | "Watches"
        | "Bracelets"
        | "Rings"
        | "Gloves"
        | "Bags" => SectionKind::Accessories,
        _ => SectionKind::Clothing,
    }
}

fn read_u16(b: &[u8], pos: &mut usize) -> u16 {
    let v = u16::from_le_bytes([b[*pos], b[*pos + 1]]);
    *pos += 2;
    v
}

fn read_u32(b: &[u8], pos: &mut usize) -> u32 {
    let v = u32::from_le_bytes([b[*pos], b[*pos + 1], b[*pos + 2], b[*pos + 3]]);
    *pos += 4;
    v
}

fn read_str(b: &[u8], pos: &mut usize) -> String {
    let len = read_u16(b, pos) as usize;
    let s = String::from_utf8_lossy(&b[*pos..*pos + len]).into_owned();
    *pos += len;
    s
}

impl Catalog {
    pub fn load() -> Self {
        let b = CATALOG_BIN;
        assert!(b.len() >= 12 && &b[0..8] == b"BSORCAT1", "corrupt embedded catalog.bin");
        let mut pos = 8;

        let cat_count = read_u32(b, &mut pos) as usize;
        let mut categories = Vec::with_capacity(cat_count);
        for idx in 0..cat_count {
            let group = b[pos];
            pos += 1;
            let key = read_str(b, &mut pos);
            let male_label = read_str(b, &mut pos);
            let female_label = read_str(b, &mut pos);
            let section = classify_section(&key);
            categories.push(CatalogCategory {
                index: idx as u16,
                key,
                group,
                male_label,
                female_label,
                section,
            });
        }

        let str_count = read_u32(b, &mut pos) as usize;
        let mut strings = Vec::with_capacity(str_count);
        for _ in 0..str_count {
            strings.push(read_str(b, &mut pos));
        }

        let item_count = read_u32(b, &mut pos) as usize;
        let mut items = Vec::with_capacity(item_count);
        let mut by_id = BTreeMap::new();
        for _ in 0..item_count {
            let id = read_u32(b, &mut pos);
            let cat = read_u16(b, &mut pos);
            let name_idx = read_u16(b, &mut pos) as usize;
            let var_idx = read_u16(b, &mut pos) as usize;
            let gender = Gender::from_u8(b[pos]);
            let flags = b[pos + 1];
            pos += 2;
            let parts = read_u16(b, &mut pos);
            let price = read_u16(b, &mut pos) as u32;

            let name = strings.get(name_idx).cloned().unwrap_or_else(|| format!("Item {:08X}", id));
            let variant = strings.get(var_idx).cloned().unwrap_or_default();
            let cat_name = categories
                .get(cat as usize)
                .map(|c| c.key.as_str())
                .unwrap_or("Clothing");
            let description = if variant.is_empty() {
                format!("{cat_name} piece from the GTA VI catalog.")
            } else {
                format!("{cat_name} ({variant} finish).")
            };

            let featured = (id % 97) == 0 && flags == 0;
            let new_arrival = (id % 61) == 0 && flags == 0;
            let popular = (id % 43) == 0 && flags == 0;

            let idx = items.len();
            by_id.insert(id, idx);
            items.push(CatalogItem {
                id,
                cat,
                name,
                variant,
                description,
                gender,
                flags,
                parts,
                base_price: price,
                enabled: true,
                featured,
                new_arrival,
                popular,
                custom_admin_item: false,
            });
        }

        let premade_outfits = build_curated_outfits(&categories, &items);

        Self {
            categories,
            items,
            by_id,
            premade_outfits,
        }
    }

    pub fn get(&self, id: u32) -> Option<&CatalogItem> {
        self.by_id.get(&id).and_then(|&i| self.items.get(i))
    }

    pub fn category_of(&self, cat: u16) -> Option<&CatalogCategory> {
        self.categories.get(cat as usize)
    }

    pub fn section_of(&self, item: &CatalogItem) -> SectionKind {
        self.category_of(item.cat)
            .map(|c| c.section)
            .unwrap_or(SectionKind::Clothing)
    }

    pub fn apply_admin_override(&mut self, id: u32, ov: &ItemOverride) {
        if let Some(&idx) = self.by_id.get(&id) {
            let it = &mut self.items[idx];
            if let Some(ref n) = ov.name { it.name = n.clone(); }
            if let Some(ref d) = ov.description { it.description = d.clone(); }
            if let Some(p) = ov.price { it.base_price = p; }
            if let Some(c) = ov.cat { if (c as usize) < self.categories.len() { it.cat = c; } }
            if let Some(e) = ov.enabled { it.enabled = e; }
            if let Some(f) = ov.featured { it.featured = f; }
        }
    }

    pub fn add_custom_item(&mut self, item: CatalogItem) {
        if let Some(&idx) = self.by_id.get(&item.id) {
            self.items[idx] = item;
        } else {
            let idx = self.items.len();
            self.by_id.insert(item.id, idx);
            self.items.push(item);
        }
    }

    pub fn remove_custom_item(&mut self, id: u32) -> bool {
        if let Some(&idx) = self.by_id.get(&id) {
            if self.items[idx].custom_admin_item {
                self.items[idx].enabled = false;
                return true;
            }
        }
        false
    }

    pub fn outfit_by_id(&self, id: &str) -> Option<&PreMadeOutfit> {
        self.premade_outfits.iter().find(|o| o.id == id)
    }

    pub fn category_indices_for_section(&self, sec: SectionKind) -> Vec<u16> {
        self.categories
            .iter()
            .filter(|c| c.section == sec)
            .map(|c| c.index)
            .collect()
    }

    pub fn starter_owned_ids(&self) -> BTreeSet<u32> {
        let mut owned = BTreeSet::new();
        for g in [Gender::Male, Gender::Female] {
            for key in ["T-Shirts & Tops", "Pants", "Shoes"] {
                if let Some(cat) = self.categories.iter().find(|c| c.key == key) {
                    if let Some(it) = self
                        .items
                        .iter()
                        .find(|i| i.cat == cat.index && i.gender == g && i.flags == 0)
                    {
                        owned.insert(it.id);
                    }
                }
            }
        }
        owned
    }
}

fn pick_piece(
    cats: &[CatalogCategory],
    items: &[CatalogItem],
    cat_key: &str,
    gender: Gender,
    skip: usize,
) -> Option<u32> {
    let cat_idx = cats.iter().find(|c| c.key == cat_key)?.index;
    items
        .iter()
        .filter(|i| i.cat == cat_idx && i.gender.matches(gender) && i.flags == 0)
        .nth(skip)
        .map(|i| i.id)
}

fn build_curated_outfits(cats: &[CatalogCategory], items: &[CatalogItem]) -> Vec<PreMadeOutfit> {
    let specs: &[(&str, &str, &str, Gender, u32, &[(&str, usize)])] = &[
        (
            "vice_street_m",
            "Vice Streetwear",
            "Relaxed hoodie, street pants, sneakers and shades for Jason.",
            Gender::Male,
            680,
            &[("Hoodies", 2), ("Pants", 3), ("Shoes", 1), ("Glasses", 0)],
        ),
        (
            "vice_night_m",
            "Midnight Club",
            "Tailored jacket, crisp shirt, dark pants, dress shoes and watch.",
            Gender::Male,
            1450,
            &[("Jackets & Coats", 4), ("Shirts", 1), ("Pants", 6), ("Shoes", 5), ("Watches", 1)],
        ),
        (
            "vice_beach_m",
            "Leonida Coast",
            "Breathable tee, board shorts, low footwear and cap.",
            Gender::Male,
            390,
            &[("T-Shirts & Tops", 5), ("Shorts", 2), ("Shoes", 3), ("Hats & Caps", 1)],
        ),
        (
            "vice_tactical_m",
            "Heist Ops",
            "Jacket, tactical vest, pants, boots, gloves and mask.",
            Gender::Male,
            1890,
            &[("Jackets & Coats", 1), ("Body Armor", 0), ("Pants", 1), ("Shoes", 8), ("Gloves", 0), ("Masks", 0)],
        ),
        (
            "vice_street_f",
            "Ocean Drive Casual",
            "Cropped top, streetwear pants, sneakers and sunglasses for Lucia.",
            Gender::Female,
            640,
            &[("T-Shirts & Tops", 3), ("Pants", 2), ("Shoes", 2), ("Glasses", 1)],
        ),
        (
            "vice_night_f",
            "Crimson Velvet",
            "Statement dress, heels, chain necklace and wristwear.",
            Gender::Female,
            1620,
            &[("Dresses & Jumpsuits", 1), ("Shoes", 4), ("Necklaces & Chains", 2), ("Bracelets", 0)],
        ),
        (
            "vice_athletic_f",
            "Vice Fitness",
            "Athletic top, leggings, trainers and cap.",
            Gender::Female,
            480,
            &[("Bras & Bikini Tops", 1), ("Leggings", 0), ("Shoes", 0), ("Hats & Caps", 2)],
        ),
        (
            "vice_biker_f",
            "Highway Rebel",
            "Leather jacket, fitted pants, boots and gloves.",
            Gender::Female,
            1540,
            &[("Jackets & Coats", 3), ("Pants", 5), ("Shoes", 6), ("Gloves", 1)],
        ),
    ];

    let mut out = Vec::new();
    for &(id, name, desc, gender, price, pieces) in specs {
        let mut ids = Vec::new();
        for &(cat_key, skip) in pieces {
            if let Some(pid) = pick_piece(cats, items, cat_key, gender, skip) {
                ids.push(pid);
            }
        }
        if !ids.is_empty() {
            out.push(PreMadeOutfit {
                id: id.to_string(),
                name: name.to_string(),
                description: desc.to_string(),
                gender,
                price,
                items: ids,
                enabled: true,
                featured: price >= 1400,
            });
        }
    }
    out
}
