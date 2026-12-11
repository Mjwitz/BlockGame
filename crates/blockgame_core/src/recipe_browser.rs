use std::collections::HashMap;

use crate::crafting::{CraftingGrid, DisplayRecipe, RecipeCategory};
use crate::item::{Inventory, ItemId, ItemRegistry, ItemSlot};
use crate::world::CookingPotState;

/// Station context (plus read-only target state) in which Crafting Assist operates.
#[derive(Debug, Clone, Copy)]
pub enum AssistStationRef<'a> {
    /// Non-crafting/non-assist screens (Chest, Backpack, Furnace, Storage Terminal, Power machines).
    None,
    /// Player inventory 2x2 crafting grid.
    Crafting2x2(&'a CraftingGrid),
    /// Placed Crafting Table 3x3 grid.
    Crafting3x3(&'a CraftingGrid),
    /// Placed Cooking Pot (4 ingredient slots).
    CookingPot(&'a CookingPotState),
}

/// Required crafting station when an open screen cannot craft the inspected recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequiredStation {
    CraftingTable,
    CookingPot,
    CraftingGrid,
}

impl RequiredStation {
    pub const fn label(self) -> &'static str {
        match self {
            Self::CraftingTable => "Needs Crafting Table",
            Self::CookingPot => "Needs Cooking Pot",
            Self::CraftingGrid => "Needs Crafting Grid",
        }
    }
}

/// Availability state of the Crafting Assist button for a given recipe and station context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftingAssistAvailability {
    /// Button is hidden (Smelting, WorldGen, or non-crafting screen).
    Hidden,
    /// Recipe belongs to a different station than the currently open one.
    WrongStation(RequiredStation),
    /// Station matches, but required ingredients cannot be supplied.
    MissingIngredients,
    /// Loaded recipe slots are already at maximum stack size.
    TargetFull,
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
    WrongStation(RequiredStation),
    MissingIngredients,
    TargetFull,
    InventoryFull,
}

impl TransferError {
    pub const fn user_message(self) -> &'static str {
        match self {
            Self::Hidden => "Crafting Assist unavailable on this screen.",
            Self::WrongStation(station) => station.label(),
            Self::MissingIngredients => "Missing required ingredients.",
            Self::TargetFull => "Loaded slots are at max stack.",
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
}

/// Checks station compatibility between an open UI station and a display recipe category.
fn check_station_compatibility(
    station: AssistStationRef<'_>,
    category: RecipeCategory,
) -> Result<(), CraftingAssistAvailability> {
    match (station, category) {
        (AssistStationRef::None, _)
        | (_, RecipeCategory::Smelting | RecipeCategory::WorldGen) => {
            Err(CraftingAssistAvailability::Hidden)
        }
        (AssistStationRef::Crafting2x2(_), RecipeCategory::Crafting2x2)
        | (
            AssistStationRef::Crafting3x3(_),
            RecipeCategory::Crafting2x2 | RecipeCategory::Crafting3x3,
        )
        | (AssistStationRef::CookingPot(_), RecipeCategory::CookingPot) => Ok(()),
        (AssistStationRef::Crafting2x2(_), RecipeCategory::Crafting3x3)
        | (AssistStationRef::CookingPot(_), RecipeCategory::Crafting3x3) => Err(
            CraftingAssistAvailability::WrongStation(RequiredStation::CraftingTable),
        ),
        (
            AssistStationRef::Crafting2x2(_) | AssistStationRef::Crafting3x3(_),
            RecipeCategory::CookingPot,
        ) => Err(CraftingAssistAvailability::WrongStation(
            RequiredStation::CookingPot,
        )),
        (AssistStationRef::CookingPot(_), RecipeCategory::Crafting2x2) => Err(
            CraftingAssistAvailability::WrongStation(RequiredStation::CraftingGrid),
        ),
    }
}

/// Matches a loaded `CraftingGrid` against `recipe`, supporting shifted shaped patterns and
/// reordered shapeless placements. Returns `(display_idx, gx, gy)` cell mappings on match.
fn match_same_recipe_crafting_grid(
    recipe: &DisplayRecipe,
    grid: &CraftingGrid,
) -> Option<Vec<(usize, usize, usize)>> {
    if grid.is_empty() {
        return None;
    }
    let reqs: Vec<(usize, ItemId)> = recipe
        .inputs
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| item.map(|id| (idx, id)))
        .collect();
    if reqs.is_empty() {
        return None;
    }

