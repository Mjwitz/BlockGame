use std::collections::HashMap;

use crate::crafting::{CraftingGrid, DisplayRecipe, RecipeCategory};
use crate::item::{Inventory, ItemId, ItemRegistry, ItemSlot};
use crate::world::CookingPotState;

/// Station context in which the Recipe Browser and Crafting Assist operate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeBrowserStation {
    /// Non-crafting/non-assist screens (Chest, Backpack, Furnace, Storage Terminal, Power machines).
    None,
    /// Player inventory 2x2 crafting grid.
    Crafting2x2,
    /// Placed Crafting Table 3x3 grid.
    Crafting3x3,
    /// Placed Cooking Pot (4 ingredient slots).
    CookingPot,
}

/// Read-only view of the active station's input state for evaluation and smart variant selection.
#[derive(Debug, Clone, Copy)]
pub enum StationTargetRef<'a> {
    None,
    CraftingGrid(&'a CraftingGrid),
    CookingPot(&'a CookingPotState),
}

/// Availability state of the Crafting Assist button for a given recipe and station context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftingAssistAvailability {
    /// Button is hidden (Smelting, WorldGen, or non-crafting screen).
    Hidden,
    /// Recipe belongs to a different station than the currently open one.
    WrongStation(&'static str),
    /// Station matches, but required ingredients cannot be supplied (or target stacks are full).
    MissingIngredients,
    /// Ready to transfer `1` set (click) or up to `max_sets` complete sets (Shift+Click).
    Ready { max_sets: u16 },
}

impl CraftingAssistAvailability {
    #[inline]
    pub const fn is_visible(self) -> bool {
        !matches!(self, Self::Hidden)
    }

    #[inline]
    pub const fn is_ready(self) -> bool {
        matches!(self, Self::Ready { .. })
    }
}

/// Evaluation result combining button availability with per-slot missing-ingredient flags (indexed 0..9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CraftingAssistEvaluation {
    pub availability: CraftingAssistAvailability,
    pub missing_slots: [bool; 9],
}

/// Failure modes returned by Crafting Assist ingredient transfers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    Hidden,
    WrongStation(&'static str),
    MissingIngredients,
    InventoryFull,
}

impl TransferError {
    pub const fn user_message(self) -> &'static str {
        match self {
            Self::Hidden => "Crafting Assist unavailable on this screen.",
            Self::WrongStation(msg) => msg,
            Self::MissingIngredients => "Missing required ingredients.",
            Self::InventoryFull => "Inventory full: free a slot to clear grid.",
        }
    }
}

/// Successful transfer summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferOutcome {
    pub sets_transferred: u16,
    pub replaced_existing: bool,
}

/// Single entry in the Recipe Browser's recipe inspection history stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeModalEntry {
    pub target_item: ItemId,
    pub is_usage_mode: bool,
    pub recipe_index: usize,
}

/// Headless navigation and transient status state for the Recipe Browser popup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecipeModalState {
    pub current: Option<RecipeModalEntry>,
    pub history: Vec<RecipeModalEntry>,
    pub status_message: Option<String>,
}

impl RecipeModalState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.current.is_some()
    }

    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    /// Opens a top-level item inspection, clearing any previous drill-down history.
    pub fn open_root(&mut self, target_item: ItemId, is_usage_mode: bool, recipe_index: usize) {
        self.history.clear();
        self.status_message = None;
        self.current = Some(RecipeModalEntry {
            target_item,
            is_usage_mode,
            recipe_index,
        });
    }

    /// Navigates into a sub-ingredient or output item while pushing the current entry onto history.
    pub fn push_drilldown(
        &mut self,
        target_item: ItemId,
        is_usage_mode: bool,
        recipe_index: usize,
    ) {
        if let Some(prev) = self.current {
            self.history.push(prev);
        }
        self.status_message = None;
        self.current = Some(RecipeModalEntry {
            target_item,
            is_usage_mode,
            recipe_index,
        });
    }

    /// Steps back one entry in drill-down history. Returns `true` if history was non-empty.
    pub fn go_back(&mut self) -> bool {
        if let Some(prev) = self.history.pop() {
            self.status_message = None;
            self.current = Some(prev);
            true
        } else {
            false
        }
    }

    pub fn cycle_prev(&mut self, total_recipes: usize) {
        if total_recipes > 1 {
            if let Some(cur) = &mut self.current {
                cur.recipe_index = (cur.recipe_index + total_recipes - 1) % total_recipes;
            }
            self.status_message = None;
        }
    }

    pub fn cycle_next(&mut self, total_recipes: usize) {
        if total_recipes > 1 {
            if let Some(cur) = &mut self.current {
                cur.recipe_index = (cur.recipe_index + 1) % total_recipes;
            }
            self.status_message = None;
        }
    }

    pub fn close(&mut self) {
        self.current = None;
        self.history.clear();
        self.status_message = None;
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some(msg.into());
    }

    pub fn clear_status(&mut self) {
        self.status_message = None;
    }
}

