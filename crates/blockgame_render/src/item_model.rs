use blockgame_core::{
    block::{BlockId, BlockRegistry},
    direction::Direction,
    fishing::FishingRodKind,
    item::{ItemDef, ItemId, ItemRegistry},
};
use glam::{Mat3, Mat4, Vec3};

use crate::{
    atlas::{TextureAtlas, ATLAS_HEIGHT, ATLAS_TILES_PER_ROW, ATLAS_WIDTH, TILE_SIZE},
    mesh::{ChunkMesh, VoxelVertex},
};

/// Display transform classification for a 3D Item Model across camera, hand, and world contexts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisplayPreset {
    Block,
    Handheld,
    FishingRod,
    Bow,
    Torch,
    Generated,
}

/// Local-space-to-context transform matrices for an Item Model display preset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayTransforms {
    pub first_person: Mat4,
    pub third_person: Mat4,
    pub ground: Mat4,
}

impl DisplayPreset {
    pub const ALL: [Self; 6] = [
        Self::Block,
        Self::Handheld,
        Self::FishingRod,
        Self::Bow,
        Self::Torch,
        Self::Generated,
    ];

    pub fn transforms(self) -> DisplayTransforms {
        match self {
            Self::Block => DisplayTransforms {
                first_person: Mat4::from_translation(Vec3::new(0.46, -0.38, -0.68))
                    * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4)
                    * Mat4::from_scale(Vec3::splat(0.38)),
                third_person: Mat4::from_translation(Vec3::new(0.0, 0.02, 0.06))
                    * Mat4::from_rotation_x(0.35)
                    * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4)
                    * Mat4::from_scale(Vec3::splat(0.24)),
                ground: Mat4::from_scale(Vec3::splat(0.26)),
            },
            Self::Handheld => DisplayTransforms {
                first_person: Mat4::from_translation(Vec3::new(0.44, -0.32, -0.62))
                    * Mat4::from_rotation_y(-0.35)
                    * Mat4::from_rotation_z(0.15)
                    * Mat4::from_scale(Vec3::splat(0.48)),
                third_person: Mat4::from_translation(Vec3::new(0.0, 0.05, 0.14))
                    * Mat4::from_rotation_x(-0.90)
                    * Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_4)
                    * Mat4::from_scale(Vec3::splat(0.42)),
                ground: Mat4::from_scale(Vec3::splat(0.34)),
            },
            Self::FishingRod => DisplayTransforms {
                first_person: Mat4::from_translation(Vec3::new(0.42, -0.34, -0.58))
                    * Mat4::from_rotation_y(-0.25)
                    * Mat4::from_rotation_x(-0.15)
                    * Mat4::from_scale(Vec3::splat(0.50)),
                third_person: Mat4::from_translation(Vec3::new(0.0, 0.06, 0.16))
                    * Mat4::from_rotation_x(-0.75)
                    * Mat4::from_rotation_z(-0.70)
                    * Mat4::from_scale(Vec3::splat(0.46)),
                ground: Mat4::from_scale(Vec3::splat(0.36)),
            },
            Self::Bow => DisplayTransforms {
                first_person: Mat4::from_translation(Vec3::new(0.40, -0.28, -0.56))
                    * Mat4::from_rotation_y(0.18)
                    * Mat4::from_rotation_z(-0.12)
                    * Mat4::from_scale(Vec3::splat(0.48)),
                third_person: Mat4::from_translation(Vec3::new(0.0, 0.04, 0.12))
                    * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
                    * Mat4::from_rotation_z(-0.20)
                    * Mat4::from_scale(Vec3::splat(0.44)),
                ground: Mat4::from_scale(Vec3::splat(0.35)),
            },
            Self::Torch => DisplayTransforms {
                first_person: Mat4::from_translation(Vec3::new(0.44, -0.34, -0.64))
                    * Mat4::from_rotation_y(-0.15)
                    * Mat4::from_rotation_x(0.12)
                    * Mat4::from_scale(Vec3::splat(0.42)),
                third_person: Mat4::from_translation(Vec3::new(0.0, 0.04, 0.10))
                    * Mat4::from_rotation_x(0.45)
                    * Mat4::from_scale(Vec3::splat(0.36)),
                ground: Mat4::from_scale(Vec3::splat(0.32)),
            },
            Self::Generated => DisplayTransforms {
                first_person: Mat4::from_translation(Vec3::new(0.42, -0.34, -0.60))
                    * Mat4::from_rotation_y(-0.22)
                    * Mat4::from_scale(Vec3::splat(0.36)),
                third_person: Mat4::from_translation(Vec3::new(0.0, 0.02, 0.08))
                    * Mat4::from_rotation_x(0.30)
                    * Mat4::from_scale(Vec3::splat(0.28)),
                ground: Mat4::from_scale(Vec3::splat(0.30)),
            },
        }
    }
}

/// Geometry construction category for a cached 3D Item Model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemModelKind {
    /// Full 6-face unit cube centered at origin with directional block textures.
    FullBlock(BlockId),
    /// Volumetric shaped block (stairs, fence, torch, bed, solar panels, wind turbine, cables).
    ShapedBlock(BlockId),
    /// Runtime pixel-extruded 32x32 atlas sprite (`1/16` depth, `alpha >= 128`, edge-merged).
    ExtrudedSprite(u16),
}

