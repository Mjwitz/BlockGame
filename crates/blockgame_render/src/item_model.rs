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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShapedBlockKind {
    Torch,
    Stairs,
    OakFence,
    Bed,
    SolarPanel,
    WindTurbine,
    Cable,
    StorageCable,
}

impl ShapedBlockKind {
    #[inline]
    const fn from_block(block_id: BlockId) -> Option<Self> {
        if block_id.0 == BlockId::TORCH.0 {
            Some(Self::Torch)
        } else if block_id.is_stairs() {
            Some(Self::Stairs)
        } else if block_id.0 == BlockId::OAK_FENCE.0 {
            Some(Self::OakFence)
        } else if block_id.0 == BlockId::BED.0 {
            Some(Self::Bed)
        } else if block_id.is_solar_panel() {
            Some(Self::SolarPanel)
        } else if block_id.0 == BlockId::WIND_TURBINE.0 {
            Some(Self::WindTurbine)
        } else if block_id.is_cable() {
            Some(Self::Cable)
        } else if block_id.0 == BlockId::STORAGE_CABLE.0 {
            Some(Self::StorageCable)
        } else {
            None
        }
    }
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
        } else if ShapedBlockKind::from_block(block_id).is_some() {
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

fn append_local_quad(
    vertices: &mut Vec<VoxelVertex>,
    indices: &mut Vec<u32>,
    positions: [[f32; 3]; 4],
    uv_bounds: [f32; 4],
    normal: [f32; 3],
    ao: f32,
    light: [f32; 2],
) {
    let [u_min, v_min, u_max, v_max] = uv_bounds;
    let uvs = [
        [u_min, v_max],
        [u_max, v_max],
        [u_max, v_min],
        [u_min, v_min],
    ];
    let base = vertices.len() as u32;
    for i in 0..4 {
        vertices.push(VoxelVertex {
            position: positions[i],
            uv: uvs[i],
            normal,
            ao,
            light,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
}

fn append_local_box_with_uvs<F>(
    vertices: &mut Vec<VoxelVertex>,
    indices: &mut Vec<u32>,
    min: [f32; 3],
    max: [f32; 3],
    light: [f32; 2],
    mut face_uv_bounds: F,
) where
    F: FnMut(Direction) -> [f32; 4],
{
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;

    for dir in Direction::ALL {
        let uv_bounds = face_uv_bounds(dir);
        let normal = dir.normal_f32();
        let (positions, ao) = match dir {
            Direction::PosY => (
                [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
                1.0_f32,
            ),
            Direction::NegY => (
                [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
                0.75_f32,
            ),
            Direction::PosZ => (
                [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
                0.92_f32,
            ),
            Direction::NegZ => (
                [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
                0.92_f32,
            ),
            Direction::PosX => (
                [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
                0.85_f32,
            ),
            Direction::NegX => (
                [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
                0.85_f32,
            ),
        };
        append_local_quad(vertices, indices, positions, uv_bounds, normal, ao, light);
    }
}

fn append_local_box<F>(
    vertices: &mut Vec<VoxelVertex>,
    indices: &mut Vec<u32>,
    min: [f32; 3],
    max: [f32; 3],
    light: [f32; 2],
    mut face_tile: F,
) where
    F: FnMut(Direction) -> u16,
{
    append_local_box_with_uvs(vertices, indices, min, max, light, |dir| {
        TextureAtlas::get_uv_bounds(face_tile(dir))
    });
}

fn build_full_block_geometry(
    block_registry: &BlockRegistry,
    block_id: BlockId,
    default_light: [f32; 2],
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.5, -0.5, -0.5],
        [0.5, 0.5, 0.5],
        default_light,
        |dir| block_registry.get_texture(block_id, dir),
    );
    (vertices, indices)
}

fn build_stairs_geometry(
    block_registry: &BlockRegistry,
    block_id: BlockId,
    default_light: [f32; 2],
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(48);
    let mut indices = Vec::with_capacity(72);
    // Bottom half slab
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.5, -0.5, -0.5],
        [0.5, 0.0, 0.5],
        default_light,
        |dir| block_registry.get_texture(block_id, dir),
    );
    // Upper back step (descends toward +Z so stairs display their stepped profile)
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.5, 0.0, -0.5],
        [0.5, 0.5, 0.0],
        default_light,
        |dir| block_registry.get_texture(block_id, dir),
    );
    (vertices, indices)
}

fn build_oak_fence_geometry(
    block_registry: &BlockRegistry,
    default_light: [f32; 2],
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(96);
    let mut indices = Vec::with_capacity(144);
    let tile_for = |dir| block_registry.get_texture(BlockId::OAK_FENCE, dir);

    // Two vertical oak posts (4/16 = 0.25 wide, full unit height [-0.5, +0.5])
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.375, -0.5, -0.125],
        [-0.125, 0.5, 0.125],
        default_light,
        tile_for,
    );
    append_local_box(
        &mut vertices,
        &mut indices,
        [0.125, -0.5, -0.125],
        [0.375, 0.5, 0.125],
        default_light,
        tile_for,
    );

    // Upper and lower horizontal connecting rails (2/16 = 0.125 thick, matching mesh/mod.rs heights)
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.5, 0.25, -0.0625],
        [0.5, 0.4375, 0.0625],
        default_light,
        tile_for,
    );
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.5, -0.125, -0.0625],
        [0.5, 0.0625, 0.0625],
        default_light,
        tile_for,
    );

    (vertices, indices)
}

fn tile_sub_uv_bounds(tile_id: u16, px0: f32, py0: f32, px1: f32, py1: f32) -> [f32; 4] {
    let tile_px_x = (tile_id as u32 % ATLAS_TILES_PER_ROW) * TILE_SIZE;
    let tile_px_y = (tile_id as u32 / ATLAS_TILES_PER_ROW) * TILE_SIZE;
    let eps = 0.02_f32;
    [
        (tile_px_x as f32 + px0 + eps) / ATLAS_WIDTH as f32,
        (tile_px_y as f32 + py0 + eps) / ATLAS_HEIGHT as f32,
        (tile_px_x as f32 + px1 - eps) / ATLAS_WIDTH as f32,
        (tile_px_y as f32 + py1 - eps) / ATLAS_HEIGHT as f32,
    ]
}