/// Checks station compatibility between an open UI station and a display recipe category.
fn check_station_compatibility(
    station: RecipeBrowserStation,
    category: RecipeCategory,
) -> Result<(), CraftingAssistAvailability> {
    match (station, category) {
        (RecipeBrowserStation::None, _)
        | (_, RecipeCategory::Smelting | RecipeCategory::WorldGen) => {
            Err(CraftingAssistAvailability::Hidden)
        }
        (RecipeBrowserStation::Crafting2x2, RecipeCategory::Crafting2x2)
        | (
            RecipeBrowserStation::Crafting3x3,
            RecipeCategory::Crafting2x2 | RecipeCategory::Crafting3x3,
        )
        | (RecipeBrowserStation::CookingPot, RecipeCategory::CookingPot) => Ok(()),
        (RecipeBrowserStation::Crafting2x2, RecipeCategory::Crafting3x3) => {
            Err(CraftingAssistAvailability::WrongStation(
                "Needs Crafting Table",
            ))
        }
        (
            RecipeBrowserStation::Crafting2x2 | RecipeBrowserStation::Crafting3x3,
            RecipeCategory::CookingPot,
        ) => Err(CraftingAssistAvailability::WrongStation(
            "Needs Cooking Pot",
        )),
        (RecipeBrowserStation::CookingPot, RecipeCategory::Crafting3x3) => {
            Err(CraftingAssistAvailability::WrongStation(
                "Needs Crafting Table",
            ))
        }
        (RecipeBrowserStation::CookingPot, RecipeCategory::Crafting2x2) => {
            Err(CraftingAssistAvailability::WrongStation(
                "Needs Crafting Grid",
            ))
        }
    }
}

fn is_same_recipe_crafting_grid(recipe: &DisplayRecipe, grid: &CraftingGrid) -> bool {
    if grid.is_empty() {
        return false;
    }
    for gy in 0..3 {
        for gx in 0..3 {
            let idx = gy * 3 + gx;
            let expected = recipe.inputs[idx];
            if gx >= grid.width || gy >= grid.height {
                if expected.is_some() {
                    return false;
                }
                continue;
            }
            let actual = grid.get(gx, gy);
            match expected {
                Some(req_id) => {
                    if actual.is_empty() || actual.item_id != req_id {
                        return false;
                    }
                }
                None => {
                    if !actual.is_empty() {
                        return false;
                    }
                }
            }
        }
    }
    true
}

/// Extracts `(display_slot_idx, ItemId)` pairs for a Cooking Pot display recipe.
fn cooking_pot_display_requirements(recipe: &DisplayRecipe) -> Vec<(usize, ItemId)> {
    let mut out = Vec::with_capacity(4);
    for &idx in &DisplayRecipe::TOP_LEFT_2X2 {
        if let Some(id) = recipe.inputs[idx] {
            out.push((idx, id));
        }
    }
    if out.is_empty() {
        for (idx, item) in recipe.inputs.iter().enumerate() {
            if let Some(id) = *item {
                out.push((idx, id));
                if out.len() >= 4 {
                    break;
                }
            }
        }
    }
    out
}