#[inline]
const fn is_flat_or_cross_placeable(block_id: BlockId) -> bool {
    block_id.is_flower()
        || block_id.is_farmland_crop()
        || matches!(
            block_id,
            BlockId::TALL_GRASS
                | BlockId::SEAGRASS
                | BlockId::SUGAR_CANE
                | BlockId::DRIPSTONE
                | BlockId::GLOW_CRYSTAL
                | BlockId::OAK_DOOR_CLOSED
                | BlockId::LILY_PAD
        )
}

#[inline]
const fn is_shaped_volumetric_block(block_id: BlockId) -> bool {
    block_id.0 == BlockId::TORCH.0
        || block_id.is_stairs()
        || block_id.0 == BlockId::OAK_FENCE.0
        || block_id.0 == BlockId::BED.0
        || block_id.is_solar_panel()
        || block_id.0 == BlockId::WIND_TURBINE.0
        || block_id.is_cable()
        || block_id.0 == BlockId::STORAGE_CABLE.0
}

pub fn classify_display_preset(def: &ItemDef) -> DisplayPreset {
    if def.id == ItemId::TORCH {
        return DisplayPreset::Torch;
    }
    if def.id == ItemId::BOW {
        return DisplayPreset::Bow;
    }
    if FishingRodKind::from_item(def.id).is_some() {
        return DisplayPreset::FishingRod;
    }
    if def.tool_type.is_some() || matches!(def.id, ItemId::STICK | ItemId::BONE) {
        return DisplayPreset::Handheld;
    }
    if def.id == ItemId::MINERS_LANTERN {
        return DisplayPreset::Generated;
    }
    if let Some(block_id) = def.placeable_block {
        if is_flat_or_cross_placeable(block_id) {
            DisplayPreset::Generated
        } else {
            DisplayPreset::Block
        }
    } else {
        DisplayPreset::Generated
    }
}

#[inline]
pub const fn is_emissive_item(item_id: ItemId) -> bool {
    matches!(
        item_id,
        ItemId::TORCH
            | ItemId::GLOW_CRYSTAL
            | ItemId::SEA_LANTERN
            | ItemId::LAVA_BUCKET
            | ItemId::MINERS_LANTERN
            | ItemId::JACK_O_LANTERN
            | ItemId::ELECTRIC_LAMP
    )
}

pub fn classify_item_model(def: &ItemDef) -> ItemModelKind {
    // Miner's Lantern places a Sea Lantern block, but its item form is the lantern sprite (tile 568).
    if def.id == ItemId::MINERS_LANTERN {
        return ItemModelKind::ExtrudedSprite(def.icon_tile as u16);
    }
    if let Some(block_id) = def.placeable_block {
        if is_flat_or_cross_placeable(block_id) {
            ItemModelKind::ExtrudedSprite(def.icon_tile as u16)
        } else if is_shaped_volumetric_block(block_id) {
            ItemModelKind::ShapedBlock(block_id)
        } else {
            ItemModelKind::FullBlock(block_id)
        }
    } else {
        ItemModelKind::ExtrudedSprite(def.icon_tile as u16)
    }
}