    if recipe.is_shapeless {
        let mut grid_cells = Vec::new();
        for gy in 0..grid.height {
            for gx in 0..grid.width {
                let slot = grid.get(gx, gy);
                if !slot.is_empty() {
                    grid_cells.push((gx, gy, slot.item_id));
                }
            }
        }
        if grid_cells.len() != reqs.len() {
            return None;
        }
        let mut used = vec![false; grid_cells.len()];
        let mut mapping = Vec::with_capacity(reqs.len());
        for (display_idx, req_id) in reqs {
            let found = grid_cells
                .iter()
                .enumerate()
                .position(|(i, &(_, _, cid))| !used[i] && cid == req_id)?;
            used[found] = true;
            mapping.push((display_idx, grid_cells[found].0, grid_cells[found].1));
        }
        Some(mapping)
    } else {
        let mut min_rx = 3usize;
        let mut min_ry = 3usize;
        let mut max_rx = 0usize;
        let mut max_ry = 0usize;
        for &(idx, _) in &reqs {
            let rx = idx % 3;
            let ry = idx / 3;
            min_rx = min_rx.min(rx);
            min_ry = min_ry.min(ry);
            max_rx = max_rx.max(rx);
            max_ry = max_ry.max(ry);
        }
        let r_w = max_rx - min_rx + 1;
        let r_h = max_ry - min_ry + 1;

        let (min_gx, min_gy, g_w, g_h) = grid.bounding_box()?;
        if g_w != r_w || g_h != r_h {
            return None;
        }

        let mut mapping = Vec::with_capacity(reqs.len());
        for dy in 0..r_h {
            for dx in 0..r_w {
                let display_idx = (min_ry + dy) * 3 + (min_rx + dx);
                let expected = recipe.inputs[display_idx];
                let actual = grid.get(min_gx + dx, min_gy + dy);
                match expected {
                    Some(req_id) => {
                        if actual.is_empty() || actual.item_id != req_id {
                            return None;
                        }
                        mapping.push((display_idx, min_gx + dx, min_gy + dy));
                    }
                    None => {
                        if !actual.is_empty() {
                            return None;
                        }
                    }
                }
            }
        }
        Some(mapping)
    }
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

fn compute_supply_cap<K: Eq + std::hash::Hash>(
    orig_pool: &HashMap<K, u32>,
    needed: &HashMap<K, u32>,
) -> u16 {
    let mut supply_cap = u16::MAX;
    for (key, &needed_count) in needed {
        let total = orig_pool.get(key).copied().unwrap_or(0);
        let sets = (total / needed_count).min(u16::MAX as u32) as u16;
        supply_cap = supply_cap.min(sets);
    }
    supply_cap
}

/// Evaluates top-up Crafting Assist when the station already holds the same recipe.
fn evaluate_top_up_slots(
    reqs: &[(usize, ItemId, ItemSlot)],
    inventory: &Inventory,
    registry: &ItemRegistry,
) -> CraftingAssistEvaluation {
    let mut missing_slots = [false; 9];
    if reqs.is_empty() {
        return CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::Hidden,
            missing_slots,
        };
    }

    let mut inv_pool: HashMap<SlotMatchKey, u32> = HashMap::new();
    for slot in &inventory.slots {
        if !slot.is_empty() {
            *inv_pool.entry(SlotMatchKey::from_slot(slot)).or_insert(0) += slot.count as u32;
        }
    }
    let orig_pool = inv_pool.clone();

    let mut needed_per_key: HashMap<SlotMatchKey, u32> = HashMap::new();
    let mut headroom_cap = u16::MAX;