/// Matches an open Cooking Pot's non-empty ingredient slots 1:1 to `reqs`, returning the target
/// pot slot index `0..4` for each requirement if the pot already holds the exact same recipe.
fn match_same_recipe_cooking_pot(
    reqs: &[(usize, ItemId)],
    pot_ingredients: &[ItemSlot; 4],
) -> Option<Vec<usize>> {
    let non_empty_count = pot_ingredients.iter().filter(|s| !s.is_empty()).count();
    if non_empty_count == 0 || non_empty_count != reqs.len() {
        return None;
    }
    let mut used = [false; 4];
    let mut assigned = Vec::with_capacity(reqs.len());
    for &(_, req_id) in reqs {
        let found = pot_ingredients
            .iter()
            .enumerate()
            .position(|(slot_idx, slot)| {
                !used[slot_idx] && !slot.is_empty() && slot.item_id == req_id
            })?;
        used[found] = true;
        assigned.push(found);
    }
    Some(assigned)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SlotMatchKey {
    item_id: ItemId,
    durability: u16,
    enhancement: Option<crate::item::Enhancement>,
}

impl SlotMatchKey {
    fn from_slot(slot: &ItemSlot) -> Self {
        Self {
            item_id: slot.item_id,
            durability: slot.durability,
            enhancement: slot.enhancement,
        }
    }
}

fn add_slot_counts_by_id(slots: &[ItemSlot], map: &mut HashMap<ItemId, u32>) {
    for slot in slots {
        if !slot.is_empty() {
            *map.entry(slot.item_id).or_insert(0) += slot.count as u32;
        }
    }
}

fn evaluate_crafting_grid_assist(
    recipe: &DisplayRecipe,
    grid: &CraftingGrid,
    inventory: &Inventory,
    registry: &ItemRegistry,
) -> CraftingAssistEvaluation {
    let mut missing_slots = [false; 9];

    // Guard against grid dimension mismatch.
    for (idx, item) in recipe.inputs.iter().enumerate() {
        if item.is_some() {
            let gx = idx % 3;
            let gy = idx / 3;
            if gx >= grid.width || gy >= grid.height {
                return CraftingAssistEvaluation {
                    availability: CraftingAssistAvailability::WrongStation(
                        "Needs Crafting Table",
                    ),
                    missing_slots,
                };
            }
        }
    }

    let same_recipe = is_same_recipe_crafting_grid(recipe, grid);

    if same_recipe {
        let mut inv_pool: HashMap<SlotMatchKey, u32> = HashMap::new();
        for slot in &inventory.slots {
            if !slot.is_empty() {
                *inv_pool.entry(SlotMatchKey::from_slot(slot)).or_insert(0) += slot.count as u32;
            }
        }
        let orig_pool = inv_pool.clone();

        let mut needed_per_key: HashMap<SlotMatchKey, u32> = HashMap::new();
        let mut headroom_cap = u16::MAX;
        let mut any_req = false;

        for (idx, item) in recipe.inputs.iter().enumerate() {
            let Some(req_id) = *item else {
                continue;
            };
            any_req = true;
            let gx = idx % 3;
            let gy = idx / 3;
            let existing = grid.get(gx, gy);
            let max_stack = registry.max_stack_size(req_id);
            let slot_headroom = max_stack.saturating_sub(existing.count);
            headroom_cap = headroom_cap.min(slot_headroom);

            let key = SlotMatchKey::from_slot(&existing);
            *needed_per_key.entry(key).or_insert(0) += 1;

            if slot_headroom == 0 {
                continue;
            }

            let avail = inv_pool.get_mut(&key);
            match avail {
                Some(count) if *count > 0 => {
                    *count -= 1;
                }
                _ => {
                    missing_slots[idx] = true;
                }
            }
        }

        if !any_req || missing_slots.iter().any(|&m| m) || headroom_cap == 0 {
            return CraftingAssistEvaluation {
                availability: CraftingAssistAvailability::MissingIngredients,
                missing_slots,
            };
        }

        let mut supply_cap = u16::MAX;
        for (key, needed) in needed_per_key {
            let total = orig_pool.get(&key).copied().unwrap_or(0);
            let sets = (total / needed).min(u16::MAX as u32) as u16;
            supply_cap = supply_cap.min(sets);
        }

        let max_sets = headroom_cap.min(supply_cap);
        let availability = if max_sets == 0 {
            CraftingAssistAvailability::MissingIngredients
        } else {
            CraftingAssistAvailability::Ready { max_sets }
        };
        CraftingAssistEvaluation {
            availability,
            missing_slots,
        }
    } else {
        let mut pool: HashMap<ItemId, u32> = HashMap::new();
        add_slot_counts_by_id(&inventory.slots, &mut pool);
        add_slot_counts_by_id(&grid.slots, &mut pool);
        let orig_pool = pool.clone();

        let mut needed_per_id: HashMap<ItemId, u32> = HashMap::new();
        let mut stack_cap = u16::MAX;
        let mut any_req = false;

        for (idx, item) in recipe.inputs.iter().enumerate() {
            let Some(req_id) = *item else {
                continue;
            };
            any_req = true;
            *needed_per_id.entry(req_id).or_insert(0) += 1;
            stack_cap = stack_cap.min(registry.max_stack_size(req_id));

            match pool.get_mut(&req_id) {
                Some(count) if *count > 0 => {
                    *count -= 1;
                }
                _ => {
                    missing_slots[idx] = true;
                }
            }
        }

        if !any_req || missing_slots.iter().any(|&m| m) || stack_cap == 0 {
            return CraftingAssistEvaluation {
                availability: CraftingAssistAvailability::MissingIngredients,
                missing_slots,
            };
        }

        let mut supply_cap = u16::MAX;
        for (req_id, needed) in needed_per_id {
            let total = orig_pool.get(&req_id).copied().unwrap_or(0);
            let sets = (total / needed).min(u16::MAX as u32) as u16;
            supply_cap = supply_cap.min(sets);
        }

        let max_sets = stack_cap.min(supply_cap);
        let availability = if max_sets == 0 {
            CraftingAssistAvailability::MissingIngredients
        } else {
            CraftingAssistAvailability::Ready { max_sets }
        };
        CraftingAssistEvaluation {
            availability,
            missing_slots,
        }
    }
}

fn evaluate_cooking_pot_assist(
    recipe: &DisplayRecipe,
    pot_ingredients: &[ItemSlot; 4],
    inventory: &Inventory,
    registry: &ItemRegistry,
) -> CraftingAssistEvaluation {
    let mut missing_slots = [false; 9];
    let reqs = cooking_pot_display_requirements(recipe);
    if reqs.is_empty() {
        return CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::Hidden,
            missing_slots,
        };
    }

    if let Some(assigned_slots) = match_same_recipe_cooking_pot(&reqs, pot_ingredients) {
        let mut inv_pool: HashMap<SlotMatchKey, u32> = HashMap::new();
        for slot in &inventory.slots {
            if !slot.is_empty() {
                *inv_pool.entry(SlotMatchKey::from_slot(slot)).or_insert(0) += slot.count as u32;
            }
        }
        let orig_pool = inv_pool.clone();

        let mut needed_per_key: HashMap<SlotMatchKey, u32> = HashMap::new();
        let mut headroom_cap = u16::MAX;

        for (&(display_idx, req_id), &pot_slot_idx) in reqs.iter().zip(assigned_slots.iter()) {
            let existing = pot_ingredients[pot_slot_idx];
            let max_stack = registry.max_stack_size(req_id);
            let slot_headroom = max_stack.saturating_sub(existing.count);
            headroom_cap = headroom_cap.min(slot_headroom);

            let key = SlotMatchKey::from_slot(&existing);
            *needed_per_key.entry(key).or_insert(0) += 1;

            if slot_headroom == 0 {
                continue;
            }

            match inv_pool.get_mut(&key) {
                Some(count) if *count > 0 => {
                    *count -= 1;
                }
                _ => {
                    missing_slots[display_idx] = true;
                }
            }
        }

        if missing_slots.iter().any(|&m| m) || headroom_cap == 0 {
            return CraftingAssistEvaluation {
                availability: CraftingAssistAvailability::MissingIngredients,
                missing_slots,
            };
        }

        let mut supply_cap = u16::MAX;
        for (key, needed) in needed_per_key {
            let total = orig_pool.get(&key).copied().unwrap_or(0);
            let sets = (total / needed).min(u16::MAX as u32) as u16;
            supply_cap = supply_cap.min(sets);
        }

        let max_sets = headroom_cap.min(supply_cap);
        let availability = if max_sets == 0 {
            CraftingAssistAvailability::MissingIngredients
        } else {
            CraftingAssistAvailability::Ready { max_sets }
        };
        CraftingAssistEvaluation {
            availability,
            missing_slots,
        }
    } else {
        let mut pool: HashMap<ItemId, u32> = HashMap::new();
        add_slot_counts_by_id(&inventory.slots, &mut pool);
        add_slot_counts_by_id(pot_ingredients, &mut pool);
        let orig_pool = pool.clone();

        let mut needed_per_id: HashMap<ItemId, u32> = HashMap::new();
        let mut stack_cap = u16::MAX;

        for &(display_idx, req_id) in &reqs {
            *needed_per_id.entry(req_id).or_insert(0) += 1;
            stack_cap = stack_cap.min(registry.max_stack_size(req_id));

            match pool.get_mut(&req_id) {
                Some(count) if *count > 0 => {
                    *count -= 1;
                }
                _ => {
                    missing_slots[display_idx] = true;
                }
            }
        }

        if missing_slots.iter().any(|&m| m) || stack_cap == 0 {
            return CraftingAssistEvaluation {
                availability: CraftingAssistAvailability::MissingIngredients,
                missing_slots,
            };
        }

        let mut supply_cap = u16::MAX;
        for (req_id, needed) in needed_per_id {
            let total = orig_pool.get(&req_id).copied().unwrap_or(0);
            let sets = (total / needed).min(u16::MAX as u32) as u16;
            supply_cap = supply_cap.min(sets);
        }

        let max_sets = stack_cap.min(supply_cap);
        let availability = if max_sets == 0 {
            CraftingAssistAvailability::MissingIngredients
        } else {
            CraftingAssistAvailability::Ready { max_sets }
        };
        CraftingAssistEvaluation {
            availability,
            missing_slots,
        }
    }
}