fn build_torch_geometry(default_light: [f32; 2]) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(72);
    let mut indices = Vec::with_capacity(108);
    let tile = 13u16;

    // 1. Slender wooden shaft (2/16 x 10/16 x 2/16, matching placed world post width)
    let shaft_side = tile_sub_uv_bounds(tile, 14.0, 13.0, 18.0, 32.0);
    let shaft_top = tile_sub_uv_bounds(tile, 14.0, 13.0, 18.0, 17.0);
    let shaft_bot = tile_sub_uv_bounds(tile, 14.0, 28.0, 18.0, 32.0);
    append_local_box_with_uvs(
        &mut vertices,
        &mut indices,
        [-0.0625, -0.5, -0.0625],
        [0.0625, 0.125, 0.0625],
        default_light,
        |dir| match dir {
            Direction::PosY => shaft_top,
            Direction::NegY => shaft_bot,
            _ => shaft_side,
        },
    );

    // 2. Volumetric flame head (3/16 x 9/32 x 3/16) with glowing core on all faces
    let flame_side = tile_sub_uv_bounds(tile, 13.0, 4.0, 19.0, 13.0);
    let flame_top = tile_sub_uv_bounds(tile, 14.0, 4.0, 18.0, 8.0);
    let flame_bot = tile_sub_uv_bounds(tile, 13.0, 9.0, 19.0, 13.0);
    append_local_box_with_uvs(
        &mut vertices,
        &mut indices,
        [-0.09375, 0.125, -0.09375],
        [0.09375, 0.40625, 0.09375],
        default_light,
        |dir| match dir {
            Direction::PosY => flame_top,
            Direction::NegY => flame_bot,
            _ => flame_side,
        },
    );

    // 3. Upper flame tip tongue (2/16 x 2/32 x 2/16)
    let tip_uv = tile_sub_uv_bounds(tile, 14.0, 3.0, 18.0, 5.0);
    let tip_bot = tile_sub_uv_bounds(tile, 14.0, 4.0, 18.0, 6.0);
    append_local_box_with_uvs(
        &mut vertices,
        &mut indices,
        [-0.0625, 0.40625, -0.0625],
        [0.0625, 0.46875, 0.0625],
        default_light,
        |dir| match dir {
            Direction::NegY => tip_bot,
            _ => tip_uv,
        },
    );

    (vertices, indices)
}

fn build_bed_geometry(
    block_registry: &BlockRegistry,
    default_light: [f32; 2],
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(136);
    let mut indices = Vec::with_capacity(204);

    let side_tile = block_registry.get_texture(BlockId::BED, Direction::PosZ); // 318
    let bottom_tile = block_registry.get_texture(BlockId::BED, Direction::NegY); // 10

    let emit_half = |verts: &mut Vec<VoxelVertex>,
                     idxs: &mut Vec<u32>,
                     z0: f32,
                     z1: f32,
                     top_tile: u16,
                     skip_seam: Direction| {
        let [x0, y0, x1, y1] = [-0.25_f32, -0.06_f32, 0.25_f32, 0.18_f32];
        for dir in Direction::ALL {
            if dir == skip_seam {
                continue;
            }
            let tile_id = match dir {
                Direction::PosY => top_tile,
                Direction::NegY => bottom_tile,
                _ => side_tile,
            };
            let normal = dir.normal_f32();
            let (positions, ao) = match dir {
                Direction::PosY => ([[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]], 1.0),
                Direction::NegY => ([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], 0.75),
                Direction::PosZ => ([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], 0.92),
                Direction::NegZ => ([[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]], 0.92),
                Direction::PosX => ([[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], 0.85),
                Direction::NegX => ([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], 0.85),
            };
            append_local_quad(
                verts,
                idxs,
                positions,
                TextureAtlas::get_uv_bounds(tile_id),
                normal,
                ao,
                default_light,
            );
        }
    };

    // Head half (-Z: white pillow & folded sheet top tile 342) and foot half (+Z: red blanket tile 343)
    emit_half(&mut vertices, &mut indices, -0.48, 0.0, 342, Direction::PosZ);
    emit_half(&mut vertices, &mut indices, 0.0, 0.48, 343, Direction::NegZ);

    // 4 outer corner oak legs (tile 10)
    let legs = [
        (-0.25, -0.15, -0.48, -0.38),
        (0.15, 0.25, -0.48, -0.38),
        (-0.25, -0.15, 0.38, 0.48),
        (0.15, 0.25, 0.38, 0.48),
    ];
    for (lx0, lx1, lz0, lz1) in legs {
        append_local_box(
            &mut vertices,
            &mut indices,
            [lx0, -0.18, lz0],
            [lx1, -0.06, lz1],
            default_light,
            |_| bottom_tile,
        );
    }

    (vertices, indices)
}

fn build_solar_panel_geometry(
    block_registry: &BlockRegistry,
    block_id: BlockId,
    default_light: [f32; 2],
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(48);
    let mut indices = Vec::with_capacity(72);

    let top_tile = block_registry.get_texture(block_id, Direction::PosY);
    let base_tile = block_registry.get_texture(block_id, Direction::NegY);
    let side_tile = block_registry.get_texture(block_id, Direction::PosZ);

    // Centered vertically around y = 0 (total world height 0.38 -> y in [-0.19, +0.19])
    // 1. Support pedestal base (0.30..0.70 horizontally, 0.00..0.22 vertically)
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.20, -0.19, -0.20],
        [0.20, 0.03, 0.20],
        default_light,
        |dir| match dir {
            Direction::PosY | Direction::NegY => base_tile,
            _ => side_tile,
        },
    );

    // 2. Slim photovoltaic collector slab on top (0.03..0.97 horizontally, 0.22..0.38 vertically)
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.47, 0.03, -0.47],
        [0.47, 0.19, 0.47],
        default_light,
        |dir| match dir {
            Direction::PosY => top_tile,
            Direction::NegY => base_tile,
            _ => side_tile,
        },
    );

    (vertices, indices)
}