    for &(display_idx, req_id, existing) in reqs {
        let max_stack = registry.max_stack_size(req_id);
        let slot_headroom = max_stack.saturating_sub(existing.count);
        headroom_cap = headroom_cap.min(slot_headroom);

        let key = SlotMatchKey::from_slot(&existing);
        *needed_per_key.entry(key).or_insert(0) += 1;

        if slot_headroom == 0 {
            continue;
        }

        match inv_pool.get_mut(&key) {
            Some(count) if *count > 0 => *count -= 1,
            _ => missing_slots[display_idx] = true,
        }
    }

    if headroom_cap == 0 {
        return CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::TargetFull,
            missing_slots: [false; 9],
        };
    }

    if missing_slots.iter().any(|&m| m) {
        return CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::MissingIngredients,
            missing_slots,
        };
    }

    let max_sets = headroom_cap.min(compute_supply_cap(&orig_pool, &needed_per_key));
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

/// Evaluates replace-mode Crafting Assist against combined inventory + station slots.
fn evaluate_replace_slots(
    reqs: &[(usize, ItemId)],
    station_slots: &[ItemSlot],
    inventory: &Inventory,
    registry: &ItemRegistry,
) -> CraftingAssistEvaluation {
    let mut missing_slots = [false; 9];
    if reqs.is_empty() {
        return CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::Hidden,
            missing_slots,
        };
    }

    let mut pool: HashMap<ItemId, u32> = HashMap::new();
    add_slot_counts_by_id(&inventory.slots, &mut pool);
    add_slot_counts_by_id(station_slots, &mut pool);
    let orig_pool = pool.clone();

    let mut needed_per_id: HashMap<ItemId, u32> = HashMap::new();
    let mut stack_cap = u16::MAX;

    for &(display_idx, req_id) in reqs {
        *needed_per_id.entry(req_id).or_insert(0) += 1;
        stack_cap = stack_cap.min(registry.max_stack_size(req_id));

        match pool.get_mut(&req_id) {
            Some(count) if *count > 0 => *count -= 1,
            _ => missing_slots[display_idx] = true,
        }
    }

    if missing_slots.iter().any(|&m| m) || stack_cap == 0 {
        return CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::MissingIngredients,
            missing_slots,
        };
    }

    let max_sets = stack_cap.min(compute_supply_cap(&orig_pool, &needed_per_id));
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

fn evaluate_crafting_grid_assist(
    recipe: &DisplayRecipe,
    grid: &CraftingGrid,
    inventory: &Inventory,
    registry: &ItemRegistry,
) -> CraftingAssistEvaluation {
    let mut reqs = Vec::with_capacity(9);
    for (idx, item) in recipe.inputs.iter().enumerate() {
        if let Some(req_id) = *item {
            let gx = idx % 3;
            let gy = idx / 3;
            if gx >= grid.width || gy >= grid.height {
                return CraftingAssistEvaluation {
                    availability: CraftingAssistAvailability::WrongStation(
                        RequiredStation::CraftingTable,
                    ),
                    missing_slots: [false; 9],
                };
            }
            reqs.push((idx, req_id));
        }
    }

    if let Some(mapping) = match_same_recipe_crafting_grid(recipe, grid) {
        let top_up_reqs: Vec<(usize, ItemId, ItemSlot)> = mapping
            .into_iter()
            .filter_map(|(display_idx, gx, gy)| {
                recipe.inputs[display_idx].map(|req_id| (display_idx, req_id, grid.get(gx, gy)))
            })
            .collect();
        evaluate_top_up_slots(&top_up_reqs, inventory, registry)
    } else {
        evaluate_replace_slots(&reqs, &grid.slots, inventory, registry)
    }
}

fn evaluate_cooking_pot_assist(
    recipe: &DisplayRecipe,
    pot_ingredients: &[ItemSlot; 4],
    inventory: &Inventory,
    registry: &ItemRegistry,
) -> CraftingAssistEvaluation {
    let reqs = cooking_pot_display_requirements(recipe);
    if reqs.is_empty() {
        return CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::Hidden,
            missing_slots: [false; 9],
        };
    }

    if let Some(assigned_slots) = match_same_recipe_cooking_pot(&reqs, pot_ingredients) {
        let top_up_reqs: Vec<(usize, ItemId, ItemSlot)> = reqs
            .iter()
            .zip(assigned_slots.iter())
            .map(|(&(display_idx, req_id), &pot_slot_idx)| {
                (display_idx, req_id, pot_ingredients[pot_slot_idx])
            })
            .collect();
        evaluate_top_up_slots(&top_up_reqs, inventory, registry)
    } else {
        evaluate_replace_slots(&reqs, pot_ingredients, inventory, registry)
    }
}