/// Evaluates whether Crafting Assist can run for `recipe` in `station`, returning button availability
/// and per-slot missing-ingredient highlights.
pub fn evaluate_assist(
    recipe: &DisplayRecipe,
    station: RecipeBrowserStation,
    inventory: &Inventory,
    target: StationTargetRef<'_>,
    registry: &ItemRegistry,
) -> CraftingAssistEvaluation {
    if let Err(unavail) = check_station_compatibility(station, recipe.category) {
        return CraftingAssistEvaluation {
            availability: unavail,
            missing_slots: [false; 9],
        };
    }

    match station {
        RecipeBrowserStation::None => CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::Hidden,
            missing_slots: [false; 9],
        },
        RecipeBrowserStation::Crafting2x2 => {
            let default_grid;
            let grid = match target {
                StationTargetRef::CraftingGrid(g) => g,
                _ => {
                    default_grid = CraftingGrid::new_2x2();
                    &default_grid
                }
            };
            evaluate_crafting_grid_assist(recipe, grid, inventory, registry)
        }
        RecipeBrowserStation::Crafting3x3 => {
            let default_grid;
            let grid = match target {
                StationTargetRef::CraftingGrid(g) => g,
                _ => {
                    default_grid = CraftingGrid::new_3x3();
                    &default_grid
                }
            };
            evaluate_crafting_grid_assist(recipe, grid, inventory, registry)
        }
        RecipeBrowserStation::CookingPot => {
            let empty_pot;
            let ingredients = match target {
                StationTargetRef::CookingPot(pot) => &pot.ingredients,
                _ => {
                    empty_pot = CookingPotState::new();
                    &empty_pot.ingredients
                }
            };
            evaluate_cooking_pot_assist(recipe, ingredients, inventory, registry)
        }
    }
}

/// Selects the initial recipe variant index:
/// 1. First variant ready to transfer for the current station & inventory.
/// 2. Else first variant compatible with the current station.
/// 3. Else variant index `0`.
pub fn pick_initial_recipe_index(
    recipes: &[DisplayRecipe],
    station: RecipeBrowserStation,
    inventory: &Inventory,
    target: StationTargetRef<'_>,
    registry: &ItemRegistry,
) -> usize {
    if recipes.is_empty() {
        return 0;
    }

    let mut first_compatible: Option<usize> = None;
    for (idx, recipe) in recipes.iter().enumerate() {
        let eval = evaluate_assist(recipe, station, inventory, target, registry);
        match eval.availability {
            CraftingAssistAvailability::Ready { .. } => return idx,
            CraftingAssistAvailability::MissingIngredients => {
                if first_compatible.is_none() {
                    first_compatible = Some(idx);
                }
            }
            CraftingAssistAvailability::Hidden | CraftingAssistAvailability::WrongStation(_) => {}
        }
    }

    first_compatible.unwrap_or(0)
}

/// Pulls `amount` items of `req_id` from `inv` into `target_slot`, preserving `durability` and
/// `enhancement` on transferred stacks.
fn pull_items_into_slot(
    inv: &mut Inventory,
    req_id: ItemId,
    mut amount: u16,
    target_slot: &mut ItemSlot,
    registry: &ItemRegistry,
) -> bool {
    let max_stack = registry.max_stack_size(req_id);
    if target_slot.is_empty() && amount == 1 && max_stack <= 1 {
        if let Some(slot) = inv
            .slots
            .iter_mut()
            .find(|s| !s.is_empty() && s.item_id == req_id)
        {
            *target_slot = std::mem::replace(slot, ItemSlot::EMPTY);
            return true;
        }
        return false;
    }

    for inv_slot in &mut inv.slots {
        if amount == 0 {
            break;
        }
        if inv_slot.is_empty() || inv_slot.item_id != req_id {
            continue;
        }
        if target_slot.is_empty() {
            let take_amt = amount.min(inv_slot.count).min(max_stack);
            *target_slot = inv_slot.take(take_amt);
            amount -= take_amt;
        } else if target_slot.can_stack_with(inv_slot) && target_slot.count < max_stack {
            let space = max_stack - target_slot.count;
            let take_amt = amount.min(inv_slot.count).min(space);
            let taken = inv_slot.take(take_amt);
            target_slot.count += taken.count;
            amount -= take_amt;
        }
    }

    amount == 0
}

