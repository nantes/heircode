use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Currency {
    Fragments,
    Premium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CosmeticTier {
    Common,
    Uncommon,
    Rare,
    Epic,
    Legendary,
}

impl CosmeticTier {
    pub fn fragment_cost(&self) -> u32 {
        match self {
            CosmeticTier::Common => 100,
            CosmeticTier::Uncommon => 250,
            CosmeticTier::Rare => 500,
            CosmeticTier::Epic => 1000,
            CosmeticTier::Legendary => 2500,
        }
    }

    pub fn premium_cost(&self) -> u32 {
        match self {
            CosmeticTier::Common => 10,
            CosmeticTier::Uncommon => 25,
            CosmeticTier::Rare => 50,
            CosmeticTier::Epic => 100,
            CosmeticTier::Legendary => 250,
        }
    }

    pub fn drop_rate(&self) -> f32 {
        match self {
            CosmeticTier::Common => 0.60,
            CosmeticTier::Uncommon => 0.25,
            CosmeticTier::Rare => 0.10,
            CosmeticTier::Epic => 0.04,
            CosmeticTier::Legendary => 0.01,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cosmetic {
    pub id: String,
    pub name: String,
    pub tier: CosmeticTier,
    pub shape_type: Option<String>,
    pub color_variant: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerWallet {
    pub fragments: u32,
    pub premium: u32,
}

impl PlayerWallet {
    pub fn new() -> Self {
        Self {
            fragments: 0,
            premium: 0,
        }
    }

    pub fn add_fragments(&mut self, amount: u32) {
        self.fragments = self.fragments.saturating_add(amount);
    }

    pub fn add_premium(&mut self, amount: u32) {
        self.premium = self.premium.saturating_add(amount);
    }

    pub fn spend_fragments(&mut self, amount: u32) -> bool {
        if self.fragments >= amount {
            self.fragments -= amount;
            true
        } else {
            false
        }
    }

    pub fn spend_premium(&mut self, amount: u32) -> bool {
        if self.premium >= amount {
            self.premium -= amount;
            true
        } else {
            false
        }
    }
}

impl Default for PlayerWallet {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerInventory {
    pub wallet: PlayerWallet,
    pub owned_cosmetics: Vec<String>,
    pub equipped_cosmetics: Vec<String>,
}

impl PlayerInventory {
    pub fn new() -> Self {
        Self {
            wallet: PlayerWallet::new(),
            owned_cosmetics: Vec::new(),
            equipped_cosmetics: Vec::new(),
        }
    }

    pub fn add_cosmetic(&mut self, cosmetic_id: String) {
        if !self.owned_cosmetics.contains(&cosmetic_id) {
            self.owned_cosmetics.push(cosmetic_id);
        }
    }

    pub fn has_cosmetic(&self, cosmetic_id: &str) -> bool {
        self.owned_cosmetics.contains(&cosmetic_id.to_string())
    }

    pub fn equip_cosmetic(&mut self, cosmetic_id: &str) -> bool {
        if self.has_cosmetic(cosmetic_id)
            && !self.equipped_cosmetics.contains(&cosmetic_id.to_string())
        {
            self.equipped_cosmetics.push(cosmetic_id.to_string());
            true
        } else {
            false
        }
    }

    pub fn unequip_cosmetic(&mut self, cosmetic_id: &str) {
        self.equipped_cosmetics.retain(|id| id != cosmetic_id);
    }
}

impl Default for PlayerInventory {
    fn default() -> Self {
        Self::new()
    }
}

pub fn calculate_fragment_earnings(
    kill_count: u32,
    win_bonus: bool,
    daily_bonus: u32,
    streak_days: u32,
    rank_up_bonus: u32,
) -> u32 {
    let kill_fragments = kill_count * 10;
    let win_fragments = if win_bonus { 50 } else { 0 };
    let streak_bonus = streak_days.min(5) * 5;

    kill_fragments + win_fragments + daily_bonus + streak_bonus + rank_up_bonus
}

pub fn can_afford(wallet: &PlayerWallet, currency: Currency, amount: u32) -> bool {
    match currency {
        Currency::Fragments => wallet.fragments >= amount,
        Currency::Premium => wallet.premium >= amount,
    }
}

pub fn purchase_cosmetic(
    inventory: &mut PlayerInventory,
    cosmetic: &Cosmetic,
    currency: Currency,
) -> Result<(), EconomyError> {
    if inventory.has_cosmetic(&cosmetic.id) {
        return Err(EconomyError::AlreadyOwned);
    }

    let cost = match currency {
        Currency::Fragments => cosmetic.tier.fragment_cost(),
        Currency::Premium => cosmetic.tier.premium_cost(),
    };

    let success = match currency {
        Currency::Fragments => inventory.wallet.spend_fragments(cost),
        Currency::Premium => inventory.wallet.spend_premium(cost),
    };

    if success {
        inventory.add_cosmetic(cosmetic.id.clone());
        Ok(())
    } else {
        Err(EconomyError::InsufficientFunds)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EconomyError {
    InsufficientFunds,
    AlreadyOwned,
    InvalidCosmetic,
}

pub fn roll_cosmetic_drop() -> Option<CosmeticTier> {
    let roll = rand::random::<f32>();

    if roll < CosmeticTier::Legendary.drop_rate() {
        Some(CosmeticTier::Legendary)
    } else if roll < CosmeticTier::Legendary.drop_rate() + CosmeticTier::Epic.drop_rate() {
        Some(CosmeticTier::Epic)
    } else if roll
        < CosmeticTier::Legendary.drop_rate()
            + CosmeticTier::Epic.drop_rate()
            + CosmeticTier::Rare.drop_rate()
    {
        Some(CosmeticTier::Rare)
    } else if roll
        < CosmeticTier::Legendary.drop_rate()
            + CosmeticTier::Epic.drop_rate()
            + CosmeticTier::Rare.drop_rate()
            + CosmeticTier::Uncommon.drop_rate()
    {
        Some(CosmeticTier::Uncommon)
    } else {
        Some(CosmeticTier::Common)
    }
}

pub fn get_cosmetic_by_tier(tier: CosmeticTier) -> Cosmetic {
    match tier {
        CosmeticTier::Common => Cosmetic {
            id: format!("skin_common_{}", uuid_simple()),
            name: "Basic Skin".to_string(),
            tier,
            shape_type: None,
            color_variant: None,
        },
        CosmeticTier::Uncommon => Cosmetic {
            id: format!("skin_uncommon_{}", uuid_simple()),
            name: "Enhanced Skin".to_string(),
            tier,
            shape_type: None,
            color_variant: None,
        },
        CosmeticTier::Rare => Cosmetic {
            id: format!("skin_rare_{}", uuid_simple()),
            name: "Rare Skin".to_string(),
            tier,
            shape_type: None,
            color_variant: None,
        },
        CosmeticTier::Epic => Cosmetic {
            id: format!("skin_epic_{}", uuid_simple()),
            name: "Epic Skin".to_string(),
            tier,
            shape_type: None,
            color_variant: None,
        },
        CosmeticTier::Legendary => Cosmetic {
            id: format!("skin_legendary_{}", uuid_simple()),
            name: "Legendary Skin".to_string(),
            tier,
            shape_type: None,
            color_variant: None,
        },
    }
}

fn uuid_simple() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:x}{:x}", duration.as_secs(), duration.subsec_nanos())
}

pub const COSMETIC_CATALOG: &[(&str, CosmeticTier)] = &[
    ("Neon Triangle", CosmeticTier::Common),
    ("Cyber Square", CosmeticTier::Common),
    ("Plasma Circle", CosmeticTier::Common),
    ("Shadow Triangle", CosmeticTier::Uncommon),
    ("Chrome Square", CosmeticTier::Uncommon),
    ("Glow Circle", CosmeticTier::Uncommon),
    ("Holographic Triangle", CosmeticTier::Rare),
    ("Prismatic Square", CosmeticTier::Rare),
    ("Nova Circle", CosmeticTier::Rare),
    ("Void Walker", CosmeticTier::Epic),
    ("Cosmic Dust", CosmeticTier::Epic),
    ("Astral Projection", CosmeticTier::Epic),
    ("Singularity", CosmeticTier::Legendary),
    ("Big Bang", CosmeticTier::Legendary),
    ("Multiverse", CosmeticTier::Legendary),
];

pub fn get_cosmetic_catalog() -> Vec<Cosmetic> {
    COSMETIC_CATALOG
        .iter()
        .enumerate()
        .map(|(i, (name, tier))| Cosmetic {
            id: format!("cosmetic_{}", i),
            name: name.to_string(),
            tier: *tier,
            shape_type: None,
            color_variant: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wallet_new() {
        let wallet = PlayerWallet::new();
        assert_eq!(wallet.fragments, 0);
        assert_eq!(wallet.premium, 0);
    }

    #[test]
    fn test_wallet_add_fragments() {
        let mut wallet = PlayerWallet::new();
        wallet.add_fragments(100);
        assert_eq!(wallet.fragments, 100);
        wallet.add_fragments(50);
        assert_eq!(wallet.fragments, 150);
    }

    #[test]
    fn test_wallet_spend_fragments_success() {
        let mut wallet = PlayerWallet::new();
        wallet.add_fragments(100);
        let result = wallet.spend_fragments(50);
        assert!(result);
        assert_eq!(wallet.fragments, 50);
    }

    #[test]
    fn test_wallet_spend_fragments_insufficient() {
        let mut wallet = PlayerWallet::new();
        wallet.add_fragments(30);
        let result = wallet.spend_fragments(50);
        assert!(!result);
        assert_eq!(wallet.fragments, 30);
    }

    #[test]
    fn test_inventory_new() {
        let inventory = PlayerInventory::new();
        assert_eq!(inventory.owned_cosmetics.len(), 0);
        assert_eq!(inventory.equipped_cosmetics.len(), 0);
    }

    #[test]
    fn test_inventory_add_cosmetic() {
        let mut inventory = PlayerInventory::new();
        inventory.add_cosmetic("skin_1".to_string());
        assert!(inventory.has_cosmetic("skin_1"));
        assert!(!inventory.has_cosmetic("skin_2"));
    }

    #[test]
    fn test_inventory_equip_cosmetic() {
        let mut inventory = PlayerInventory::new();
        inventory.add_cosmetic("skin_1".to_string());
        let result = inventory.equip_cosmetic("skin_1");
        assert!(result);
        assert!(inventory.equipped_cosmetics.contains(&"skin_1".to_string()));
    }

    #[test]
    fn test_inventory_equip_not_owned() {
        let mut inventory = PlayerInventory::new();
        let result = inventory.equip_cosmetic("skin_1");
        assert!(!result);
    }

    #[test]
    fn test_calculate_fragment_earnings() {
        let earnings = calculate_fragment_earnings(5, true, 25, 3, 0);
        assert_eq!(earnings, 5 * 10 + 50 + 25 + 15 + 0);
    }

    #[test]
    fn test_calculate_fragment_earnings_no_win() {
        let earnings = calculate_fragment_earnings(3, false, 0, 0, 0);
        assert_eq!(earnings, 30);
    }

    #[test]
    fn test_can_afford_fragments() {
        let wallet = PlayerWallet {
            fragments: 100,
            premium: 0,
        };
        assert!(can_afford(&wallet, Currency::Fragments, 50));
        assert!(can_afford(&wallet, Currency::Fragments, 100));
        assert!(!can_afford(&wallet, Currency::Fragments, 150));
    }

    #[test]
    fn test_can_afford_premium() {
        let wallet = PlayerWallet {
            fragments: 0,
            premium: 50,
        };
        assert!(can_afford(&wallet, Currency::Premium, 25));
        assert!(!can_afford(&wallet, Currency::Premium, 100));
    }

    #[test]
    fn test_purchase_cosmetic_success() {
        let mut inventory = PlayerInventory::new();
        inventory.wallet.add_fragments(500);

        let cosmetic = Cosmetic {
            id: "test_skin".to_string(),
            name: "Test Skin".to_string(),
            tier: CosmeticTier::Rare,
            shape_type: None,
            color_variant: None,
        };

        let result = purchase_cosmetic(&mut inventory, &cosmetic, Currency::Fragments);
        assert!(result.is_ok());
        assert!(inventory.has_cosmetic("test_skin"));
    }

    #[test]
    fn test_purchase_cosmetic_already_owned() {
        let mut inventory = PlayerInventory::new();
        inventory.add_cosmetic("test_skin".to_string());

        let cosmetic = Cosmetic {
            id: "test_skin".to_string(),
            name: "Test Skin".to_string(),
            tier: CosmeticTier::Common,
            shape_type: None,
            color_variant: None,
        };

        let result = purchase_cosmetic(&mut inventory, &cosmetic, Currency::Fragments);
        assert_eq!(result, Err(EconomyError::AlreadyOwned));
    }

    #[test]
    fn test_purchase_cosmetic_insufficient_funds() {
        let mut inventory = PlayerInventory::new();
        inventory.wallet.add_fragments(50);

        let cosmetic = Cosmetic {
            id: "test_skin".to_string(),
            name: "Test Skin".to_string(),
            tier: CosmeticTier::Rare,
            shape_type: None,
            color_variant: None,
        };

        let result = purchase_cosmetic(&mut inventory, &cosmetic, Currency::Fragments);
        assert_eq!(result, Err(EconomyError::InsufficientFunds));
    }

    #[test]
    fn test_cosmetic_tier_costs() {
        assert_eq!(CosmeticTier::Common.fragment_cost(), 100);
        assert_eq!(CosmeticTier::Rare.fragment_cost(), 500);
        assert_eq!(CosmeticTier::Legendary.fragment_cost(), 2500);
    }

    #[test]
    fn test_cosmetic_tier_drop_rates() {
        assert!(CosmeticTier::Common.drop_rate() > CosmeticTier::Legendary.drop_rate());
        assert_eq!(CosmeticTier::Common.drop_rate(), 0.60);
    }

    #[test]
    fn test_roll_cosmetic_drop() {
        for _ in 0..100 {
            let tier = roll_cosmetic_drop();
            assert!(tier.is_some());
        }
    }

    #[test]
    fn test_get_cosmetic_catalog() {
        let catalog = get_cosmetic_catalog();
        assert!(!catalog.is_empty());
        assert!(catalog.iter().any(|c| c.tier == CosmeticTier::Legendary));
        assert!(catalog.iter().any(|c| c.tier == CosmeticTier::Common));
    }

    #[test]
    fn test_streak_bonus_capped() {
        let earnings_5_days = calculate_fragment_earnings(0, false, 0, 5, 0);
        let earnings_10_days = calculate_fragment_earnings(0, false, 0, 10, 0);
        assert_eq!(earnings_5_days, 25);
        assert_eq!(earnings_10_days, 25);
    }

    #[test]
    fn test_wallet_saturation() {
        let mut wallet = PlayerWallet::new();
        wallet.add_fragments(u32::MAX);
        wallet.add_fragments(100);
        assert_eq!(wallet.fragments, u32::MAX);
    }
}