fn build_wind_turbine_geometry(
    block_registry: &BlockRegistry,
    default_light: [f32; 2],
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(288);
    let mut indices = Vec::with_capacity(432);

    let hub_tile = block_registry.get_texture(BlockId::WIND_TURBINE, Direction::PosZ); // 415
    let alloy_tile = block_registry.get_texture(BlockId::WIND_TURBINE, Direction::PosY); // 416
    let base_tile = block_registry.get_texture(BlockId::WIND_TURBINE, Direction::NegY); // 425
    let plinth_side_tile = 414u16;
    let copper_tile = 410u16;

    // 1. Base plinth (centered at bottom y in [-0.48, -0.38])
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.20, -0.48, -0.20],
        [0.20, -0.38, 0.20],
        default_light,
        |dir| match dir {
            Direction::PosY => base_tile,
            Direction::NegY => copper_tile,
            _ => plinth_side_tile,
        },
    );

    // 2. Copper power output collar
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.11, -0.38, -0.11],
        [0.11, -0.31, 0.11],
        default_light,
        |dir| match dir {
            Direction::PosY => base_tile,
            _ => copper_tile,
        },
    );

    // 3. Tapered two-stage steel mast (lower [-0.31, -0.06], upper [-0.06, 0.14])
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.075, -0.31, -0.075],
        [0.075, -0.06, 0.075],
        default_light,
        |dir| match dir {
            Direction::NegY => base_tile,
            _ => alloy_tile,
        },
    );
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.055, -0.06, -0.055],
        [0.055, 0.14, 0.055],
        default_light,
        |dir| match dir {
            Direction::NegY => base_tile,
            _ => alloy_tile,
        },
    );

    // 4. Aerodynamic nacelle housing oriented toward +Z
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.10, 0.11, -0.18],
        [0.10, 0.25, 0.14],
        default_light,
        |dir| match dir {
            Direction::PosZ => hub_tile,
            Direction::NegY => base_tile,
            _ => alloy_tile,
        },
    );

    // 5. Central nose spinner hub (+Z front of nacelle)
    let hub_cy = 0.18_f32;
    let hub_cz = 0.18_f32;
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.055, hub_cy - 0.055, 0.14],
        [0.055, hub_cy + 0.055, 0.22],
        default_light,
        |_| hub_tile,
    );

    // 6. Three 120-degree-spaced aerodynamic rotor blades around (0.0, hub_cy, hub_cz)
    let blade_uv = TextureAtlas::get_uv_bounds(alloy_tile);
    let append_rot_box = |verts: &mut Vec<VoxelVertex>,
                          idxs: &mut Vec<u32>,
                          angle: f32,
                          min: [f32; 3],
                          max: [f32; 3]| {
        let cos_a = angle.cos();
        let sin_a = angle.sin();
        let xform = |lx: f32, ly: f32, lz: f32| -> [f32; 3] {
            [
                lx * cos_a - ly * sin_a,
                hub_cy + lx * sin_a + ly * cos_a,
                hub_cz + lz,
            ]
        };
        let xform_n = |nx: f32, ny: f32, nz: f32| -> [f32; 3] {
            [nx * cos_a - ny * sin_a, nx * sin_a + ny * cos_a, nz]
        };
        let [lx0, ly0, lz0] = min;
        let [lx1, ly1, lz1] = max;
        let faces = [
            (
                xform_n(0.0, 0.0, 1.0),
                [
                    xform(lx0, ly0, lz1),
                    xform(lx1, ly0, lz1),
                    xform(lx1, ly1, lz1),
                    xform(lx0, ly1, lz1),
                ],
                0.92_f32,
            ),
            (
                xform_n(0.0, 0.0, -1.0),
                [
                    xform(lx1, ly0, lz0),
                    xform(lx0, ly0, lz0),
                    xform(lx0, ly1, lz0),
                    xform(lx1, ly1, lz0),
                ],
                0.92_f32,
            ),
            (
                xform_n(1.0, 0.0, 0.0),
                [
                    xform(lx1, ly0, lz1),
                    xform(lx1, ly0, lz0),
                    xform(lx1, ly1, lz0),
                    xform(lx1, ly1, lz1),
                ],
                0.85_f32,
            ),
            (
                xform_n(-1.0, 0.0, 0.0),
                [
                    xform(lx0, ly0, lz0),
                    xform(lx0, ly0, lz1),
                    xform(lx0, ly1, lz1),
                    xform(lx0, ly1, lz0),
                ],
                0.85_f32,
            ),
            (
                xform_n(0.0, 1.0, 0.0),
                [
                    xform(lx0, ly1, lz1),
                    xform(lx1, ly1, lz1),
                    xform(lx1, ly1, lz0),
                    xform(lx0, ly1, lz0),
                ],
                1.0_f32,
            ),
            (
                xform_n(0.0, -1.0, 0.0),
                [
                    xform(lx0, ly0, lz0),
                    xform(lx1, ly0, lz0),
                    xform(lx1, ly0, lz1),
                    xform(lx0, ly0, lz1),
                ],
                0.75_f32,
            ),
        ];
        for (normal, positions, ao) in faces {
            append_local_quad(verts, idxs, positions, blade_uv, normal, ao, default_light);
        }
    };

    for b in 0..3 {
        let angle = (b as f32) * (std::f32::consts::TAU / 3.0);
        // Inner root blade segment
        append_rot_box(
            &mut vertices,
            &mut indices,
            angle,
            [-0.036, 0.045, -0.015],
            [0.036, 0.18, 0.015],
        );
        // Tapered outer blade tip
        append_rot_box(
            &mut vertices,
            &mut indices,
            angle,
            [-0.024, 0.18, -0.012],
            [0.024, 0.30, 0.012],
        );
    }

    (vertices, indices)
}