pub fn extrude_sprite_tile(atlas: &TextureAtlas, tile_id: u16) -> (Vec<VoxelVertex>, Vec<u32>) {
    let tile_size = TILE_SIZE as usize;
    let tile_px_x = (tile_id as u32 % ATLAS_TILES_PER_ROW) * TILE_SIZE;
    let tile_px_y = (tile_id as u32 / ATLAS_TILES_PER_ROW) * TILE_SIZE;

    let mut opaque = [[false; 32]; 32];
    let mut any_opaque = false;
    for py in 0..tile_size {
        for px in 0..tile_size {
            let alpha = atlas
                .image
                .get_pixel(tile_px_x + px as u32, tile_px_y + py as u32)[3];
            if alpha >= 128 {
                opaque[py][px] = true;
                any_opaque = true;
            }
        }
    }

    if !any_opaque {
        return (Vec::new(), Vec::new());
    }

    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let w = ATLAS_WIDTH as f32;
    let h = ATLAS_HEIGHT as f32;
    let eps = 0.02_f32;
    let z0 = -1.0_f32 / 32.0;
    let z1 = 1.0_f32 / 32.0;
    let default_light = [1.0_f32, 0.0_f32];

    let push_quad = |verts: &mut Vec<VoxelVertex>,
                     idxs: &mut Vec<u32>,
                     positions: [[f32; 3]; 4],
                     uvs: [[f32; 2]; 4],
                     normal: [f32; 3],
                     ao: f32| {
        let base = verts.len() as u32;
        for i in 0..4 {
            verts.push(VoxelVertex {
                position: positions[i],
                uv: uvs[i],
                normal,
                ao,
                light: default_light,
            });
        }
        idxs.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
    };

    // 1. Front (+Z) and Back (-Z) faces via 2D greedy rectangle merging
    let mut visited = [[false; 32]; 32];
    for py in 0..tile_size {
        for px in 0..tile_size {
            if !opaque[py][px] || visited[py][px] {
                continue;
            }

            let mut rw = 1;
            while px + rw < tile_size && opaque[py][px + rw] && !visited[py][px + rw] {
                rw += 1;
            }

            let mut rh = 1;
            'rows: while py + rh < tile_size {
                for dx in 0..rw {
                    if !opaque[py + rh][px + dx] || visited[py + rh][px + dx] {
                        break 'rows;
                    }
                }
                rh += 1;
            }

            for dy in 0..rh {
                for dx in 0..rw {
                    visited[py + dy][px + dx] = true;
                }
            }

            let x0 = -0.5 + (px as f32) / 32.0;
            let x1 = -0.5 + ((px + rw) as f32) / 32.0;
            let y1 = 0.5 - (py as f32) / 32.0;
            let y0 = 0.5 - ((py + rh) as f32) / 32.0;

            let u_min = (tile_px_x as f32 + px as f32 + eps) / w;
            let u_max = (tile_px_x as f32 + (px + rw) as f32 - eps) / w;
            let v_min = (tile_px_y as f32 + py as f32 + eps) / h;
            let v_max = (tile_px_y as f32 + (py + rh) as f32 - eps) / h;

            // Front (+Z)
            push_quad(
                &mut vertices,
                &mut indices,
                [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
                [[u_min, v_max], [u_max, v_max], [u_max, v_min], [u_min, v_min]],
                [0.0, 0.0, 1.0],
                1.0,
            );

            // Back (-Z, un-mirrored horizontally so silhouette & pixel colors match)
            push_quad(
                &mut vertices,
                &mut indices,
                [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
                [[u_max, v_max], [u_min, v_max], [u_min, v_min], [u_max, v_min]],
                [0.0, 0.0, -1.0],
                0.95,
            );
        }
    }

    // 2. Exposed Top (+Y) edges merged along contiguous horizontal runs
    for py in 0..tile_size {
        let mut px = 0;
        while px < tile_size {
            let exposed = opaque[py][px] && (py == 0 || !opaque[py - 1][px]);
            if !exposed {
                px += 1;
                continue;
            }
            let start = px;
            while px < tile_size && opaque[py][px] && (py == 0 || !opaque[py - 1][px]) {
                px += 1;
            }
            let end = px;

            let x0 = -0.5 + (start as f32) / 32.0;
            let x1 = -0.5 + (end as f32) / 32.0;
            let y = 0.5 - (py as f32) / 32.0;

            let u_min = (tile_px_x as f32 + start as f32 + eps) / w;
            let u_max = (tile_px_x as f32 + end as f32 - eps) / w;
            let v_mid = (tile_px_y as f32 + py as f32 + 0.5) / h;

            push_quad(
                &mut vertices,
                &mut indices,
                [[x0, y, z1], [x1, y, z1], [x1, y, z0], [x0, y, z0]],
                [[u_min, v_mid], [u_max, v_mid], [u_max, v_mid], [u_min, v_mid]],
                [0.0, 1.0, 0.0],
                1.0,
            );
        }
    }

    // 3. Exposed Bottom (-Y) edges merged along contiguous horizontal runs
    for py in 0..tile_size {
        let mut px = 0;
        while px < tile_size {
            let exposed = opaque[py][px] && (py + 1 == tile_size || !opaque[py + 1][px]);
            if !exposed {
                px += 1;
                continue;
            }
            let start = px;
            while px < tile_size
                && opaque[py][px]
                && (py + 1 == tile_size || !opaque[py + 1][px])
            {
                px += 1;
            }
            let end = px;

            let x0 = -0.5 + (start as f32) / 32.0;
            let x1 = -0.5 + (end as f32) / 32.0;
            let y = 0.5 - ((py + 1) as f32) / 32.0;

            let u_min = (tile_px_x as f32 + start as f32 + eps) / w;
            let u_max = (tile_px_x as f32 + end as f32 - eps) / w;
            let v_mid = (tile_px_y as f32 + py as f32 + 0.5) / h;

            push_quad(
                &mut vertices,
                &mut indices,
                [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]],
                [[u_min, v_mid], [u_max, v_mid], [u_max, v_mid], [u_min, v_mid]],
                [0.0, -1.0, 0.0],
                0.78,
            );
        }
    }

    // 4. Exposed Right (+X) edges merged along contiguous vertical runs
    for px in 0..tile_size {
        let mut py = 0;
        while py < tile_size {
            let exposed = opaque[py][px] && (px + 1 == tile_size || !opaque[py][px + 1]);
            if !exposed {
                py += 1;
                continue;
            }
            let start = py;
            while py < tile_size
                && opaque[py][px]
                && (px + 1 == tile_size || !opaque[py][px + 1])
            {
                py += 1;
            }
            let end = py;

            let x = -0.5 + ((px + 1) as f32) / 32.0;
            let y1 = 0.5 - (start as f32) / 32.0;
            let y0 = 0.5 - (end as f32) / 32.0;

            let u_mid = (tile_px_x as f32 + px as f32 + 0.5) / w;
            let v_min = (tile_px_y as f32 + start as f32 + eps) / h;
            let v_max = (tile_px_y as f32 + end as f32 - eps) / h;

            push_quad(
                &mut vertices,
                &mut indices,
                [[x, y0, z1], [x, y0, z0], [x, y1, z0], [x, y1, z1]],
                [[u_mid, v_max], [u_mid, v_max], [u_mid, v_min], [u_mid, v_min]],
                [1.0, 0.0, 0.0],
                0.88,
            );
        }
    }

    // 5. Exposed Left (-X) edges merged along contiguous vertical runs
    for px in 0..tile_size {
        let mut py = 0;
        while py < tile_size {
            let exposed = opaque[py][px] && (px == 0 || !opaque[py][px - 1]);
            if !exposed {
                py += 1;
                continue;
            }
            let start = py;
            while py < tile_size && opaque[py][px] && (px == 0 || !opaque[py][px - 1]) {
                py += 1;
            }
            let end = py;

            let x = -0.5 + (px as f32) / 32.0;
            let y1 = 0.5 - (start as f32) / 32.0;
            let y0 = 0.5 - (end as f32) / 32.0;

            let u_mid = (tile_px_x as f32 + px as f32 + 0.5) / w;
            let v_min = (tile_px_y as f32 + start as f32 + eps) / h;
            let v_max = (tile_px_y as f32 + end as f32 - eps) / h;

            push_quad(
                &mut vertices,
                &mut indices,
                [[x, y0, z0], [x, y0, z1], [x, y1, z1], [x, y1, z0]],
                [[u_mid, v_max], [u_mid, v_max], [u_mid, v_min], [u_mid, v_min]],
                [-1.0, 0.0, 0.0],
                0.88,
            );
        }
    }

    (vertices, indices)
}

