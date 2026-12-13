pub mod atlas;
pub mod camera;
pub mod character_mesh;
pub mod character_pipeline;
pub mod controller_glyphs;
pub mod day_night;
pub mod font;
pub mod item_model;
pub mod mesh;
pub mod pipeline;
pub mod ui;
pub mod viewmodel;
pub mod wireframe;

pub use atlas::TextureAtlas;
pub use controller_glyphs::{
    glyph_tile_id, ControllerFamily, GamepadButton, GlyphStyle, InputMode,
};
pub use camera::{Camera, CameraUniform, Frustum, FrustumPlane};
pub use item_model::{
    classify_display_preset, classify_item_model, extrude_sprite_tile, is_emissive_item,
    DisplayPreset, DisplayTransforms, ItemModel, ItemModelCache, ItemModelKind,
};
pub use character_mesh::{
    build_character_rig_mesh, build_character_rig_mesh_lit, build_player_held_items_mesh,
    build_player_held_items_mesh_from_cache, build_player_held_items_mesh_from_cache_lit,
    build_single_character_preview_mesh, compute_right_hand_transform, preview_camera_uniform,
    CharacterMesh, CharacterVertex,
};
pub use character_pipeline::CharacterPipeline;
pub use day_night::DayNightCycle;
pub use mesh::{
    build_animals_mesh, build_arrows_mesh, build_celestial_mesh, build_falling_blocks_mesh,
    build_fishing_bobber_mesh, build_item_drops_mesh, build_item_drops_mesh_from_cache,
    build_item_drops_mesh_from_cache_lit, build_monsters_mesh, build_monsters_mesh_animated,
    build_wind_turbine_rotors_mesh, ChunkMesh, ChunkMesher, VoxelVertex,
};
pub use pipeline::{
    create_depth_texture, DynamicMeshBuffers, GpuMeshBuffers, MultiPassDynamicMesh, VoxelPipeline,
    DEPTH_FORMAT,
};
pub use ui::{
    CharacterCreatorLayout, CharacterCreatorTab, CharacterCreatorUiState, FishingHudPhase,
    FishingHudState, RecipeBrowserHit, RecipeBrowserLayout, RecipeBrowserParams, RecipeModalHit,
    RecipeModalHitContext, RecipeModalLayout, RecipeModalParams, ShopUiAction, ShopUiTab,
    UiBuilder, UiMesh, UiPipeline, UiRect, UiVertex,
};
pub use wireframe::{
    build_claim_border_vertices, claim_border_color, claim_transition_notice, ClaimBorderPipeline,
    ColoredLineVertex, LineVertex, WireframePipeline,
};
pub use viewmodel::{
    build_first_person_arm_mesh, build_first_person_item_mesh, build_viewmodel_camera_uniform,
    should_render_viewmodel, ViewmodelAnimInput, ViewmodelAnimState, VIEWMODEL_FOVY_DEG,
    VIEWMODEL_ZFAR, VIEWMODEL_ZNEAR,
};

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