fn build_cable_geometry(
    block_registry: &BlockRegistry,
    block_id: BlockId,
    hub_half: f32,
    arm_half: f32,
    default_light: [f32; 2],
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(72);
    let mut indices = Vec::with_capacity(108);
    let tile_for = |dir| block_registry.get_texture(block_id, dir);

    // Central junction hub
    append_local_box(
        &mut vertices,
        &mut indices,
        [-hub_half, -hub_half, -hub_half],
        [hub_half, hub_half, hub_half],
        default_light,
        tile_for,
    );
    // Left and right conduit arms spanning [-0.5, +0.5] along X
    append_local_box(
        &mut vertices,
        &mut indices,
        [-0.5, -arm_half, -arm_half],
        [-hub_half, arm_half, arm_half],
        default_light,
        tile_for,
    );
    append_local_box(
        &mut vertices,
        &mut indices,
        [hub_half, -arm_half, -arm_half],
        [0.5, arm_half, arm_half],
        default_light,
        tile_for,
    );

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
            let (verts, idxs) = match ShapedBlockKind::from_block(block_id) {
                Some(ShapedBlockKind::Torch) => build_torch_geometry(default_light),
                Some(ShapedBlockKind::Stairs) => {
                    build_stairs_geometry(block_registry, block_id, default_light)
                }
                Some(ShapedBlockKind::OakFence) => {
                    build_oak_fence_geometry(block_registry, default_light)
                }
                Some(ShapedBlockKind::Bed) => build_bed_geometry(block_registry, default_light),
                Some(ShapedBlockKind::SolarPanel) => {
                    build_solar_panel_geometry(block_registry, block_id, default_light)
                }
                Some(ShapedBlockKind::WindTurbine) => {
                    build_wind_turbine_geometry(block_registry, default_light)
                }
                Some(ShapedBlockKind::Cable) => {
                    build_cable_geometry(block_registry, block_id, 0.14, 0.10, default_light)
                }
                Some(ShapedBlockKind::StorageCable) => {
                    build_cable_geometry(block_registry, block_id, 0.13, 0.09, default_light)
                }
                None => build_full_block_geometry(block_registry, block_id, default_light),
            };
            opaque_vertices = verts;
            opaque_indices = idxs;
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

fn default_item_model_cache() -> &'static ItemModelCache {
    DEFAULT_ITEM_MODEL_CACHE.get_or_init(|| {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        ItemModelCache::build(&atlas, &block_reg, &item_reg)
    })
}