/// Local-space 3D Item Model stored as separated opaque, cutout, and translucent streams
/// centered around the origin `(0, 0, 0)` within `[-0.5, +0.5]` unit bounds.
#[derive(Debug, Clone)]
pub struct ItemModel {
    pub item_id: ItemId,
    pub kind: ItemModelKind,
    pub display_preset: DisplayPreset,
    pub is_emissive: bool,
    pub opaque_vertices: Vec<VoxelVertex>,
    pub opaque_indices: Vec<u32>,
    pub cutout_vertices: Vec<VoxelVertex>,
    pub cutout_indices: Vec<u32>,
    pub translucent_vertices: Vec<VoxelVertex>,
    pub translucent_indices: Vec<u32>,
}

impl ItemModel {
    pub fn is_empty(&self) -> bool {
        self.opaque_indices.is_empty()
            && self.cutout_indices.is_empty()
            && self.translucent_indices.is_empty()
    }

    pub fn triangle_count(&self) -> usize {
        (self.opaque_indices.len()
            + self.cutout_indices.len()
            + self.translucent_indices.len())
            / 3
    }

    pub fn append_transformed_to_chunk_mesh(
        &self,
        out: &mut ChunkMesh,
        transform: Mat4,
        light: [f32; 2],
    ) {
        let effective_light = if self.is_emissive { [1.0, 1.0] } else { light };
        let linear = Mat3::from_mat4(transform);
        let normal_mat = if linear.determinant().abs() > 1e-12 {
            linear.inverse().transpose()
        } else {
            linear
        };

        append_stream(
            &self.opaque_vertices,
            &self.opaque_indices,
            &mut out.vertices,
            &mut out.indices,
            transform,
            normal_mat,
            effective_light,
        );
        append_stream(
            &self.cutout_vertices,
            &self.cutout_indices,
            &mut out.cutout_vertices,
            &mut out.cutout_indices,
            transform,
            normal_mat,
            effective_light,
        );
        append_stream(
            &self.translucent_vertices,
            &self.translucent_indices,
            &mut out.water_vertices,
            &mut out.water_indices,
            transform,
            normal_mat,
            effective_light,
        );
    }
}

fn append_stream(
    src_verts: &[VoxelVertex],
    src_idxs: &[u32],
    dst_verts: &mut Vec<VoxelVertex>,
    dst_idxs: &mut Vec<u32>,
    transform: Mat4,
    normal_mat: Mat3,
    light: [f32; 2],
) {
    if src_idxs.is_empty() {
        return;
    }
    let base = dst_verts.len() as u32;
    dst_verts.reserve(src_verts.len());
    dst_idxs.reserve(src_idxs.len());
    for v in src_verts {
        let p = transform.transform_point3(Vec3::from(v.position));
        let n = (normal_mat * Vec3::from(v.normal)).normalize_or_zero();
        dst_verts.push(VoxelVertex {
            position: [p.x, p.y, p.z],
            uv: v.uv,
            normal: [n.x, n.y, n.z],
            ao: v.ao,
            light,
        });
    }
    dst_idxs.extend(src_idxs.iter().map(|&i| i + base));
}