/// Transactionally transfers `recipe` ingredients from `inventory` into `grid` (1 set or max sets).
/// Returns conflicting grid items to `inventory` first; aborts cleanly without mutating anything
/// if the inventory cannot hold returned items.
pub fn transfer_to_crafting_grid(
    recipe: &DisplayRecipe,
    inventory: &mut Inventory,
    grid: &mut CraftingGrid,
    registry: &ItemRegistry,
    max_fill: bool,
) -> Result<TransferOutcome, TransferError> {
    let station = if grid.width >= 3 && grid.height >= 3 {
        RecipeBrowserStation::Crafting3x3
    } else {
        RecipeBrowserStation::Crafting2x2
    };
    if let Err(unavail) = check_station_compatibility(station, recipe.category) {
        return Err(match unavail {
            CraftingAssistAvailability::WrongStation(msg) => TransferError::WrongStation(msg),
            _ => TransferError::Hidden,
        });
    }

    let mut inv_clone = inventory.clone();
    let mut grid_clone = grid.clone();

    let same_recipe = is_same_recipe_crafting_grid(recipe, &grid_clone);
    let mut replaced_existing = false;

    if !same_recipe && !grid_clone.is_empty() {
        replaced_existing = true;
        for slot in grid_clone.slots.drain(..) {
            if !slot.is_empty() {
                if inv_clone.add_item(slot, registry).is_some() {
                    return Err(TransferError::InventoryFull);
                }
            }
        }
        grid_clone.slots = vec![ItemSlot::EMPTY; grid_clone.width * grid_clone.height];
    }

    let eval = evaluate_crafting_grid_assist(recipe, &grid_clone, &inv_clone, registry);
    let max_sets = match eval.availability {
        CraftingAssistAvailability::Ready { max_sets } => max_sets,
        CraftingAssistAvailability::WrongStation(msg) => return Err(TransferError::WrongStation(msg)),
        CraftingAssistAvailability::Hidden => return Err(TransferError::Hidden),
        CraftingAssistAvailability::MissingIngredients => {
            return Err(TransferError::MissingIngredients)
        }
    };

    let sets = if max_fill { max_sets } else { 1 };

    for (idx, item) in recipe.inputs.iter().enumerate() {
        let Some(req_id) = *item else {
            continue;
        };
        let gx = idx % 3;
        let gy = idx / 3;
        let mut cell = grid_clone.get(gx, gy);
        if !pull_items_into_slot(&mut inv_clone, req_id, sets, &mut cell, registry) {
            return Err(TransferError::MissingIngredients);
        }
        grid_clone.set(gx, gy, cell);
    }

    *inventory = inv_clone;
    *grid = grid_clone;

    Ok(TransferOutcome {
        sets_transferred: sets,
        replaced_existing,
    })
}

