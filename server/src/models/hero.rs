use serde::{Deserialize, Serialize};

/// Equipment positions on a Hero: 1-10 native gear and treasures, 11 the
/// wedding ring. Matches the `equip_item_slot_index_1..=11` columns.
pub const EQUIP_PARTS: i32 = 11;

/// Hero info matching the client's HeroInfo class
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct HeroInfo {
    pub hero_id: i64,
    pub hero_index: i32,
    pub star: i32,
    pub level: i32,
    pub exp: i32,
    #[serde(rename="Transcended", alias="Transcend")]
    pub transcend: i32,
    pub awakened: i32,
    pub skill_level_1: i32,
    pub skill_level_2: i32,
    pub skill_level_3: i32,
    pub skill_level_4: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unique_weapon_id: Option<i64>,
    pub is_bookmarked: bool,
    #[serde(rename = "ClosenessPoint", alias = "Closeness")]
    pub closeness: i32,
    pub transcend_skill_point: i32,
    #[serde(flatten, default)]
    pub details: std::collections::BTreeMap<String, serde_json::Value>,
    
    // Equipment slots (1-11, 0 means empty; 11 is the wedding ring)
    // Slot 1: Weapon, Slot 2: Armor, Slot 3: Secondary, Slot 4: Accessory, Slot 5: Orb
    // Slots 6-10: Extended slots
    #[serde(default)]
    pub equip_item_slot_index_1: i32,
    #[serde(default)]
    pub equip_item_slot_index_2: i32,
    #[serde(default)]
    pub equip_item_slot_index_3: i32,
    #[serde(default)]
    pub equip_item_slot_index_4: i32,
    #[serde(default)]
    pub equip_item_slot_index_5: i32,
    #[serde(default)]
    pub equip_item_slot_index_6: i32,
    #[serde(default)]
    pub equip_item_slot_index_7: i32,
    #[serde(default)]
    pub equip_item_slot_index_8: i32,
    #[serde(default)]
    pub equip_item_slot_index_9: i32,
    #[serde(default)]
    pub equip_item_slot_index_10: i32,
    /// Slot 11: wedding ring (Hero Info 3A); 0 when empty.
    #[serde(default)]
    pub equip_item_slot_index_11: i32,
}

impl HeroInfo {
    /// Create a new hero with starting values
    pub fn new(hero_id: i64, hero_index: i32, star: i32) -> Self {
        Self {
            hero_id,
            hero_index,
            star,
            level: 1,
            exp: 0,
            transcend: 0,
            awakened: 0,
            skill_level_1: 1,
            skill_level_2: 1,
            skill_level_3: 1,
            skill_level_4: 1,
            unique_weapon_id: None,
            is_bookmarked: false,
            closeness: 0,
            transcend_skill_point: 0,
            details: Default::default(),
            equip_item_slot_index_1: 0,
            equip_item_slot_index_2: 0,
            equip_item_slot_index_3: 0,
            equip_item_slot_index_4: 0,
            equip_item_slot_index_5: 0,
            equip_item_slot_index_6: 0,
            equip_item_slot_index_7: 0,
            equip_item_slot_index_8: 0,
            equip_item_slot_index_9: 0,
            equip_item_slot_index_10: 0,
            equip_item_slot_index_11: 0,
        }
    }
}
