//! In-app Admin & Management panel for single-player bodySOR.
//! Guarded behind an explicit unlock and logs every administrative action.

use crate::catalog::{Catalog, CatalogItem, Gender, ItemOverride, PreMadeOutfit};
use crate::state::{AdminLogEntry, BodySorState, CharacterId, SliderLimits};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminError {
    Locked,
    ItemNotFound,
    InvalidInput(&'static str),
}

fn log_action(state: &mut BodySorState, ts: u64, action: &str, target: String, detail: String) {
    state.admin.next_log_seq += 1;
    let seq = state.admin.next_log_seq;
    state.admin.action_log.push(AdminLogEntry {
        seq,
        timestamp: ts,
        action: action.to_string(),
        target,
        detail,
    });
    if state.admin.action_log.len() > 250 {
        let excess = state.admin.action_log.len() - 250;
        state.admin.action_log.drain(0..excess);
    }
}

pub fn unlock_with_pin(state: &mut BodySorState, entered: &str, ts: u64) -> Result<(), AdminError> {
    if let Some(ref pin) = state.admin.pin {
        if entered.trim() != pin.as_str() {
            log_action(state, ts, "ADMIN_UNLOCK_DENIED", "panel".into(), "Incorrect PIN entered".into());
            return Err(AdminError::InvalidInput("Incorrect PIN"));
        }
    }
    unlock(state, ts);
    Ok(())
}

pub fn set_pin(state: &mut BodySorState, new_pin: &str, ts: u64) -> Result<(), AdminError> {
    require_unlocked(state)?;
    let trimmed = new_pin.trim();
    if trimmed.is_empty() {
        state.admin.pin = None;
        log_action(state, ts, "ADMIN_PIN_CLEARED", "panel".into(), "Cleared local admin PIN (toggle mode)".into());
    } else if trimmed.len() < 4 || trimmed.len() > 16 {
        return Err(AdminError::InvalidInput("PIN must be 4-16 characters"));
    } else {
        state.admin.pin = Some(trimmed.to_string());
        log_action(state, ts, "ADMIN_PIN_SET", "panel".into(), "Updated local admin PIN".into());
    }
    Ok(())
}

pub fn unlock(state: &mut BodySorState, ts: u64) {
    if !state.admin.unlocked {
        state.admin.unlocked = true;
        log_action(state, ts, "ADMIN_UNLOCK", "panel".into(), "Admin panel unlocked for session".into());
    }
}

pub fn lock(state: &mut BodySorState, ts: u64) {
    if state.admin.unlocked {
        state.admin.unlocked = false;
        log_action(state, ts, "ADMIN_LOCK", "panel".into(), "Admin panel locked".into());
    }
}

fn require_unlocked(state: &BodySorState) -> Result<(), AdminError> {
    if state.admin.unlocked {
        Ok(())
    } else {
        Err(AdminError::Locked)
    }
}

pub fn edit_item(
    state: &mut BodySorState,
    catalog: &mut Catalog,
    item_id: u32,
    ov: ItemOverride,
    ts: u64,
) -> Result<(), AdminError> {
    require_unlocked(state)?;
    if catalog.get(item_id).is_none() {
        return Err(AdminError::ItemNotFound);
    }
    catalog.apply_admin_override(item_id, &ov);
    let entry = state.admin.item_overrides.entry(item_id).or_default();
    if ov.name.is_some() { entry.name = ov.name.clone(); }
    if ov.description.is_some() { entry.description = ov.description.clone(); }
    if ov.price.is_some() { entry.price = ov.price; }
    if ov.cat.is_some() { entry.cat = ov.cat; }
    if ov.enabled.is_some() { entry.enabled = ov.enabled; }
    if ov.featured.is_some() { entry.featured = ov.featured; }
    log_action(
        state,
        ts,
        "EDIT_ITEM",
        format!("0x{item_id:08X}"),
        format!("Updated price={:?} enabled={:?} featured={:?}", ov.price, ov.enabled, ov.featured),
    );
    Ok(())
}

pub fn add_custom_item(
    state: &mut BodySorState,
    catalog: &mut Catalog,
    id: u32,
    name: String,
    description: String,
    cat: u16,
    price: u32,
    gender: Gender,
    ts: u64,
) -> Result<(), AdminError> {
    require_unlocked(state)?;
    if name.trim().is_empty() {
        return Err(AdminError::InvalidInput("Item name cannot be empty"));
    }
    let item = CatalogItem {
        id,
        cat,
        name: name.clone(),
        variant: String::new(),
        description,
        gender,
        flags: 0,
        parts: cat,
        base_price: price,
        enabled: true,
        featured: true,
        new_arrival: true,
        popular: false,
        custom_admin_item: true,
    };
    catalog.add_custom_item(item);
    log_action(state, ts, "ADD_ITEM", format!("0x{id:08X}"), format!("Added '{name}' (${price})"));
    Ok(())
}

pub fn create_premade_outfit(
    state: &mut BodySorState,
    catalog: &mut Catalog,
    outfit: PreMadeOutfit,
    ts: u64,
) -> Result<(), AdminError> {
    require_unlocked(state)?;
    if outfit.name.trim().is_empty() || outfit.items.is_empty() {
        return Err(AdminError::InvalidInput("Outfit requires a name and at least one item"));
    }
    let id = outfit.id.clone();
    let name = outfit.name.clone();
    catalog.premade_outfits.push(outfit.clone());
    state.admin.custom_outfits.push(outfit);
    log_action(state, ts, "CREATE_OUTFIT", id, format!("Created pre-made outfit '{name}'"));
    Ok(())
}

pub fn set_slider_limits(state: &mut BodySorState, limits: SliderLimits, ts: u64) -> Result<(), AdminError> {
    require_unlocked(state)?;
    if limits.body_min_pct >= limits.body_max_pct || limits.face_min_pct >= limits.face_max_pct {
        return Err(AdminError::InvalidInput("Min limit must be less than max limit"));
    }
    state.admin.slider_limits = limits.clone();
    log_action(
        state,
        ts,
        "SET_SLIDER_LIMITS",
        "sliders".into(),
        format!("body=[{}, {}] height_max={}", limits.body_min_pct, limits.body_max_pct, limits.height_max_pct),
    );
    Ok(())
}

pub fn grant_item(state: &mut BodySorState, item_id: u32, ts: u64) -> Result<(), AdminError> {
    require_unlocked(state)?;
    state.owned_items.insert(item_id);
    if !state.acquired_order.contains(&item_id) {
        state.acquired_order.push(item_id);
    }
    log_action(state, ts, "GRANT_ITEM", format!("0x{item_id:08X}"), "Granted item to wardrobe".into());
    Ok(())
}

pub fn revoke_item(state: &mut BodySorState, item_id: u32, ts: u64) -> Result<(), AdminError> {
    require_unlocked(state)?;
    state.owned_items.remove(&item_id);
    state.acquired_order.retain(|&x| x != item_id);
    for prof in state.profiles.values_mut() {
        prof.equipped.retain(|_, &mut v| v != item_id);
        prof.layered_items.remove(&item_id);
    }
    log_action(state, ts, "REVOKE_ITEM", format!("0x{item_id:08X}"), "Removed item from wardrobe".into());
    Ok(())
}

pub fn grant_outfit(state: &mut BodySorState, catalog: &Catalog, outfit_id: &str, ts: u64) -> Result<(), AdminError> {
    require_unlocked(state)?;
    let outfit = catalog.outfit_by_id(outfit_id).ok_or(AdminError::ItemNotFound)?;
    state.owned_outfits.insert(outfit_id.to_string());
    for &pid in &outfit.items {
        state.owned_items.insert(pid);
        if !state.acquired_order.contains(&pid) {
            state.acquired_order.push(pid);
        }
    }
    log_action(state, ts, "GRANT_OUTFIT", outfit_id.to_string(), "Granted pre-made outfit".into());
    Ok(())
}

pub fn reset_character(state: &mut BodySorState, who: &CharacterId, ts: u64) -> Result<(), AdminError> {
    require_unlocked(state)?;
    let prof = state.profile_mut(who);
    prof.equipped.clear();
    prof.layered_items.clear();
    prof.body_sliders.clear();
    prof.face_sliders.clear();
    prof.fit_sliders.clear();
    prof.height_pct = 100.0;
    log_action(state, ts, "RESET_CHARACTER", who.key(), "Reset appearance & sliders".into());
    Ok(())
}