/// Evaluates whether Crafting Assist can run for `recipe` in `station`, returning button availability
/// and per-slot missing-ingredient highlights.
pub fn evaluate_assist(
    recipe: &DisplayRecipe,
    station: AssistStationRef<'_>,
    inventory: &Inventory,
    registry: &ItemRegistry,
) -> CraftingAssistEvaluation {
    if let Err(unavail) = check_station_compatibility(station, recipe.category) {
        return CraftingAssistEvaluation {
            availability: unavail,
            missing_slots: [false; 9],
        };
    }

    match station {
        AssistStationRef::None => CraftingAssistEvaluation {
            availability: CraftingAssistAvailability::Hidden,
            missing_slots: [false; 9],
        },
        AssistStationRef::Crafting2x2(grid) | AssistStationRef::Crafting3x3(grid) => {
            evaluate_crafting_grid_assist(recipe, grid, inventory, registry)
        }
        AssistStationRef::CookingPot(pot) => {
            evaluate_cooking_pot_assist(recipe, &pot.ingredients, inventory, registry)
        }
    }
}

/// Selects the initial recipe variant index:
/// 1. First variant ready to transfer for the current station & inventory.
/// 2. Else first variant compatible with the current station.
/// 3. Else variant index `0`.
pub fn pick_initial_recipe_index(
    recipes: &[DisplayRecipe],
    station: AssistStationRef<'_>,
    inventory: &Inventory,
    registry: &ItemRegistry,
) -> usize {
    if recipes.is_empty() {
        return 0;
    }

    let mut first_compatible: Option<usize> = None;
    for (idx, recipe) in recipes.iter().enumerate() {
        let eval = evaluate_assist(recipe, station, inventory, registry);
        match eval.availability {
            CraftingAssistAvailability::Ready { .. } => return idx,
            CraftingAssistAvailability::MissingIngredients
            | CraftingAssistAvailability::TargetFull => {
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

fn availability_to_error(availability: CraftingAssistAvailability) -> Option<TransferError> {
    match availability {
        CraftingAssistAvailability::Ready { .. } => None,
        CraftingAssistAvailability::Hidden => Some(TransferError::Hidden),
        CraftingAssistAvailability::WrongStation(req) => Some(TransferError::WrongStation(req)),
        CraftingAssistAvailability::MissingIngredients => Some(TransferError::MissingIngredients),
        CraftingAssistAvailability::TargetFull => Some(TransferError::TargetFull),
    }
}

/// Transactionally transfers `recipe` ingredients from `inventory` into `grid` (1 set or max sets).
/// Evaluates readiness before returning conflicting grid items so missing-ingredient states never
/// report `InventoryFull`; aborts cleanly without mutation if returning items exceeds capacity.
pub fn transfer_to_crafting_grid(
    recipe: &DisplayRecipe,
    inventory: &mut Inventory,
    grid: &mut CraftingGrid,
    registry: &ItemRegistry,
    max_fill: bool,
) -> Result<TransferOutcome, TransferError> {
    let station = if grid.width >= 3 && grid.height >= 3 {
        AssistStationRef::Crafting3x3(grid)
    } else {
        AssistStationRef::Crafting2x2(grid)
    };
    if let Err(unavail) = check_station_compatibility(station, recipe.category) {
        return Err(availability_to_error(unavail).unwrap_or(TransferError::Hidden));
    }

    // Check readiness BEFORE clearing conflicting items so missing/full recipes never misreport InventoryFull.
    let initial_eval = evaluate_crafting_grid_assist(recipe, grid, inventory, registry);
    let max_sets = match initial_eval.availability {
        CraftingAssistAvailability::Ready { max_sets } => max_sets,
        other => return Err(availability_to_error(other).unwrap_or(TransferError::Hidden)),
    };

    let mut inv_clone = inventory.clone();
    let mut grid_clone = grid.clone();

    let same_mapping = match_same_recipe_crafting_grid(recipe, &grid_clone);
    let mut replaced_existing = false;

    if same_mapping.is_none() && !grid_clone.is_empty() {
        replaced_existing = true;
        for slot in grid_clone.slots.drain(..) {
            if !slot.is_empty() && inv_clone.add_item(slot, registry).is_some() {
                return Err(TransferError::InventoryFull);
            }
        }
        grid_clone.slots = vec![ItemSlot::EMPTY; grid_clone.width * grid_clone.height];
    }

    let sets = if max_fill { max_sets } else { 1 };
    let target_cells: Vec<(ItemId, usize, usize)> = if let Some(mapping) = same_mapping {
        mapping
            .into_iter()
            .filter_map(|(display_idx, gx, gy)| {
                recipe.inputs[display_idx].map(|req_id| (req_id, gx, gy))
            })
            .collect()
    } else {
        recipe
            .inputs
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| item.map(|req_id| (req_id, idx % 3, idx / 3)))
            .collect()
    };

    for (req_id, gx, gy) in target_cells {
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
        check_station_compatibility(AssistStationRef::CookingPot(pot), recipe.category)
    {
        return Err(availability_to_error(unavail).unwrap_or(TransferError::Hidden));
    }

    let reqs = cooking_pot_display_requirements(recipe);
    if reqs.is_empty() {
        return Err(TransferError::Hidden);
    }

    // Check readiness BEFORE clearing conflicting pot items.
    let initial_eval = evaluate_cooking_pot_assist(recipe, &pot.ingredients, inventory, registry);
    let max_sets = match initial_eval.availability {
        CraftingAssistAvailability::Ready { max_sets } => max_sets,
        other => return Err(availability_to_error(other).unwrap_or(TransferError::Hidden)),
    };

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

    let sets = if max_fill { max_sets } else { 1 };
    let target_indices = assigned_slots
        .take()
        .unwrap_or_else(|| (0..reqs.len()).collect());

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
            AssistStationRef::Crafting3x3(&grid),
            &inv,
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
            AssistStationRef::Crafting2x2(&grid_2x2),
            &inv,
            &reg,
        );
        assert_eq!(
            eval_3x3.availability,
            CraftingAssistAvailability::WrongStation(RequiredStation::CraftingTable)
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
    fn test_missing_ingredients_flags_exact_shortage_slots_and_beats_inventory_full() {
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
            AssistStationRef::Crafting3x3(&grid),
            &inv,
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

        // Missing ingredients + full inventory + conflicting item returns MissingIngredients (not InventoryFull)
        let mut full_missing_inv = Inventory::new(36);
        for slot in &mut full_missing_inv.slots {
            *slot = ItemSlot::new(ItemId::DIRT, 64);
        }
        grid.set(0, 0, ItemSlot::new(ItemId::STONE, 4));
        let inv_snap = full_missing_inv.clone();
        let grid_snap = grid.clone();
        let err_missing = transfer_to_crafting_grid(
            &recipe,
            &mut full_missing_inv,
            &mut grid,
            &reg,
            false,
        )
        .unwrap_err();
        assert_eq!(err_missing, TransferError::MissingIngredients);
        assert_eq!(full_missing_inv, inv_snap);
        assert_eq!(grid, grid_snap);

        // Same readiness-first guard in Cooking Pot
        let soup_recipe = cm
            .get_recipes_for_output(ItemId::TOMATO_SOUP)
            .into_iter()
            .next()
            .unwrap();
        let mut pot = CookingPotState::new();
        pot.ingredients[0] = ItemSlot::new(ItemId::POTATO, 2);
        let pot_snap = pot.clone();
        let pot_err =
            transfer_to_cooking_pot(&soup_recipe, &mut full_missing_inv, &mut pot, &reg, false)
                .unwrap_err();
        assert_eq!(pot_err, TransferError::MissingIngredients);
        assert_eq!(full_missing_inv, inv_snap);
        assert_eq!(pot, pot_snap);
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
    fn test_shifted_shaped_and_reordered_shapeless_top_up() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();

        // 1. Shifted shaped recipe: Torch placed in column 2 (cells (2,1) Coal and (2,2) Stick)
        let torch_recipe = cm
            .get_recipes_for_output(ItemId::TORCH)
            .into_iter()
            .next()
            .unwrap();
        assert!(!torch_recipe.is_shapeless);
        let mut grid_3x3 = CraftingGrid::new_3x3();
        grid_3x3.set(2, 1, ItemSlot::new(ItemId::COAL, 2));
        grid_3x3.set(2, 2, ItemSlot::new(ItemId::STICK, 2));
        let mut inv = inv_with(&[(ItemId::COAL, 3), (ItemId::STICK, 3)]);

        let out =
            transfer_to_crafting_grid(&torch_recipe, &mut inv, &mut grid_3x3, &reg, true).unwrap();
        assert_eq!(out.sets_transferred, 3);
        assert!(!out.replaced_existing);
        // Original shifted positions were topped up in place cleanly
        assert_eq!(grid_3x3.get(2, 1), ItemSlot::new(ItemId::COAL, 5));
        assert_eq!(grid_3x3.get(2, 2), ItemSlot::new(ItemId::STICK, 5));
        assert!(grid_3x3.get(0, 0).is_empty());
        assert!(grid_3x3.get(0, 1).is_empty());

        // 2. Reordered shapeless recipe on 3x3: Planks->Stick or 2-item Dye->Wool?
        // Use Yellow+Red->Orange Dye or Compost placed in alternate cells of 3x3 grid
        let compost_recipe = cm
            .get_recipes_for_output(ItemId::COMPOST)
            .into_iter()
            .find(|r| r.inputs.iter().flatten().any(|&id| id == ItemId::WHEAT_SEEDS))
            .unwrap();
        assert!(compost_recipe.is_shapeless);
        let mut grid_reordered = CraftingGrid::new_3x3();
        grid_reordered.set(2, 0, ItemSlot::new(ItemId::WHEAT_SEEDS, 1));
        grid_reordered.set(0, 2, ItemSlot::new(ItemId::WHEAT_SEEDS, 1));
        grid_reordered.set(2, 2, ItemSlot::new(ItemId::WHEAT_SEEDS, 1));
        grid_reordered.set(1, 2, ItemSlot::new(ItemId::WHEAT_SEEDS, 1));
        let mut seed_inv = inv_with(&[(ItemId::WHEAT_SEEDS, 8)]);
        let out_compost = transfer_to_crafting_grid(
            &compost_recipe,
            &mut seed_inv,
            &mut grid_reordered,
            &reg,
            true,
        )
        .unwrap();
        assert_eq!(out_compost.sets_transferred, 2);
        assert!(!out_compost.replaced_existing);
        assert_eq!(grid_reordered.get(2, 0), ItemSlot::new(ItemId::WHEAT_SEEDS, 3));
        assert_eq!(grid_reordered.get(0, 2), ItemSlot::new(ItemId::WHEAT_SEEDS, 3));
        assert_eq!(grid_reordered.get(2, 2), ItemSlot::new(ItemId::WHEAT_SEEDS, 3));
        assert_eq!(grid_reordered.get(1, 2), ItemSlot::new(ItemId::WHEAT_SEEDS, 3));
        assert!(grid_reordered.get(0, 0).is_empty());
    }

    #[test]
    fn test_target_full_distinct_from_missing_ingredients() {
        let reg = ItemRegistry::new();
        let cm = CraftingManager::new();

        // 1. Cooking Pot Sweet Cake already loaded (Milk Bucket max_stack=1) -> TargetFull even with extra inventory items
        let cake_recipe = cm
            .get_recipes_for_output(ItemId::SWEET_CAKE)
            .into_iter()
            .next()
            .unwrap();
        let mut pot = CookingPotState::new();
        pot.ingredients = [
            ItemSlot::new(ItemId::MILK_BUCKET, 1),
            ItemSlot::new(ItemId::EGG, 1),
            ItemSlot::new(ItemId::SUGAR, 1),
            ItemSlot::new(ItemId::WHEAT, 1),
        ];
        let mut inv = inv_with(&[
            (ItemId::MILK_BUCKET, 1),
            (ItemId::EGG, 5),
            (ItemId::SUGAR, 5),
            (ItemId::WHEAT, 5),
        ]);
        let eval_pot = evaluate_assist(&cake_recipe, AssistStationRef::CookingPot(&pot), &inv, &reg);
        assert_eq!(eval_pot.availability, CraftingAssistAvailability::TargetFull);
        assert_eq!(eval_pot.missing_slots, [false; 9]);
        let err_pot = transfer_to_cooking_pot(&cake_recipe, &mut inv, &mut pot, &reg, false).unwrap_err();
        assert_eq!(err_pot, TransferError::TargetFull);

        // 2. Crafting Grid Torch already at 64 stack -> TargetFull with no red highlights
        let torch_recipe = cm
            .get_recipes_for_output(ItemId::TORCH)
            .into_iter()
            .next()
            .unwrap();
        let mut grid = CraftingGrid::new_3x3();
        grid.set(0, 0, ItemSlot::new(ItemId::COAL, 64));
        grid.set(0, 1, ItemSlot::new(ItemId::STICK, 64));
        let eval_grid =
            evaluate_assist(&torch_recipe, AssistStationRef::Crafting3x3(&grid), &inv, &reg);
        assert_eq!(eval_grid.availability, CraftingAssistAvailability::TargetFull);
        assert_eq!(eval_grid.missing_slots, [false; 9]);
        let err_grid =
            transfer_to_crafting_grid(&torch_recipe, &mut inv, &mut grid, &reg, true).unwrap_err();
        assert_eq!(err_grid, TransferError::TargetFull);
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
            AssistStationRef::Crafting3x3(&grid_3x3),
            &birch_inv,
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
            AssistStationRef::CookingPot(&pot),
            &stew_inv,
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
                AssistStationRef::Crafting3x3(&grid_3x3),
                &stew_inv,
                &reg,
            )
            .availability,
            CraftingAssistAvailability::WrongStation(RequiredStation::CookingPot)
        );
        assert_eq!(
            evaluate_assist(
                &chest_recipes[0],
                AssistStationRef::CookingPot(&pot),
                &stew_inv,
                &reg,
            )
            .availability,
            CraftingAssistAvailability::WrongStation(RequiredStation::CraftingTable)
        );
        let plank_recipe = cm
            .get_recipes_for_output(ItemId::PLANKS)
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(
            evaluate_assist(
                &plank_recipe,
                AssistStationRef::CookingPot(&pot),
                &stew_inv,
                &reg,
            )
            .availability,
            CraftingAssistAvailability::WrongStation(RequiredStation::CraftingGrid)
        );
        let ingot_recipe = cm
            .get_recipes_for_output(ItemId::IRON_INGOT)
            .into_iter()
            .find(|r| r.category == RecipeCategory::Smelting)
            .unwrap();
        assert_eq!(
            evaluate_assist(
                &ingot_recipe,
                AssistStationRef::Crafting3x3(&grid_3x3),
                &stew_inv,
                &reg,
            )
            .availability,
            CraftingAssistAvailability::Hidden
        );
        assert_eq!(
            evaluate_assist(&chest_recipes[0], AssistStationRef::None, &birch_inv, &reg)
                .availability,
            CraftingAssistAvailability::Hidden
        );

        // 4. Drill-down < Back history stack & manual variant cycling (< / >)
        let mut modal = RecipeModalState::new();
        modal.open_root(ItemId::SOLAR_PANEL, false, 0);
        assert!(!modal.can_go_back());
        modal.set_status("Transient warning");
        modal.cycle_prev(3);
        assert_eq!(modal.current.unwrap().recipe_index, 2);
        assert!(modal.status_message.is_none());
        modal.cycle_next(3);
        assert_eq!(modal.current.unwrap().recipe_index, 0);
        modal.cycle_next(3);
        assert_eq!(modal.current.unwrap().recipe_index, 1);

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