/// Transactionally transfers `recipe` ingredients from `inventory` into a Cooking Pot's 4
/// ingredient slots (leaving `fuel` and `output` untouched).
pub fn transfer_to_cooking_pot(
    recipe: &DisplayRecipe,
    inventory: &mut Inventory,
    pot: &mut CookingPotState,
    registry: &ItemRegistry,
    max_fill: bool,
) -> Result<TransferOutcome, TransferError> {
    if let Err(unavail) =
        check_station_compatibility(RecipeBrowserStation::CookingPot, recipe.category)
    {
        return Err(match unavail {
            CraftingAssistAvailability::WrongStation(msg) => TransferError::WrongStation(msg),
            _ => TransferError::Hidden,
        });
    }

    let reqs = cooking_pot_display_requirements(recipe);
    if reqs.is_empty() {
        return Err(TransferError::Hidden);
    }

    let mut inv_clone = inventory.clone();
    let mut pot_clone = pot.clone();

    let mut assigned_slots = match_same_recipe_cooking_pot(&reqs, &pot_clone.ingredients);
    let mut replaced_existing = false;

    if assigned_slots.is_none() && pot_clone.ingredients.iter().any(|s| !s.is_empty()) {
        replaced_existing = true;
        for slot in pot_clone.ingredients.iter_mut() {
            if !slot.is_empty() {
                let returning = std::mem::replace(slot, ItemSlot::EMPTY);
                if inv_clone.add_item(returning, registry).is_some() {
                    return Err(TransferError::InventoryFull);
                }
            }
        }
        pot_clone.cook_progress = 0.0;
    }

    let eval = evaluate_cooking_pot_assist(recipe, &pot_clone.ingredients, &inv_clone, registry);
    let max_sets = match eval.availability {
        CraftingAssistAvailability::Ready { max_sets } => max_sets,
        CraftingAssistAvailability::WrongStation(msg) => return Err(TransferError::WrongStation(msg)),
        CraftingAssistAvailability::Hidden => return Err(TransferError::Hidden),
        CraftingAssistAvailability::MissingIngredients => {
            return Err(TransferError::MissingIngredients)
        }
    };

    let sets = if max_fill { max_sets } else { 1 };
    let target_indices = assigned_slots.take().unwrap_or_else(|| (0..reqs.len()).collect());

    for (&(_, req_id), pot_slot_idx) in reqs.iter().zip(target_indices) {
        if !pull_items_into_slot(
            &mut inv_clone,
            req_id,
            sets,
            &mut pot_clone.ingredients[pot_slot_idx],
            registry,
        ) {
            return Err(TransferError::MissingIngredients);
        }
    }

    *inventory = inv_clone;
    *pot = pot_clone;

    Ok(TransferOutcome {
        sets_transferred: sets,
        replaced_existing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crafting::CraftingManager;
    use crate::item::Enhancement;

    fn inv_with(items: &[(ItemId, u16)]) -> Inventory {
        let mut inv = Inventory::new(36);
        for (i, &(id, count)) in items.iter().enumerate() {
            inv.slots[i] = ItemSlot::new(id, count);
        }
        inv
    }

    #[test]
    fn test_crafting_3x3_single_and_max_fill() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();
        let recipe = cm
            .get_recipes_for_output(ItemId::DIAMOND_PICKAXE)
            .into_iter()
            .next()
            .unwrap();

        let mut inv = inv_with(&[(ItemId::DIAMOND, 9), (ItemId::STICK, 5)]);
        let mut grid = CraftingGrid::new_3x3();

        let eval = evaluate_assist(
            &recipe,
            RecipeBrowserStation::Crafting3x3,
            &inv,
            StationTargetRef::CraftingGrid(&grid),
            &reg,
        );
        assert_eq!(
            eval.availability,
            CraftingAssistAvailability::Ready { max_sets: 2 }
        );
        assert_eq!(eval.missing_slots, [false; 9]);

        // 1x fill
        let out = transfer_to_crafting_grid(&recipe, &mut inv, &mut grid, &reg, false).unwrap();
        assert_eq!(out.sets_transferred, 1);
        assert!(!out.replaced_existing);
        assert_eq!(inv.count_item(ItemId::DIAMOND), 6);
        assert_eq!(inv.count_item(ItemId::STICK), 3);
        assert_eq!(grid.get(0, 0).count, 1);
        assert_eq!(grid.get(1, 1).count, 1);
        assert!(cm.find_match(&grid).is_some());

        // Top up remaining sets with max fill
        let out_max = transfer_to_crafting_grid(&recipe, &mut inv, &mut grid, &reg, true).unwrap();
        assert_eq!(out_max.sets_transferred, 1);
        assert_eq!(inv.count_item(ItemId::DIAMOND), 3);
        assert_eq!(inv.count_item(ItemId::STICK), 1);
        assert_eq!(grid.get(0, 0).count, 2);
        assert_eq!(grid.get(1, 2).count, 2);
    }

    #[test]
    fn test_crafting_2x2_grid_fits_4_item_shapeless_compost_and_blocks_3x3() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();

        // 4-item shapeless Compost fits 2x2
        let compost_recipe = cm
            .get_recipes_for_output(ItemId::COMPOST)
            .into_iter()
            .find(|r| r.inputs.iter().flatten().any(|&id| id == ItemId::WHEAT_SEEDS))
            .unwrap();
        assert_eq!(compost_recipe.category, RecipeCategory::Crafting2x2);

        let mut inv = inv_with(&[(ItemId::WHEAT_SEEDS, 12)]);
        let mut grid_2x2 = CraftingGrid::new_2x2();
        let out =
            transfer_to_crafting_grid(&compost_recipe, &mut inv, &mut grid_2x2, &reg, true).unwrap();
        assert_eq!(out.sets_transferred, 3);
        assert_eq!(inv.count_item(ItemId::WHEAT_SEEDS), 0);
        for y in 0..2 {
            for x in 0..2 {
                assert_eq!(grid_2x2.get(x, y), ItemSlot::new(ItemId::WHEAT_SEEDS, 3));
            }
        }
        assert!(cm.find_match(&grid_2x2).is_some());

        // 3x3 recipe in 2x2 inventory shows Needs Crafting Table
        let pick_recipe = cm
            .get_recipes_for_output(ItemId::DIAMOND_PICKAXE)
            .into_iter()
            .next()
            .unwrap();
        let eval_3x3 = evaluate_assist(
            &pick_recipe,
            RecipeBrowserStation::Crafting2x2,
            &inv,
            StationTargetRef::CraftingGrid(&grid_2x2),
            &reg,
        );
        assert_eq!(
            eval_3x3.availability,
            CraftingAssistAvailability::WrongStation("Needs Crafting Table")
        );
    }

    #[test]
    fn test_cooking_pot_duplicate_even_split_bucket_cap_and_fuel_preservation() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();

        // 1. Duplicate ingredient recipe (Tomato Soup: 2 Tomatoes -> splits evenly 5 + 5 from 11)
        let soup_recipe = cm
            .get_recipes_for_output(ItemId::TOMATO_SOUP)
            .into_iter()
            .next()
            .unwrap();
        let mut inv = inv_with(&[(ItemId::TOMATO, 11)]);
        let mut pot = CookingPotState::new();
        pot.fuel = ItemSlot::new(ItemId::COAL, 8);
        pot.output = ItemSlot::new(ItemId::VEGETABLE_STEW, 2);

        let out = transfer_to_cooking_pot(&soup_recipe, &mut inv, &mut pot, &reg, true).unwrap();
        assert_eq!(out.sets_transferred, 5);
        assert_eq!(pot.ingredients[0], ItemSlot::new(ItemId::TOMATO, 5));
        assert_eq!(pot.ingredients[1], ItemSlot::new(ItemId::TOMATO, 5));
        assert!(pot.ingredients[2].is_empty());
        assert!(pot.ingredients[3].is_empty());
        assert_eq!(inv.count_item(ItemId::TOMATO), 1);
        // Fuel and output untouched
        assert_eq!(pot.fuel, ItemSlot::new(ItemId::COAL, 8));
        assert_eq!(pot.output, ItemSlot::new(ItemId::VEGETABLE_STEW, 2));
        assert_eq!(
            crate::crafting::get_cooking_pot_output(&pot.ingredients),
            Some(ItemSlot::new(ItemId::TOMATO_SOUP, 1))
        );

        // 2. Bucket recipe (Sweet Cake: Milk Bucket + Egg + Sugar + Wheat) caps at 1 set even on max_fill
        //    and returns leftover empty Bucket + old Tomatoes to inventory first.
        let cake_recipe = cm
            .get_recipes_for_output(ItemId::SWEET_CAKE)
            .into_iter()
            .next()
            .unwrap();
        let mut cake_inv = inv_with(&[
            (ItemId::MILK_BUCKET, 1),
            (ItemId::EGG, 10),
            (ItemId::SUGAR, 10),
            (ItemId::WHEAT, 10),
        ]);
        // Simulate leftover Tomatoes + empty Bucket from a previous batch
        pot.ingredients = [
            ItemSlot::new(ItemId::BUCKET, 1),
            ItemSlot::new(ItemId::TOMATO, 3),
            ItemSlot::EMPTY,
            ItemSlot::EMPTY,
        ];
        pot.cook_progress = 4.0;

        let cake_out =
            transfer_to_cooking_pot(&cake_recipe, &mut cake_inv, &mut pot, &reg, true).unwrap();
        assert_eq!(cake_out.sets_transferred, 1);
        assert!(cake_out.replaced_existing);
        assert_eq!(pot.cook_progress, 0.0);
        assert_eq!(cake_inv.count_item(ItemId::BUCKET), 1);
        assert_eq!(cake_inv.count_item(ItemId::TOMATO), 3);
        assert_eq!(
            crate::crafting::get_cooking_pot_output(&pot.ingredients),
            Some(ItemSlot::new(ItemId::SWEET_CAKE, 1))
        );
        // Fuel & output still untouched
        assert_eq!(pot.fuel, ItemSlot::new(ItemId::COAL, 8));
        assert_eq!(pot.output, ItemSlot::new(ItemId::VEGETABLE_STEW, 2));
    }

    #[test]
    fn test_conflict_return_and_atomic_abort_on_full_inventory() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();
        let recipe = cm
            .get_recipes_for_output(ItemId::DIAMOND_PICKAXE)
            .into_iter()
            .next()
            .unwrap();

        // Fill all 36 inventory slots so returning conflicting STONE cannot fit
        let mut full_inv = Inventory::new(36);
        full_inv.slots[0] = ItemSlot::new(ItemId::DIAMOND, 3);
        full_inv.slots[1] = ItemSlot::new(ItemId::STICK, 2);
        for idx in 2..36 {
            full_inv.slots[idx] = ItemSlot::new(ItemId::DIRT, 64);
        }
        let inv_snapshot = full_inv.clone();

        let mut grid = CraftingGrid::new_3x3();
        grid.set(2, 2, ItemSlot::new(ItemId::STONE, 5));
        let grid_snapshot = grid.clone();

        let err =
            transfer_to_crafting_grid(&recipe, &mut full_inv, &mut grid, &reg, false).unwrap_err();
        assert_eq!(err, TransferError::InventoryFull);
        assert_eq!(full_inv, inv_snapshot);
        assert_eq!(grid, grid_snapshot);

        // Free 1 slot -> conflicting STONE returns cleanly and transfer succeeds
        full_inv.slots[35] = ItemSlot::EMPTY;
        let ok = transfer_to_crafting_grid(&recipe, &mut full_inv, &mut grid, &reg, false).unwrap();
        assert!(ok.replaced_existing);
        assert_eq!(full_inv.count_item(ItemId::STONE), 5);
        assert!(cm.find_match(&grid).is_some());
    }

    #[test]
    fn test_missing_ingredients_flags_exact_shortage_slots() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();
        let recipe = cm
            .get_recipes_for_output(ItemId::DIAMOND_PICKAXE)
            .into_iter()
            .next()
            .unwrap();

        // 2 Diamonds (need 3) and 1 Stick (need 2)
        let mut inv = inv_with(&[(ItemId::DIAMOND, 2), (ItemId::STICK, 1)]);
        let mut grid = CraftingGrid::new_3x3();
        let eval = evaluate_assist(
            &recipe,
            RecipeBrowserStation::Crafting3x3,
            &inv,
            StationTargetRef::CraftingGrid(&grid),
            &reg,
        );
        assert_eq!(
            eval.availability,
            CraftingAssistAvailability::MissingIngredients
        );
        // Slots 0,1 covered by 2 Diamonds; slot 2 missing 1 Diamond.
        // Slot 4 covered by 1 Stick; slot 7 missing 1 Stick.
        assert_eq!(
            eval.missing_slots,
            [false, false, true, false, false, false, false, true, false]
        );
        let err =
            transfer_to_crafting_grid(&recipe, &mut inv, &mut grid, &reg, false).unwrap_err();
        assert_eq!(err, TransferError::MissingIngredients);
        assert!(grid.is_empty());
    }

    #[test]
    fn test_backpack_upgrade_preserves_durability_id() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();
        let recipe = cm
            .get_recipes_for_output(ItemId::IRON_BACKPACK)
            .into_iter()
            .next()
            .unwrap();

        let mut inv = inv_with(&[(ItemId::IRON_INGOT, 7), (ItemId::STRING, 1)]);
        let mut bp_slot = ItemSlot::with_durability(ItemId::LEATHER_BACKPACK, 1, 42);
        bp_slot.enhancement = Some(Enhancement::Reinforced);
        inv.slots[5] = bp_slot;

        let mut grid = CraftingGrid::new_3x3();
        let out = transfer_to_crafting_grid(&recipe, &mut inv, &mut grid, &reg, true).unwrap();
        assert_eq!(out.sets_transferred, 1);
        let center = grid.get(1, 1);
        assert_eq!(center.item_id, ItemId::LEATHER_BACKPACK);
        assert_eq!(center.durability, 42);
        assert_eq!(center.enhancement, Some(Enhancement::Reinforced));
    }

    #[test]
    fn test_smart_variant_selection_station_matrix_and_modal_history() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();

        // 1. Smart variant picks Birch Planks variant for Chest when player only carries Birch Planks
        let chest_recipes = cm.get_recipes_for_output(ItemId::CHEST);
        let birch_inv = inv_with(&[(ItemId::BIRCH_PLANKS, 8)]);
        let grid_3x3 = CraftingGrid::new_3x3();
        let chosen = pick_initial_recipe_index(
            &chest_recipes,
            RecipeBrowserStation::Crafting3x3,
            &birch_inv,
            StationTargetRef::CraftingGrid(&grid_3x3),
            &reg,
        );
        assert!(chest_recipes[chosen]
            .inputs
            .iter()
            .flatten()
            .all(|&id| id == ItemId::BIRCH_PLANKS));

        // 2. Smart variant in Cooking Pot picks Salmon Stew when carrying Salmon + Carrot + Potato
        let stew_recipes = cm.get_recipes_for_output(ItemId::FISH_STEW);
        let stew_inv = inv_with(&[
            (ItemId::RAW_SALMON, 1),
            (ItemId::CARROT, 1),
            (ItemId::POTATO, 1),
        ]);
        let pot = CookingPotState::new();
        let chosen_stew = pick_initial_recipe_index(
            &stew_recipes,
            RecipeBrowserStation::CookingPot,
            &stew_inv,
            StationTargetRef::CookingPot(&pot),
            &reg,
        );
        assert_eq!(stew_recipes[chosen_stew].name, "Salmon Stew");

        // 3. Station availability matrix: CookingPot vs CraftingGrid vs Smelting/WorldGen/None
        let soup_recipe = cm
            .get_recipes_for_output(ItemId::TOMATO_SOUP)
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(
            evaluate_assist(
                &soup_recipe,
                RecipeBrowserStation::Crafting3x3,
                &stew_inv,
                StationTargetRef::CraftingGrid(&grid_3x3),
                &reg,
            )
            .availability,
            CraftingAssistAvailability::WrongStation("Needs Cooking Pot")
        );
        assert_eq!(
            evaluate_assist(
                &chest_recipes[0],
                RecipeBrowserStation::CookingPot,
                &stew_inv,
                StationTargetRef::CookingPot(&pot),
                &reg,
            )
            .availability,
            CraftingAssistAvailability::WrongStation("Needs Crafting Table")
        );
        let plank_recipe = cm
            .get_recipes_for_output(ItemId::PLANKS)
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(
            evaluate_assist(
                &plank_recipe,
                RecipeBrowserStation::CookingPot,
                &stew_inv,
                StationTargetRef::CookingPot(&pot),
                &reg,
            )
            .availability,
            CraftingAssistAvailability::WrongStation("Needs Crafting Grid")
        );
        let ingot_recipe = cm
            .get_recipes_for_output(ItemId::IRON_INGOT)
            .into_iter()
            .find(|r| r.category == RecipeCategory::Smelting)
            .unwrap();
        assert_eq!(
            evaluate_assist(
                &ingot_recipe,
                RecipeBrowserStation::Crafting3x3,
                &stew_inv,
                StationTargetRef::CraftingGrid(&grid_3x3),
                &reg,
            )
            .availability,
            CraftingAssistAvailability::Hidden
        );
        assert_eq!(
            evaluate_assist(
                &chest_recipes[0],
                RecipeBrowserStation::None,
                &birch_inv,
                StationTargetRef::None,
                &reg,
            )
            .availability,
            CraftingAssistAvailability::Hidden
        );

        // 4. Drill-down < Back history stack
        let mut modal = RecipeModalState::new();
        modal.open_root(ItemId::SOLAR_PANEL, false, 0);
        assert!(!modal.can_go_back());
        modal.push_drilldown(ItemId::POWER_CORE, false, 0);
        assert!(modal.can_go_back());
        modal.push_drilldown(ItemId::COPPER_WIRE, false, 0);
        assert_eq!(modal.current.unwrap().target_item, ItemId::COPPER_WIRE);
        assert!(modal.go_back());
        assert_eq!(modal.current.unwrap().target_item, ItemId::POWER_CORE);
        assert!(modal.go_back());
        assert_eq!(modal.current.unwrap().target_item, ItemId::SOLAR_PANEL);
        assert!(!modal.can_go_back());
        assert!(!modal.go_back());
    }
}
