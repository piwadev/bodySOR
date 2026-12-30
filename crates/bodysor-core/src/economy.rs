//! Authoritative purchase & ownership validation module for bodySOR.
//! Single source of truth for prices, balance checks, duplicate-purchase protection,
//! and ownership grants. Never trusts UI-supplied prices.

use crate::catalog::Catalog;
use crate::state::BodySorState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PurchaseError {
    ItemNotFound,
    ItemDisabled,
    AlreadyOwned,
    InsufficientFunds { needed: u64, balance: u64 },
    OutfitNotFound,
    OutfitDisabled,
    OutfitAlreadyOwned,
}

impl PurchaseError {
    pub fn message(&self) -> String {
        match self {
            PurchaseError::ItemNotFound => "Item does not exist in the catalog.".to_string(),
            PurchaseError::ItemDisabled => "This item is currently disabled.".to_string(),
            PurchaseError::AlreadyOwned => "Already owned in your wardrobe (not charged).".to_string(),
            PurchaseError::InsufficientFunds { needed, balance } => {
                format!("Insufficient funds: need ${needed}, balance ${balance}.")
            }
            PurchaseError::OutfitNotFound => "Outfit not found.".to_string(),
            PurchaseError::OutfitDisabled => "This outfit is currently disabled.".to_string(),
            PurchaseError::OutfitAlreadyOwned => "Outfit already owned (not charged).".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseReceipt {
    pub item_id: Option<u32>,
    pub outfit_id: Option<String>,
    pub charged: u64,
    pub remaining_balance: u64,
    pub unlocked_items: Vec<u32>,
}

/// Authoritatively purchase a single catalog item.
/// Price is always read from catalog, never supplied by the caller/UI.
pub fn purchase_item(
    state: &mut BodySorState,
    catalog: &Catalog,
    item_id: u32,
) -> Result<PurchaseReceipt, PurchaseError> {
    let item = catalog.get(item_id).ok_or(PurchaseError::ItemNotFound)?;
    if !item.enabled {
        return Err(PurchaseError::ItemDisabled);
    }
    if state.owned_items.contains(&item_id) {
        return Err(PurchaseError::AlreadyOwned);
    }

    let price = if state.settings.free_mode {
        0
    } else {
        item.base_price as u64
    };

    if state.wallet_balance < price {
        return Err(PurchaseError::InsufficientFunds {
            needed: price,
            balance: state.wallet_balance,
        });
    }

    state.wallet_balance -= price;
    state.owned_items.insert(item_id);
    if !state.acquired_order.contains(&item_id) {
        state.acquired_order.push(item_id);
    }

    Ok(PurchaseReceipt {
        item_id: Some(item_id),
        outfit_id: None,
        charged: price,
        remaining_balance: state.wallet_balance,
        unlocked_items: vec![item_id],
    })
}

/// Authoritatively purchase a pre-made outfit and unlock all its constituent items.
pub fn purchase_outfit(
    state: &mut BodySorState,
    catalog: &Catalog,
    outfit_id: &str,
) -> Result<PurchaseReceipt, PurchaseError> {
    let outfit = catalog
        .outfit_by_id(outfit_id)
        .ok_or(PurchaseError::OutfitNotFound)?;
    if !outfit.enabled {
        return Err(PurchaseError::OutfitDisabled);
    }
    if state.owned_outfits.contains(outfit_id) {
        return Err(PurchaseError::OutfitAlreadyOwned);
    }

    let price = if state.settings.free_mode {
        0
    } else {
        outfit.price as u64
    };

    if state.wallet_balance < price {
        return Err(PurchaseError::InsufficientFunds {
            needed: price,
            balance: state.wallet_balance,
        });
    }

    state.wallet_balance -= price;
    state.owned_outfits.insert(outfit_id.to_string());
    let mut newly_unlocked = Vec::new();
    for &pid in &outfit.items {
        if state.owned_items.insert(pid) {
            state.acquired_order.push(pid);
            newly_unlocked.push(pid);
        }
    }

    Ok(PurchaseReceipt {
        item_id: None,
        outfit_id: Some(outfit_id.to_string()),
        charged: price,
        remaining_balance: state.wallet_balance,
        unlocked_items: newly_unlocked,
    })
}

/// Add funds to the single-player bodySOR wallet (capped safely).
pub fn add_wallet_funds(state: &mut BodySorState, amount: u64) -> u64 {
    state.wallet_balance = state.wallet_balance.saturating_add(amount).min(999_999_999);
    state.wallet_balance
}