pub(crate) fn with_item_model_cache_for_items<I, R, F>(
    item_ids: I,
    item_registry: &ItemRegistry,
    build: F,
) -> R
where
    I: IntoIterator<Item = ItemId>,
    F: FnOnce(&ItemModelCache) -> R,
{
    let default_cache = default_item_model_cache();
    let needs_custom_cache = item_ids.into_iter().any(|id| {
        id != ItemId::EMPTY
            && default_cache.get(id).is_none()
            && item_registry.get(id).is_some()
    });
    if needs_custom_cache {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let custom_cache = ItemModelCache::build(&atlas, &block_reg, item_registry);
        build(&custom_cache)
    } else {
        build(default_cache)
    }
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
            ItemId::BLUE_ORCHID,
            ItemId::ALLIUM,
            ItemId::ORANGE_TULIP,
            ItemId::PINK_TULIP,
            ItemId::OXEYE_DAISY,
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
            assert_eq!(m.display_preset, DisplayPreset::Generated);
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

        for crop_block in [
            BlockId::WHEAT_0,
            BlockId::WHEAT_3,
            BlockId::CARROTS_0,
            BlockId::POTATOES_0,
            BlockId::TOMATOES_0,
            BlockId::MELON_STEM_0,
            BlockId::PUMPKIN_STEM_0,
        ] {
            let synth = ItemDef {
                id: ItemId::WHEAT_SEEDS,
                name: "test:crop",
                display_name: "Test Crop",
                max_stack: 64,
                placeable_block: Some(crop_block),
                durability: None,
                tool_type: None,
                tool_tier: None,
                icon_tile: 46,
            };
            assert_eq!(
                classify_item_model(&synth),
                ItemModelKind::ExtrudedSprite(46),
                "Farmland crop {:?} must remain ExtrudedSprite",
                crop_block
            );
            assert_eq!(classify_display_preset(&synth), DisplayPreset::Generated);
        }

        // Shaped blocks classify cleanly with volumetric geometry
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

    #[test]
    fn test_shaped_stairs_volumetric_geometry() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        let expected = [
            (ItemId::OAK_STAIRS, BlockId::OAK_STAIRS, 10u16),
            (ItemId::COBBLESTONE_STAIRS, BlockId::COBBLESTONE_STAIRS, 5u16),
            (ItemId::BRICK_STAIRS, BlockId::BRICK_STAIRS, 288u16),
        ];

        for (item_id, block_id, expected_tile) in expected {
            let model = cache.get(item_id).unwrap();
            assert_eq!(model.kind, ItemModelKind::ShapedBlock(block_id));
            assert_eq!(model.display_preset, DisplayPreset::Block);
            assert!(model.cutout_vertices.is_empty());
            assert!(model.translucent_vertices.is_empty());

            verify_stream_geometry(
                &model.opaque_vertices,
                &model.opaque_indices,
                &format!("{:?}", item_id),
                None,
                Some(expected_tile),
            );

            // Must fit within [-0.5, +0.5]^3 and span full unit bounds across all 3 axes
            let mut min = Vec3::splat(f32::MAX);
            let mut max = Vec3::splat(f32::MIN);
            for v in &model.opaque_vertices {
                let p = Vec3::from(v.position);
                min = min.min(p);
                max = max.max(p);
                // Upper front octant (y > 0.01 && z > 0.01) must be carved out for stepped L-profile
                assert!(
                    !(p.y > 0.01 && p.z > 0.01),
                    "{:?} must not have cube corner in upper-front octant, found {:?}",
                    item_id,
                    p
                );
            }
            assert!((min - Vec3::splat(-0.5)).length() < 1e-5, "{:?} min={:?}", item_id, min);
            assert!((max - Vec3::splat(0.5)).length() < 1e-5, "{:?} max={:?}", item_id, max);

            // Two-box stepped stairs emit 12 faces = 48 vertices (not a 24-vertex plain cube)
            assert!(
                model.opaque_vertices.len() > 24,
                "{:?} must have stepped multi-box geometry (>24 verts), got {}",
                item_id,
                model.opaque_vertices.len()
            );
            // Must have tread vertices at mid-height y = 0.0 on the front half z > 0.1
            assert!(
                model
                    .opaque_vertices
                    .iter()
                    .any(|v| v.position[1].abs() < 1e-5 && v.position[2] > 0.1 && v.normal[1] > 0.9),
                "{:?} missing lower tread at y=0.0",
                item_id
            );
            // Must have upper tread vertices at y = +0.5 on the back half z <= 0.0
            assert!(
                model
                    .opaque_vertices
                    .iter()
                    .any(|v| (v.position[1] - 0.5).abs() < 1e-5 && v.position[2] <= 0.001 && v.normal[1] > 0.9),
                "{:?} missing upper tread at y=0.5",
                item_id
            );
        }
    }

    #[test]
    fn test_shaped_oak_fence_volumetric_geometry() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        let model = cache.get(ItemId::OAK_FENCE).unwrap();
        assert_eq!(model.kind, ItemModelKind::ShapedBlock(BlockId::OAK_FENCE));
        assert_eq!(model.display_preset, DisplayPreset::Block);
        assert!(model.cutout_vertices.is_empty());
        assert!(model.translucent_vertices.is_empty());

        verify_stream_geometry(
            &model.opaque_vertices,
            &model.opaque_indices,
            "OAK_FENCE",
            None,
            Some(10),
        );

        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for v in &model.opaque_vertices {
            let p = Vec3::from(v.position);
            min = min.min(p);
            max = max.max(p);
            assert!(
                p.x >= -0.5001 && p.x <= 0.5001
                    && p.y >= -0.5001 && p.y <= 0.5001
                    && p.z >= -0.5001 && p.z <= 0.5001,
                "OAK_FENCE vertex outside [-0.5, +0.5]^3: {:?}",
                p
            );
        }

        // Spans full X (rails) and full Y (posts), but remains slim in Z (post width 0.25)
        assert!((max.x - min.x - 1.0).abs() < 1e-5, "Fence rails must span X, got {:?}", (min.x, max.x));
        assert!((max.y - min.y - 1.0).abs() < 1e-5, "Fence posts must span Y, got {:?}", (min.y, max.y));
        assert!(max.z - min.z <= 0.26, "Fence must stay slender in Z, got {}", max.z - min.z);

        // Must have two separate vertical posts (left x < -0.1, right x > 0.1) reaching y = +0.5,
        // with open space at the top center (x ~ 0, y = 0.5)
        assert!(
            model.opaque_vertices.iter().any(|v| v.position[0] < -0.1 && (v.position[1] - 0.5).abs() < 1e-5),
            "Missing left fence post"
        );
        assert!(
            model.opaque_vertices.iter().any(|v| v.position[0] > 0.1 && (v.position[1] - 0.5).abs() < 1e-5),
            "Missing right fence post"
        );
        assert!(
            !model.opaque_vertices.iter().any(|v| v.position[0].abs() < 0.05 && (v.position[1] - 0.5).abs() < 1e-5),
            "Fence posts must leave open gap between posts at top center"
        );

        // Must have upper and lower horizontal rails reaching x = ±0.5
        assert!(
            model.opaque_vertices.iter().any(|v| (v.position[0] - 0.5).abs() < 1e-5 && v.position[1] > 0.2),
            "Missing upper horizontal fence rail"
        );
        assert!(
            model.opaque_vertices.iter().any(|v| (v.position[0] - 0.5).abs() < 1e-5 && v.position[1] < 0.1),
            "Missing lower horizontal fence rail"
        );
        assert!(model.opaque_vertices.len() >= 96);
    }

    #[test]
    fn test_shaped_torch_volumetric_geometry() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        let model = cache.get(ItemId::TORCH).unwrap();
        assert_eq!(model.kind, ItemModelKind::ShapedBlock(BlockId::TORCH));
        assert_eq!(model.display_preset, DisplayPreset::Torch);
        assert!(model.is_emissive);
        assert!(model.cutout_vertices.is_empty());
        assert!(model.translucent_vertices.is_empty());

        verify_stream_geometry(
            &model.opaque_vertices,
            &model.opaque_indices,
            "TORCH",
            Some(&atlas),
            Some(13),
        );

        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for v in &model.opaque_vertices {
            let p = Vec3::from(v.position);
            min = min.min(p);
            max = max.max(p);
            assert_eq!(v.light, [1.0, 1.0], "Torch vertices must be emissive");
            assert!(
                p.x >= -0.5001 && p.x <= 0.5001
                    && p.y >= -0.5001 && p.y <= 0.5001
                    && p.z >= -0.5001 && p.z <= 0.5001,
                "TORCH vertex outside [-0.5, +0.5]^3: {:?}",
                p
            );
        }

        let x_span = max.x - min.x;
        let y_span = max.y - min.y;
        let z_span = max.z - min.z;

        // True 3D square-section torch (not a flat 1/16 extruded sprite)
        assert!(
            (x_span - z_span).abs() < 1e-5,
            "Torch must have symmetric square cross-section (x_span={}, z_span={})",
            x_span,
            z_span
        );
        assert!(
            x_span >= 0.12 && x_span <= 0.25,
            "Torch must be slender (x_span={})",
            x_span
        );
        assert!(y_span >= 0.90, "Torch must be tall (y_span={})", y_span);

        // Shaft in bottom half is strictly slimmer than flame head in upper half
        let shaft_x_max = model
            .opaque_vertices
            .iter()
            .filter(|v| v.position[1] < 0.0)
            .map(|v| v.position[0].abs())
            .fold(0.0_f32, f32::max);
        let flame_x_max = model
            .opaque_vertices
            .iter()
            .filter(|v| v.position[1] > 0.15)
            .map(|v| v.position[0].abs())
            .fold(0.0_f32, f32::max);
        assert!(
            shaft_x_max > 0.05 && flame_x_max > shaft_x_max + 0.01,
            "Torch flame head ({}) must flare wider than slender shaft ({})",
            flame_x_max,
            shaft_x_max
        );
    }

    #[test]
    fn test_shaped_bed_volumetric_geometry() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        let model = cache.get(ItemId::BED).unwrap();
        assert_eq!(model.kind, ItemModelKind::ShapedBlock(BlockId::BED));
        assert_eq!(model.display_preset, DisplayPreset::Block);
        assert!(model.cutout_vertices.is_empty());
        assert!(model.translucent_vertices.is_empty());

        verify_stream_geometry(
            &model.opaque_vertices,
            &model.opaque_indices,
            "BED",
            None,
            None,
        );

        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for v in &model.opaque_vertices {
            let p = Vec3::from(v.position);
            min = min.min(p);
            max = max.max(p);
            assert!(
                p.x >= -0.5001 && p.x <= 0.5001
                    && p.y >= -0.5001 && p.y <= 0.5001
                    && p.z >= -0.5001 && p.z <= 0.5001,
                "BED vertex outside [-0.5, +0.5]^3: {:?}",
                p
            );
        }

        let x_span = max.x - min.x;
        let y_span = max.y - min.y;
        let z_span = max.z - min.z;

        // Elongated 2:1-ish bed footprint and low profile
        assert!(z_span >= x_span * 1.6, "Bed length ({}) must exceed width ({})", z_span, x_span);
        assert!(y_span <= 0.45, "Bed height ({}) must be low-profile", y_span);

        // Must have 4 corner oak legs underneath (at y == min.y, no vertices in center area)
        let leg_bottom_verts: Vec<_> = model
            .opaque_vertices
            .iter()
            .filter(|v| (v.position[1] - min.y).abs() < 1e-5)
            .collect();
        assert!(!leg_bottom_verts.is_empty());
        for lv in &leg_bottom_verts {
            assert!(
                lv.position[0].abs() >= 0.14 && lv.position[2].abs() >= 0.35,
                "Lowest bed vertices must belong to outer corner legs, found {:?}",
                lv.position
            );
        }

        // Top (+Y) faces must sample pillow head tile (342) on -Z half and blanket foot tile (343) on +Z half
        let uv_head = TextureAtlas::get_uv_bounds(342);
        let uv_foot = TextureAtlas::get_uv_bounds(343);
        let head_top_ok = model.opaque_vertices.iter().any(|v| {
            v.normal[1] > 0.9
                && v.position[2] < -0.1
                && v.uv[0] >= uv_head[0] && v.uv[0] <= uv_head[2]
                && v.uv[1] >= uv_head[1] && v.uv[1] <= uv_head[3]
        });
        let foot_top_ok = model.opaque_vertices.iter().any(|v| {
            v.normal[1] > 0.9
                && v.position[2] > 0.1
                && v.uv[0] >= uv_foot[0] && v.uv[0] <= uv_foot[2]
                && v.uv[1] >= uv_foot[1] && v.uv[1] <= uv_foot[3]
        });
        assert!(head_top_ok, "Bed top -Z half must use head pillow tile 342");
        assert!(foot_top_ok, "Bed top +Z half must use foot blanket tile 343");
    }

    #[test]
    fn test_shaped_solar_panels_volumetric_geometry() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        let expected = [
            (ItemId::SOLAR_PANEL, BlockId::SOLAR_PANEL, 413u16, 414u16),
            (
                ItemId::ADVANCED_SOLAR_PANEL,
                BlockId::ADVANCED_SOLAR_PANEL,
                428u16,
                429u16,
            ),
        ];

        for (item_id, block_id, expected_top_tile, expected_side_tile) in expected {
            let model = cache.get(item_id).unwrap();
            assert_eq!(model.kind, ItemModelKind::ShapedBlock(block_id));
            assert_eq!(model.display_preset, DisplayPreset::Block);
            assert!(model.cutout_vertices.is_empty());
            assert!(model.translucent_vertices.is_empty());

            verify_stream_geometry(
                &model.opaque_vertices,
                &model.opaque_indices,
                &format!("{:?}", item_id),
                None,
                None,
            );

            let mut min = Vec3::splat(f32::MAX);
            let mut max = Vec3::splat(f32::MIN);
            for v in &model.opaque_vertices {
                let p = Vec3::from(v.position);
                min = min.min(p);
                max = max.max(p);
                assert!(
                    p.x >= -0.5001 && p.x <= 0.5001
                        && p.y >= -0.5001 && p.y <= 0.5001
                        && p.z >= -0.5001 && p.z <= 0.5001,
                    "{:?} vertex outside [-0.5, +0.5]^3: {:?}",
                    item_id,
                    p
                );
            }

            let x_span = max.x - min.x;
            let y_span = max.y - min.y;
            let z_span = max.z - min.z;
            assert!((0.90..=1.0).contains(&x_span), "{:?} x_span={}", item_id, x_span);
            assert!((0.90..=1.0).contains(&z_span), "{:?} z_span={}", item_id, z_span);
            assert!(
                (0.30..=0.45).contains(&y_span),
                "{:?} must be low-profile collector + pedestal, got y_span={}",
                item_id,
                y_span
            );

            // Two stacked boxes -> 48 vertices (not a 24-vertex plain cube)
            assert!(
                model.opaque_vertices.len() >= 48,
                "{:?} expected pedestal + collector slab (>=48 verts), got {}",
                item_id,
                model.opaque_vertices.len()
            );

            // Pedestal vertices at min.y must be strictly narrower than overhanging slab at max.y
            let pedestal_max_r = model
                .opaque_vertices
                .iter()
                .filter(|v| (v.position[1] - min.y).abs() < 1e-5)
                .map(|v| v.position[0].abs().max(v.position[2].abs()))
                .fold(0.0_f32, f32::max);
            let slab_max_r = model
                .opaque_vertices
                .iter()
                .filter(|v| (v.position[1] - max.y).abs() < 1e-5)
                .map(|v| v.position[0].abs().max(v.position[2].abs()))
                .fold(0.0_f32, f32::max);
            assert!(
                pedestal_max_r <= 0.25 && slab_max_r >= 0.45,
                "{:?} pedestal ({}) must be narrower than overhanging panel ({})",
                item_id,
                pedestal_max_r,
                slab_max_r
            );

            // Top (+Y) collector face at max.y uses expected photovoltaic cell tile
            let uv_top = TextureAtlas::get_uv_bounds(expected_top_tile);
            let uv_side = TextureAtlas::get_uv_bounds(expected_side_tile);
            let uv_base = TextureAtlas::get_uv_bounds(425);
            let top_ok = model.opaque_vertices.iter().any(|v| {
                v.normal[1] > 0.9
                    && (v.position[1] - max.y).abs() < 1e-5
                    && v.uv[0] >= uv_top[0] && v.uv[0] <= uv_top[2]
                    && v.uv[1] >= uv_top[1] && v.uv[1] <= uv_top[3]
            });
            let side_ok = model.opaque_vertices.iter().any(|v| {
                v.normal[2] > 0.9
                    && v.uv[0] >= uv_side[0] && v.uv[0] <= uv_side[2]
                    && v.uv[1] >= uv_side[1] && v.uv[1] <= uv_side[3]
            });
            let base_ok = model.opaque_vertices.iter().any(|v| {
                v.normal[1] < -0.9
                    && v.uv[0] >= uv_base[0] && v.uv[0] <= uv_base[2]
                    && v.uv[1] >= uv_base[1] && v.uv[1] <= uv_base[3]
            });
            assert!(top_ok, "{:?} top face must sample tile {}", item_id, expected_top_tile);
            assert!(side_ok, "{:?} side face must sample tile {}", item_id, expected_side_tile);
            assert!(base_ok, "{:?} bottom face must sample machine base plate tile 425", item_id);
        }
    }

    #[test]
    fn test_shaped_wind_turbine_volumetric_geometry() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        let model = cache.get(ItemId::WIND_TURBINE).unwrap();
        assert_eq!(model.kind, ItemModelKind::ShapedBlock(BlockId::WIND_TURBINE));
        assert_eq!(model.display_preset, DisplayPreset::Block);
        assert!(model.cutout_vertices.is_empty());
        assert!(model.translucent_vertices.is_empty());

        verify_stream_geometry(
            &model.opaque_vertices,
            &model.opaque_indices,
            "WIND_TURBINE",
            None,
            None,
        );

        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for v in &model.opaque_vertices {
            let p = Vec3::from(v.position);
            min = min.min(p);
            max = max.max(p);
            assert!(
                p.x >= -0.5001 && p.x <= 0.5001
                    && p.y >= -0.5001 && p.y <= 0.5001
                    && p.z >= -0.5001 && p.z <= 0.5001,
                "WIND_TURBINE vertex outside [-0.5, +0.5]^3: {:?}",
                p
            );
        }

        let y_span = max.y - min.y;
        assert!(y_span >= 0.85, "Wind turbine must be tall, got y_span={}", y_span);

        // Slender central mast in mid-tower (-0.25 < y < 0.0) stays strictly narrow compared to plinth & rotor
        let mast_max_r = model
            .opaque_vertices
            .iter()
            .filter(|v| v.position[1] > -0.25 && v.position[1] < 0.0)
            .map(|v| v.position[0].abs().max(v.position[2].abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            mast_max_r > 0.02 && mast_max_r <= 0.11,
            "Wind turbine mid-mast must be slender (got radius {})",
            mast_max_r
        );

        // Wider plinth at bottom (y < -0.35)
        let plinth_max_r = model
            .opaque_vertices
            .iter()
            .filter(|v| (v.position[1] - min.y).abs() < 1e-5)
            .map(|v| v.position[0].abs().max(v.position[2].abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            plinth_max_r >= 0.16 && plinth_max_r > mast_max_r + 0.05,
            "Wind turbine base plinth ({}) must be wider than mast ({})",
            plinth_max_r,
            mast_max_r
        );

        // Upper 3-blade rotor sweeps laterally past the mast (|x| >= 0.22) and vertically above nacelle (y >= 0.42)
        let rotor_max_x = model
            .opaque_vertices
            .iter()
            .filter(|v| v.position[1] > 0.0)
            .map(|v| v.position[0].abs())
            .fold(0.0_f32, f32::max);
        assert!(
            rotor_max_x >= 0.22 && max.y >= 0.42,
            "Wind turbine rotor blades must flare past mast (rotor_max_x={}, max_y={})",
            rotor_max_x,
            max.y
        );

        // Directional UVs: hub/front (+Z at z > 0.10) uses 415, blades/mast use 416, plinth sides use 414, copper port uses 410
        let uv_hub = TextureAtlas::get_uv_bounds(415);
        let uv_blade = TextureAtlas::get_uv_bounds(416);
        let uv_plinth = TextureAtlas::get_uv_bounds(414);
        let uv_copper = TextureAtlas::get_uv_bounds(410);
        let in_uv = |v: &VoxelVertex, b: [f32; 4]| {
            v.uv[0] >= b[0] && v.uv[0] <= b[2] && v.uv[1] >= b[1] && v.uv[1] <= b[3]
        };

        assert!(
            model
                .opaque_vertices
                .iter()
                .any(|v| v.normal[2] > 0.9 && v.position[2] > 0.10 && in_uv(v, uv_hub)),
            "Wind turbine front hub (+Z) must sample tile 415"
        );
        assert!(
            model
                .opaque_vertices
                .iter()
                .any(|v| v.position[0].abs() > 0.15 && v.position[1] > 0.0 && in_uv(v, uv_blade)),
            "Wind turbine rotor blades must sample tile 416"
        );
        assert!(
            model
                .opaque_vertices
                .iter()
                .any(|v| v.position[1] < -0.35 && v.normal[2].abs() > 0.9 && in_uv(v, uv_plinth)),
            "Wind turbine base plinth sides must sample tile 414"
        );
        assert!(
            model
                .opaque_vertices
                .iter()
                .any(|v| v.position[1] < -0.30 && in_uv(v, uv_copper)),
            "Wind turbine lower power port/collar must sample copper tile 410"
        );
    }

    #[test]
    fn test_shaped_power_cables_volumetric_geometry() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        let expected = [
            (ItemId::COPPER_CABLE, BlockId::COPPER_CABLE, 410u16),
            (ItemId::GOLD_CABLE, BlockId::GOLD_CABLE, 434u16),
            (ItemId::DIAMOND_CABLE, BlockId::DIAMOND_CABLE, 435u16),
        ];

        for (item_id, block_id, expected_tile) in expected {
            let model = cache.get(item_id).unwrap();
            assert_eq!(model.kind, ItemModelKind::ShapedBlock(block_id));
            assert_eq!(model.display_preset, DisplayPreset::Block);
            assert!(model.cutout_vertices.is_empty());
            assert!(model.translucent_vertices.is_empty());

            verify_stream_geometry(
                &model.opaque_vertices,
                &model.opaque_indices,
                &format!("{:?}", item_id),
                None,
                Some(expected_tile),
            );

            let mut min = Vec3::splat(f32::MAX);
            let mut max = Vec3::splat(f32::MIN);
            for v in &model.opaque_vertices {
                let p = Vec3::from(v.position);
                min = min.min(p);
                max = max.max(p);
                assert!(
                    p.x >= -0.5001 && p.x <= 0.5001
                        && p.y >= -0.5001 && p.y <= 0.5001
                        && p.z >= -0.5001 && p.z <= 0.5001,
                    "{:?} vertex outside [-0.5, +0.5]^3: {:?}",
                    item_id,
                    p
                );
            }

            let x_span = max.x - min.x;
            let y_span = max.y - min.y;
            let z_span = max.z - min.z;
            assert!((x_span - 1.0).abs() < 1e-5, "{:?} must span X, got {}", item_id, x_span);
            assert!(
                (0.25..=0.30).contains(&y_span) && (y_span - z_span).abs() < 1e-5,
                "{:?} must have compact square cross-section at hub, got ({}, {})",
                item_id,
                y_span,
                z_span
            );

            // Outer conduit arms (|x| > 0.35) must be strictly slimmer than central junction hub (|x| < 0.20)
            let arm_max_r = model
                .opaque_vertices
                .iter()
                .filter(|v| v.position[0].abs() > 0.35)
                .map(|v| v.position[1].abs().max(v.position[2].abs()))
                .fold(0.0_f32, f32::max);
            let hub_max_r = model
                .opaque_vertices
                .iter()
                .filter(|v| v.position[0].abs() < 0.20)
                .map(|v| v.position[1].abs().max(v.position[2].abs()))
                .fold(0.0_f32, f32::max);
            assert!(
                arm_max_r > 0.05 && arm_max_r <= 0.11 && hub_max_r >= 0.13 && hub_max_r > arm_max_r + 0.02,
                "{:?} hub radius ({}) must flare wider than conduit arm radius ({})",
                item_id,
                hub_max_r,
                arm_max_r
            );
            assert!(
                model.opaque_vertices.len() >= 72,
                "{:?} expected hub + two conduit arms (>=72 verts), got {}",
                item_id,
                model.opaque_vertices.len()
            );
        }
    }

    #[test]
    fn test_shaped_storage_cable_volumetric_geometry() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        let model = cache.get(ItemId::STORAGE_CABLE).unwrap();
        assert_eq!(model.kind, ItemModelKind::ShapedBlock(BlockId::STORAGE_CABLE));
        assert_eq!(model.display_preset, DisplayPreset::Block);
        assert!(model.cutout_vertices.is_empty());
        assert!(model.translucent_vertices.is_empty());

        verify_stream_geometry(
            &model.opaque_vertices,
            &model.opaque_indices,
            "STORAGE_CABLE",
            None,
            Some(444),
        );

        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for v in &model.opaque_vertices {
            let p = Vec3::from(v.position);
            min = min.min(p);
            max = max.max(p);
            assert!(
                p.x >= -0.5001 && p.x <= 0.5001
                    && p.y >= -0.5001 && p.y <= 0.5001
                    && p.z >= -0.5001 && p.z <= 0.5001,
                "STORAGE_CABLE vertex outside [-0.5, +0.5]^3: {:?}",
                p
            );
        }

        let x_span = max.x - min.x;
        let y_span = max.y - min.y;
        let z_span = max.z - min.z;
        assert!((x_span - 1.0).abs() < 1e-5, "STORAGE_CABLE must span X, got {}", x_span);
        assert!(
            (0.24..=0.27).contains(&y_span) && (y_span - z_span).abs() < 1e-5,
            "STORAGE_CABLE must have slimmer square cross-section (0.26) at hub, got ({}, {})",
            y_span,
            z_span
        );

        let arm_max_r = model
            .opaque_vertices
            .iter()
            .filter(|v| v.position[0].abs() > 0.35)
            .map(|v| v.position[1].abs().max(v.position[2].abs()))
            .fold(0.0_f32, f32::max);
        let hub_max_r = model
            .opaque_vertices
            .iter()
            .filter(|v| v.position[0].abs() < 0.20)
            .map(|v| v.position[1].abs().max(v.position[2].abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            arm_max_r > 0.05 && arm_max_r <= 0.095 && hub_max_r >= 0.125 && hub_max_r > arm_max_r + 0.02,
            "STORAGE_CABLE hub radius ({}) must flare wider than conduit arm radius ({})",
            hub_max_r,
            arm_max_r
        );
        assert!(model.opaque_vertices.len() >= 72);
    }

    #[test]
    fn test_shaped_block_kind_and_custom_cache_fallback() {
        assert_eq!(ShapedBlockKind::from_block(BlockId::TORCH), Some(ShapedBlockKind::Torch));
        assert_eq!(ShapedBlockKind::from_block(BlockId::OAK_STAIRS), Some(ShapedBlockKind::Stairs));
        assert_eq!(ShapedBlockKind::from_block(BlockId::OAK_FENCE), Some(ShapedBlockKind::OakFence));
        assert_eq!(ShapedBlockKind::from_block(BlockId::BED), Some(ShapedBlockKind::Bed));
        assert_eq!(ShapedBlockKind::from_block(BlockId::SOLAR_PANEL), Some(ShapedBlockKind::SolarPanel));
        assert_eq!(ShapedBlockKind::from_block(BlockId::ADVANCED_SOLAR_PANEL), Some(ShapedBlockKind::SolarPanel));
        assert_eq!(ShapedBlockKind::from_block(BlockId::WIND_TURBINE), Some(ShapedBlockKind::WindTurbine));
        assert_eq!(ShapedBlockKind::from_block(BlockId::COPPER_CABLE), Some(ShapedBlockKind::Cable));
        assert_eq!(ShapedBlockKind::from_block(BlockId::STORAGE_CABLE), Some(ShapedBlockKind::StorageCable));
        assert_eq!(ShapedBlockKind::from_block(BlockId::STONE), None);

        let mut custom_reg = ItemRegistry::new();
        let custom_id = ItemId(400);
        custom_reg.register(blockgame_core::item::ItemDef {
            id: custom_id,
            name: "blockgame:custom_gem",
            display_name: "Custom Gem",
            max_stack: 64,
            placeable_block: None,
            durability: None,
            tool_type: None,
            tool_tier: None,
            icon_tile: 260,
        });

        let used_default = with_item_model_cache_for_items(
            [ItemId::STONE, ItemId::EMPTY],
            &custom_reg,
            |cache| cache.get(custom_id).is_none() && cache.get(ItemId::STONE).is_some(),
        );
        assert!(used_default, "Known default items should reuse static default cache");

        let built_custom = with_item_model_cache_for_items(
            [custom_id],
            &custom_reg,
            |cache| cache.get(custom_id).is_some(),
        );
        assert!(built_custom, "Unknown item registered in custom ItemRegistry must trigger custom cache build");
    }
}