fn build_full_block_geometry(
    block_registry: &BlockRegistry,
    block_id: BlockId,
    default_light: [f32; 2],
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);

    for dir in Direction::ALL {
        let tile_id = block_registry.get_texture(block_id, dir);
        let [u_min, v_min, u_max, v_max] = TextureAtlas::get_uv_bounds(tile_id);
        let uvs = [
            [u_min, v_max],
            [u_max, v_max],
            [u_max, v_min],
            [u_min, v_min],
        ];
        let normal = dir.normal_f32();
        let (positions, ao) = match dir {
            Direction::PosY => (
                [
                    [-0.5, 0.5, 0.5],
                    [0.5, 0.5, 0.5],
                    [0.5, 0.5, -0.5],
                    [-0.5, 0.5, -0.5],
                ],
                1.0_f32,
            ),
            Direction::NegY => (
                [
                    [-0.5, -0.5, -0.5],
                    [0.5, -0.5, -0.5],
                    [0.5, -0.5, 0.5],
                    [-0.5, -0.5, 0.5],
                ],
                0.75_f32,
            ),
            Direction::PosZ => (
                [
                    [-0.5, -0.5, 0.5],
                    [0.5, -0.5, 0.5],
                    [0.5, 0.5, 0.5],
                    [-0.5, 0.5, 0.5],
                ],
                0.92_f32,
            ),
            Direction::NegZ => (
                [
                    [0.5, -0.5, -0.5],
                    [-0.5, -0.5, -0.5],
                    [-0.5, 0.5, -0.5],
                    [0.5, 0.5, -0.5],
                ],
                0.92_f32,
            ),
            Direction::PosX => (
                [
                    [0.5, -0.5, 0.5],
                    [0.5, -0.5, -0.5],
                    [0.5, 0.5, -0.5],
                    [0.5, 0.5, 0.5],
                ],
                0.85_f32,
            ),
            Direction::NegX => (
                [
                    [-0.5, -0.5, -0.5],
                    [-0.5, -0.5, 0.5],
                    [-0.5, 0.5, 0.5],
                    [-0.5, 0.5, -0.5],
                ],
                0.85_f32,
            ),
        };

        let base = vertices.len() as u32;
        for i in 0..4 {
            vertices.push(VoxelVertex {
                position: positions[i],
                uv: uvs[i],
                normal,
                ao,
                light: default_light,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
    }

    (vertices, indices)
}

fn build_item_model_from_def(
    atlas: &TextureAtlas,
    block_registry: &BlockRegistry,
    def: &ItemDef,
) -> ItemModel {
    let kind = classify_item_model(def);
    let display_preset = classify_display_preset(def);
    let is_emissive = is_emissive_item(def.id);
    let default_light = if is_emissive { [1.0, 1.0] } else { [1.0, 0.0] };

    let mut opaque_vertices = Vec::new();
    let mut opaque_indices = Vec::new();
    let mut cutout_vertices = Vec::new();
    let mut cutout_indices = Vec::new();
    let mut translucent_vertices = Vec::new();
    let mut translucent_indices = Vec::new();

    match kind {
        ItemModelKind::ExtrudedSprite(tile_id) => {
            let (verts, idxs) = extrude_sprite_tile(atlas, tile_id);
            opaque_vertices = verts;
            opaque_indices = idxs;
            if is_emissive {
                for v in &mut opaque_vertices {
                    v.light = default_light;
                }
            }
        }
        ItemModelKind::FullBlock(block_id) => {
            let (verts, idxs) = build_full_block_geometry(block_registry, block_id, default_light);
            if block_id == BlockId::ICE {
                translucent_vertices = verts;
                translucent_indices = idxs;
            } else if block_id == BlockId::GLASS || block_id.is_leaves() {
                cutout_vertices = verts;
                cutout_indices = idxs;
            } else {
                opaque_vertices = verts;
                opaque_indices = idxs;
            }
        }
        ItemModelKind::ShapedBlock(block_id) => {
            if block_id == BlockId::TORCH {
                let (mut verts, idxs) = extrude_sprite_tile(atlas, def.icon_tile as u16);
                for v in &mut verts {
                    v.light = default_light;
                }
                opaque_vertices = verts;
                opaque_indices = idxs;
            } else {
                let (verts, idxs) =
                    build_full_block_geometry(block_registry, block_id, default_light);
                opaque_vertices = verts;
                opaque_indices = idxs;
            }
        }
    }

    ItemModel {
        item_id: def.id,
        kind,
        display_preset,
        is_emissive,
        opaque_vertices,
        opaque_indices,
        cutout_vertices,
        cutout_indices,
        translucent_vertices,
        translucent_indices,
    }
}

/// Startup-built cache of local-space 3D Item Models keyed by `ItemId`.
#[derive(Debug, Clone)]
pub struct ItemModelCache {
    models: Vec<Option<ItemModel>>,
}

impl ItemModelCache {
    pub fn build(
        atlas: &TextureAtlas,
        block_registry: &BlockRegistry,
        item_registry: &ItemRegistry,
    ) -> Self {
        let all_items = item_registry.all_items();
        let max_id = all_items.iter().map(|d| d.id.0 as usize).max().unwrap_or(0);
        let mut models = vec![None; max_id + 1];
        for def in all_items {
            let model = build_item_model_from_def(atlas, block_registry, def);
            models[def.id.0 as usize] = Some(model);
        }
        Self { models }
    }

    pub fn get(&self, item_id: ItemId) -> Option<&ItemModel> {
        self.models.get(item_id.0 as usize).and_then(|m| m.as_ref())
    }

    pub fn len(&self) -> usize {
        self.models.iter().filter(|m| m.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = &ItemModel> {
        self.models.iter().filter_map(|m| m.as_ref())
    }
}

static DEFAULT_ITEM_MODEL_CACHE: std::sync::OnceLock<ItemModelCache> = std::sync::OnceLock::new();

pub(crate) fn default_item_model_cache() -> &'static ItemModelCache {
    DEFAULT_ITEM_MODEL_CACHE.get_or_init(|| {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        ItemModelCache::build(&atlas, &block_reg, &item_reg)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use blockgame_core::item::ItemRegistry;
    use image::Rgba;
    use std::collections::HashSet;

    fn assert_mat4_finite(m: Mat4, label: &str) {
        for col in m.to_cols_array_2d() {
            for val in col {
                assert!(val.is_finite(), "{} contains non-finite value: {}", label, val);
            }
        }
        assert!(
            m.determinant().abs() > 1e-6,
            "{} must be non-singular, det={}",
            label,
            m.determinant()
        );
    }

    #[test]
    fn test_display_presets_emissive_and_model_classification() {
        // 1. All 6 presets produce distinct, finite, invertible first_person, third_person, and ground transforms
        let mut seen_fp = Vec::new();
        let mut seen_tp = Vec::new();
        let mut seen_ground = Vec::new();
        for preset in DisplayPreset::ALL {
            let t = preset.transforms();
            assert_mat4_finite(t.first_person, "first_person");
            assert_mat4_finite(t.third_person, "third_person");
            assert_mat4_finite(t.ground, "ground");
            assert!(
                !seen_fp.contains(&t.first_person),
                "Preset {:?} shares duplicate first_person transform",
                preset
            );
            assert!(
                !seen_tp.contains(&t.third_person),
                "Preset {:?} shares duplicate third_person transform",
                preset
            );
            assert!(
                !seen_ground.contains(&t.ground),
                "Preset {:?} shares duplicate ground transform",
                preset
            );
            seen_fp.push(t.first_person);
            seen_tp.push(t.third_person);
            seen_ground.push(t.ground);
        }

        // 2. Display preset classification across all registered items
        let reg = ItemRegistry::new();
        let mut observed_presets = HashSet::new();
        for def in reg.all_items() {
            observed_presets.insert(classify_display_preset(def));
        }
        assert_eq!(
            observed_presets.len(),
            6,
            "All 6 display presets must be used across registered items"
        );

        // Spot-check canonical items per preset
        assert_eq!(
            classify_display_preset(reg.get(ItemId::STONE).unwrap()),
            DisplayPreset::Block
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::DIAMOND_PICKAXE).unwrap()),
            DisplayPreset::Handheld
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::SUNBLADE).unwrap()),
            DisplayPreset::Handheld
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::VANGUARD_BLADE).unwrap()),
            DisplayPreset::Handheld
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::STICK).unwrap()),
            DisplayPreset::Handheld
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::BONE).unwrap()),
            DisplayPreset::Handheld
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::IRON_FISHING_ROD).unwrap()),
            DisplayPreset::FishingRod
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::BOW).unwrap()),
            DisplayPreset::Bow
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::TORCH).unwrap()),
            DisplayPreset::Torch
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::MINERS_LANTERN).unwrap()),
            DisplayPreset::Generated
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::POPPY).unwrap()),
            DisplayPreset::Generated
        );
        assert_eq!(
            classify_display_preset(reg.get(ItemId::APPLE).unwrap()),
            DisplayPreset::Generated
        );

        // 3. Emissive item classification
        let expected_emissive = [
            ItemId::TORCH,
            ItemId::GLOW_CRYSTAL,
            ItemId::SEA_LANTERN,
            ItemId::LAVA_BUCKET,
            ItemId::MINERS_LANTERN,
            ItemId::JACK_O_LANTERN,
            ItemId::ELECTRIC_LAMP,
        ];
        for id in expected_emissive {
            assert!(is_emissive_item(id), "{:?} must be emissive", id);
        }
        for def in reg.all_items() {
            assert_eq!(
                is_emissive_item(def.id),
                expected_emissive.contains(&def.id),
                "Unexpected emissive state for {}",
                def.display_name
            );
        }

        // 4. Miner's Lantern overrides placeable_block=SEA_LANTERN to ExtrudedSprite(568)
        assert_eq!(
            classify_item_model(reg.get(ItemId::MINERS_LANTERN).unwrap()),
            ItemModelKind::ExtrudedSprite(568)
        );
        assert_eq!(
            classify_item_model(reg.get(ItemId::SEA_LANTERN).unwrap()),
            ItemModelKind::FullBlock(BlockId::SEA_LANTERN)
        );
        assert_eq!(
            classify_item_model(reg.get(ItemId::OAK_STAIRS).unwrap()),
            ItemModelKind::ShapedBlock(BlockId::OAK_STAIRS)
        );
        assert_eq!(
            classify_item_model(reg.get(ItemId::TORCH).unwrap()),
            ItemModelKind::ShapedBlock(BlockId::TORCH)
        );
        assert_eq!(
            classify_item_model(reg.get(ItemId::OAK_DOOR).unwrap()),
            ItemModelKind::ExtrudedSprite(316)
        );
    }

    #[test]
    fn test_extrude_sprite_alpha_cutoff_depth_merging_and_uv_bleed() {
        let mut atlas = TextureAtlas::new();
        let tile_id = 14u16;
        // Paint a 2x2 opaque block at (10..=11, 10..=11) with alpha 128 and 255,
        // and an adjacent pixel at (12, 10) with alpha 127 (must be excluded!).
        atlas.paint_tile(tile_id, |px, py| {
            if (10..=11).contains(&px) && (10..=11).contains(&py) {
                let alpha = if px == 10 && py == 10 { 128 } else { 255 };
                Rgba([200, 100, 50, alpha])
            } else if px == 12 && py == 10 {
                Rgba([255, 0, 255, 127])
            } else {
                Rgba([0, 0, 0, 0])
            }
        });

        let (verts, idxs) = extrude_sprite_tile(&atlas, tile_id);
        // 2x2 opaque rectangle merges cleanly into 6 faces (front, back, top, bottom, left, right): 24 verts, 36 indices
        assert_eq!(verts.len(), 24, "Expected merged 2x2 cube of 6 quads (24 verts)");
        assert_eq!(idxs.len(), 36, "Expected 12 triangles (36 indices)");

        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut min_z = f32::MAX;
        let mut max_z = f32::MIN;
        for v in &verts {
            min_x = min_x.min(v.position[0]);
            max_x = max_x.max(v.position[0]);
            min_z = min_z.min(v.position[2]);
            max_z = max_z.max(v.position[2]);

            // Every vertex UV must land strictly inside an opaque (>=128) texel
            let tx = (v.uv[0] * ATLAS_WIDTH as f32).floor() as u32;
            let ty = (v.uv[1] * ATLAS_HEIGHT as f32).floor() as u32;
            let pixel = atlas.image.get_pixel(tx, ty);
            assert!(
                pixel[3] >= 128,
                "UV bleed detected at texel ({}, {}) with alpha {}",
                tx,
                ty,
                pixel[3]
            );
        }

        // 2 pixels wide = 2/32 = 1/16; depth = 1/16 (z in [-1/32, +1/32])
        assert!((max_x - min_x - (2.0 / 32.0)).abs() < 1e-6);
        assert!((min_z + 1.0 / 32.0).abs() < 1e-6);
        assert!((max_z - 1.0 / 32.0).abs() < 1e-6);
        assert!((max_z - min_z - (1.0 / 16.0)).abs() < 1e-6);

        // Every triangle has outward CCW winding matching its vertex normal and outward from shape center
        let shape_center = Vec3::new(-0.5 + 11.0 / 32.0, 0.5 - 11.0 / 32.0, 0.0);
        for tri in idxs.chunks_exact(3) {
            let v0 = verts[tri[0] as usize];
            let v1 = verts[tri[1] as usize];
            let v2 = verts[tri[2] as usize];
            let p0 = Vec3::from(v0.position);
            let p1 = Vec3::from(v1.position);
            let p2 = Vec3::from(v2.position);
            let n = (p1 - p0).cross(p2 - p0);
            let vn = Vec3::from(v0.normal);
            assert!(n.dot(vn) > 0.0, "Triangle winding must match vertex normal");
            let tri_center = (p0 + p1 + p2) / 3.0;
            assert!(
                n.dot(tri_center - shape_center) > 0.0,
                "Triangle must face outward from extruded volume"
            );
        }
    }

    fn verify_stream_geometry(
        verts: &[VoxelVertex],
        idxs: &[u32],
        label: &str,
        atlas: Option<&TextureAtlas>,
        expected_tile: Option<u16>,
    ) {
        assert_eq!(idxs.len() % 3, 0, "{} index count not divisible by 3", label);
        for &idx in idxs {
            assert!((idx as usize) < verts.len(), "{} index out of bounds", label);
        }
        for v in verts {
            for c in v.position.iter().chain(v.uv.iter()).chain(v.normal.iter()) {
                assert!(c.is_finite(), "{} contains non-finite float", label);
            }
            assert!(
                v.uv[0] >= 0.0 && v.uv[0] <= 1.0 && v.uv[1] >= 0.0 && v.uv[1] <= 1.0,
                "{} UV out of [0,1] bounds: {:?}",
                label,
                v.uv
            );
            if let Some(tile_id) = expected_tile {
                let col = (tile_id as u32 % ATLAS_TILES_PER_ROW) as f32;
                let row = (tile_id as u32 / ATLAS_TILES_PER_ROW) as f32;
                let u_lo = col / 16.0;
                let u_hi = (col + 1.0) / 16.0;
                let v_lo = row / 64.0;
                let v_hi = (row + 1.0) / 64.0;
                assert!(
                    v.uv[0] >= u_lo && v.uv[0] <= u_hi && v.uv[1] >= v_lo && v.uv[1] <= v_hi,
                    "{} UV {:?} outside tile {} bounds [{}, {}] x [{}, {}]",
                    label,
                    v.uv,
                    tile_id,
                    u_lo,
                    u_hi,
                    v_lo,
                    v_hi
                );
            }
            if let Some(a) = atlas {
                let tx = ((v.uv[0] * ATLAS_WIDTH as f32).floor() as u32).min(ATLAS_WIDTH - 1);
                let ty = ((v.uv[1] * ATLAS_HEIGHT as f32).floor() as u32).min(ATLAS_HEIGHT - 1);
                let px = a.image.get_pixel(tx, ty);
                assert!(
                    px[3] >= 128,
                    "{} extruded vertex UV {:?} hit alpha {} at ({}, {})",
                    label,
                    v.uv,
                    px[3],
                    tx,
                    ty
                );
            }
        }
        for tri in idxs.chunks_exact(3) {
            let v0 = verts[tri[0] as usize];
            let v1 = verts[tri[1] as usize];
            let v2 = verts[tri[2] as usize];
            let p0 = Vec3::from(v0.position);
            let p1 = Vec3::from(v1.position);
            let p2 = Vec3::from(v2.position);
            let n = (p1 - p0).cross(p2 - p0);
            let vn = Vec3::from(v0.normal);
            assert!(
                n.dot(vn) > 0.0,
                "{} triangle has inward winding: geometric {:?}, vertex {:?}",
                label,
                n,
                vn
            );
        }
    }

    #[test]
    fn test_item_model_cache_full_catalog_and_stream_routing() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        assert!(cache.get(ItemId::EMPTY).is_none());
        let all_items = item_reg.all_items();
        assert_eq!(cache.len(), all_items.len());

        // Every registered item produces a valid non-empty model with valid UVs and outward CCW triangles
        for def in &all_items {
            let model = cache
                .get(def.id)
                .unwrap_or_else(|| panic!("Missing cached ItemModel for {}", def.display_name));
            assert!(!model.is_empty(), "Empty ItemModel for {}", def.display_name);

            let (atlas_opt, tile_opt) = match model.kind {
                ItemModelKind::ExtrudedSprite(tile) => (Some(&atlas), Some(tile)),
                ItemModelKind::ShapedBlock(BlockId::TORCH) => (Some(&atlas), Some(def.icon_tile as u16)),
                _ => (None, None),
            };
            verify_stream_geometry(
                &model.opaque_vertices,
                &model.opaque_indices,
                &format!("{} (opaque)", def.display_name),
                atlas_opt,
                tile_opt,
            );
            verify_stream_geometry(
                &model.cutout_vertices,
                &model.cutout_indices,
                &format!("{} (cutout)", def.display_name),
                None,
                None,
            );
            verify_stream_geometry(
                &model.translucent_vertices,
                &model.translucent_indices,
                &format!("{} (translucent)", def.display_name),
                None,
                None,
            );
        }

        // Directional block textures (Grass: top=3, bottom=2, sides=4; Wood Log: top/bot=7, sides=6)
        let grass = cache.get(ItemId::GRASS).unwrap();
        assert_eq!(grass.opaque_vertices.len(), 24);
        assert!(grass.cutout_vertices.is_empty());
        assert!(grass.translucent_vertices.is_empty());
        let top_v = grass
            .opaque_vertices
            .iter()
            .find(|v| v.normal[1] > 0.9)
            .unwrap();
        let bot_v = grass
            .opaque_vertices
            .iter()
            .find(|v| v.normal[1] < -0.9)
            .unwrap();
        let side_v = grass
            .opaque_vertices
            .iter()
            .find(|v| v.normal[2] > 0.9)
            .unwrap();
        let uv_top = TextureAtlas::get_uv_bounds(3);
        let uv_bot = TextureAtlas::get_uv_bounds(2);
        let uv_side = TextureAtlas::get_uv_bounds(4);
        assert!(top_v.uv[0] >= uv_top[0] && top_v.uv[0] <= uv_top[2]);
        assert!(bot_v.uv[0] >= uv_bot[0] && bot_v.uv[0] <= uv_bot[2]);
        assert!(side_v.uv[0] >= uv_side[0] && side_v.uv[0] <= uv_side[2]);

        // Cutout routing: Glass and all 6 Leaf blocks route ONLY to cutout stream
        for id in [
            ItemId::GLASS,
            ItemId::LEAVES,
            ItemId::BIRCH_LEAVES,
            ItemId::SPRUCE_LEAVES,
            ItemId::ACACIA_LEAVES,
            ItemId::JUNGLE_LEAVES,
            ItemId::DARK_OAK_LEAVES,
        ] {
            let m = cache.get(id).unwrap();
            assert!(m.opaque_vertices.is_empty(), "{:?} must not emit opaque", id);
            assert_eq!(m.cutout_vertices.len(), 24, "{:?} must emit 6 cutout faces", id);
            assert!(m.translucent_vertices.is_empty(), "{:?} must not emit translucent", id);
        }

        // Translucent routing: Ice routes ONLY to translucent stream
        let ice = cache.get(ItemId::ICE).unwrap();
        assert!(ice.opaque_vertices.is_empty());
        assert!(ice.cutout_vertices.is_empty());
        assert_eq!(ice.translucent_vertices.len(), 24);

        // Miner's Lantern uses extruded sprite tile 568 with 1/16 depth and is emissive (NOT Sea Lantern cube)
        let lantern = cache.get(ItemId::MINERS_LANTERN).unwrap();
        assert_eq!(lantern.kind, ItemModelKind::ExtrudedSprite(568));
        assert!(lantern.is_emissive);
        assert!(lantern.opaque_vertices.len() > 24);
        let z_span = lantern
            .opaque_vertices
            .iter()
            .map(|v| v.position[2])
            .fold(f32::MIN, f32::max)
            - lantern
                .opaque_vertices
                .iter()
                .map(|v| v.position[2])
                .fold(f32::MAX, f32::min);
        assert!((z_span - 1.0 / 16.0).abs() < 1e-6);

        // Flat/cross-quad placeables route to 1/16-depth extruded sprites
        for id in [
            ItemId::POPPY,
            ItemId::DANDELION,
            ItemId::TALL_GRASS,
            ItemId::SEAGRASS,
            ItemId::SUGAR_CANE,
            ItemId::DRIPSTONE,
            ItemId::GLOW_CRYSTAL,
            ItemId::OAK_DOOR,
            ItemId::LILY_PAD,
        ] {
            let m = cache.get(id).unwrap();
            assert!(
                matches!(m.kind, ItemModelKind::ExtrudedSprite(_)),
                "{:?} must be ExtrudedSprite",
                id
            );
            let span = m
                .opaque_vertices
                .iter()
                .map(|v| v.position[2])
                .fold(f32::MIN, f32::max)
                - m.opaque_vertices
                    .iter()
                    .map(|v| v.position[2])
                    .fold(f32::MAX, f32::min);
            assert!(
                (span - 1.0 / 16.0).abs() < 1e-6,
                "{:?} extruded z-span must be 1/16, got {}",
                id,
                span
            );
        }

        // Shaped blocks classify cleanly with non-empty placeholder geometry
        for id in [
            ItemId::TORCH,
            ItemId::OAK_STAIRS,
            ItemId::COBBLESTONE_STAIRS,
            ItemId::BRICK_STAIRS,
            ItemId::OAK_FENCE,
            ItemId::BED,
            ItemId::SOLAR_PANEL,
            ItemId::ADVANCED_SOLAR_PANEL,
            ItemId::WIND_TURBINE,
            ItemId::COPPER_CABLE,
            ItemId::GOLD_CABLE,
            ItemId::DIAMOND_CABLE,
            ItemId::STORAGE_CABLE,
        ] {
            let m = cache.get(id).unwrap();
            assert!(
                matches!(m.kind, ItemModelKind::ShapedBlock(_)),
                "{:?} must classify as ShapedBlock",
                id
            );
            assert!(!m.is_empty());
        }
    }
}
