use blockgame_core::{
    character::{CharacterAppearance, ShirtStyle},
    fishing::FishingRodKind,
    item::ItemId,
};
use glam::{Mat4, Vec3};

use crate::{
    camera::{Camera, CameraUniform},
    character_mesh::{frame_dimensions, CharacterMesh},
    item_model::ItemModelCache,
    mesh::ChunkMesh,
};

pub const VIEWMODEL_FOVY_DEG: f32 = 70.0;
pub const VIEWMODEL_ZNEAR: f32 = 0.05;
pub const VIEWMODEL_ZFAR: f32 = 10.0;

/// Per-frame gameplay inputs driving [`ViewmodelAnimState`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewmodelAnimInput {
    pub dt: f32,
    pub active_slot: usize,
    pub held_item: ItemId,
    pub walk_distance: f32,
    pub is_moving_on_ground: bool,
    pub view_bobbing: bool,
    pub swing_progress: f32,
    pub eating_progress: Option<f32>,
    pub eating_time: f32,
    pub is_fishing_cast: bool,
}

impl Default for ViewmodelAnimInput {
    fn default() -> Self {
        Self {
            dt: 0.0,
            active_slot: 0,
            held_item: ItemId::EMPTY,
            walk_distance: 0.0,
            is_moving_on_ground: false,
            view_bobbing: true,
            swing_progress: 0.0,
            eating_progress: None,
            eating_time: 0.0,
            is_fishing_cast: false,
        }
    }
}

const VIEWMODEL_PIVOT: Vec3 = Vec3::new(0.42, -0.34, -0.60);
const BOB_BLEND_RATE: f32 = 8.0;
const EQUIP_DIP_SPEED: f32 = 7.0;
const EQUIP_RAISE_SPEED: f32 = 6.5;
const EAT_BLEND_IN_RATE: f32 = 10.0;
const EAT_BLEND_OUT_RATE: f32 = 8.0;
const FISHING_TILT_RATE: f32 = 8.0;

#[inline]
fn sanitize_nonneg(v: f32) -> f32 {
    if v.is_finite() {
        v.max(0.0)
    } else {
        0.0
    }
}

#[inline]
fn compose_viewmodel_xform(offset: Vec3, yaw: f32, pitch: f32, roll: f32) -> Mat4 {
    if offset == Vec3::ZERO && yaw == 0.0 && pitch == 0.0 && roll == 0.0 {
        return Mat4::IDENTITY;
    }
    let rot = Mat4::from_euler(glam::EulerRot::YXZ, yaw, pitch, roll);
    Mat4::from_translation(offset + VIEWMODEL_PIVOT) * rot * Mat4::from_translation(-VIEWMODEL_PIVOT)
}

/// Pure, deterministic animation controller for the 3D First-Person Viewmodel.
///
/// Combines walk bobbing (gated by `view_bobbing`), 3D swing arc, hotbar equip
/// dip-and-raise swaps, eating/drinking motion with swing suppression, and fishing rod cast tilt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewmodelAnimState {
    displayed_slot: usize,
    displayed_item: ItemId,
    bob_amplitude: f32,
    equip_progress: f32,
    eat_blend: f32,
    last_eat_time: f32,
    fishing_tilt: f32,
    last_transform: Mat4,
}

impl Default for ViewmodelAnimState {
    fn default() -> Self {
        Self::new(0, ItemId::EMPTY)
    }
}

impl ViewmodelAnimState {
    /// Creates an animation controller resting at `(active_slot, held_item)`.
    pub fn new(active_slot: usize, held_item: ItemId) -> Self {
        Self {
            displayed_slot: active_slot,
            displayed_item: held_item,
            bob_amplitude: 0.0,
            equip_progress: 1.0,
            eat_blend: 0.0,
            last_eat_time: 0.0,
            fishing_tilt: 0.0,
            last_transform: Mat4::IDENTITY,
        }
    }

    /// Snap-resets all blend weights to rest at `(active_slot, held_item)` (used on world load or respawn).
    pub fn reset(&mut self, active_slot: usize, held_item: ItemId) {
        self.displayed_slot = active_slot;
        self.displayed_item = held_item;
        self.bob_amplitude = 0.0;
        self.equip_progress = 1.0;
        self.eat_blend = 0.0;
        self.last_eat_time = 0.0;
        self.fishing_tilt = 0.0;
        self.last_transform = Mat4::IDENTITY;
    }

    /// Returns the item currently visible in the viewmodel (swapping at the bottom of the equip dip).
    pub fn displayed_item(&self) -> ItemId {
        self.displayed_item
    }

    /// Returns the most recently computed camera-space animation transform.
    pub fn transform(&self) -> Mat4 {
        self.last_transform
    }

    /// Advances viewmodel animation state by one frame and returns the camera-space `anim_xform`.
    pub fn update(&mut self, input: &ViewmodelAnimInput) -> Mat4 {
        let dt = sanitize_nonneg(input.dt);

        if input.active_slot != self.displayed_slot || input.held_item != self.displayed_item {
            let needed_dt = self.equip_progress / EQUIP_DIP_SPEED;
            if dt >= needed_dt {
                let leftover_dt = dt - needed_dt;
                self.displayed_slot = input.active_slot;
                self.displayed_item = input.held_item;
                self.equip_progress = (leftover_dt * EQUIP_RAISE_SPEED).min(1.0);
            } else {
                self.equip_progress = (self.equip_progress - dt * EQUIP_DIP_SPEED).max(0.0);
            }
        } else if self.equip_progress < 1.0 {
            self.equip_progress = (self.equip_progress + dt * EQUIP_RAISE_SPEED).min(1.0);
        }

        if !input.view_bobbing {
            self.bob_amplitude = 0.0;
        } else if input.is_moving_on_ground {
            self.bob_amplitude = (self.bob_amplitude + dt * BOB_BLEND_RATE).min(1.0);
        } else {
            self.bob_amplitude = (self.bob_amplitude - dt * BOB_BLEND_RATE).max(0.0);
        }

        if input.eating_progress.is_some() {
            self.eat_blend = (self.eat_blend + dt * EAT_BLEND_IN_RATE).min(1.0);
            self.last_eat_time = sanitize_nonneg(input.eating_time);
        } else {
            self.eat_blend = (self.eat_blend - dt * EAT_BLEND_OUT_RATE).max(0.0);
            if self.eat_blend <= 0.0 {
                self.last_eat_time = 0.0;
            }
        }

        let is_fishing_rod = FishingRodKind::from_item(self.displayed_item).is_some();
        if input.is_fishing_cast && is_fishing_rod {
            self.fishing_tilt = (self.fishing_tilt + dt * FISHING_TILT_RATE).min(1.0);
        } else {
            self.fishing_tilt = (self.fishing_tilt - dt * FISHING_TILT_RATE).max(0.0);
        }

        let mut offset = Vec3::ZERO;
        let mut yaw = 0.0_f32;
        let mut pitch = 0.0_f32;
        let mut roll = 0.0_f32;

        let equip_dip = 1.0 - self.equip_progress;
        if equip_dip > 0.0 {
            offset.y -= 0.55 * equip_dip;
        }

        if input.view_bobbing && self.bob_amplitude > 0.0 {
            let walk = if input.walk_distance.is_finite() {
                input.walk_distance
            } else {
                0.0
            };
            let phase = walk * 2.0;
            let amp = self.bob_amplitude;
            offset += Vec3::new(
                phase.sin() * 0.022 * amp,
                (2.0 * phase).sin() * 0.016 * amp,
                0.0,
            );
            pitch += (2.0 * phase).cos() * 0.020 * amp;
            roll += -phase.sin() * 0.032 * amp;
        }

        let swing_weight = (1.0 - self.eat_blend).clamp(0.0, 1.0);
        let swing = if input.swing_progress.is_finite() {
            input.swing_progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if swing > 0.0 && swing < 1.0 && swing_weight > 0.0 {
            let swing_sin = (swing * std::f32::consts::PI).sin();
            let swing_sqrt = (swing.sqrt() * std::f32::consts::PI).sin();
            let swing_arc = (swing * std::f32::consts::TAU).sin();
            offset += Vec3::new(
                -0.22 * swing_sqrt,
                0.05 * swing_arc - 0.03 * swing_sin,
                -0.14 * swing_sin,
            ) * swing_weight;
            yaw += 0.65 * swing_sqrt * swing_weight;
            pitch += -0.85 * swing_sin * swing_weight;
            roll += 0.38 * swing_sqrt * swing_weight;
        }

        if self.eat_blend > 0.0 {
            let chew_wave = (self.last_eat_time * 22.4).sin();
            offset += Vec3::new(
                -0.24 * self.eat_blend,
                (0.14 + 0.032 * chew_wave) * self.eat_blend,
                0.10 * self.eat_blend,
            );
            yaw += 0.35 * self.eat_blend;
            pitch += (0.16 + 0.12 * chew_wave) * self.eat_blend;
            roll += 0.25 * self.eat_blend;
        }

        if self.fishing_tilt > 0.0 {
            offset += Vec3::new(-0.04, -0.02, -0.08) * self.fishing_tilt;
            pitch += -0.45 * self.fishing_tilt;
        }

        let xform = compose_viewmodel_xform(offset, yaw, pitch, roll);
        self.last_transform = xform;
        xform
    }
}

pub fn build_viewmodel_camera_uniform(
    aspect: f32,
    camera: &Camera,
    world_camera_uniform: &CameraUniform,
) -> CameraUniform {
    let safe_aspect = if aspect.is_finite() {
        aspect.max(0.1)
    } else {
        1.0
    };
    let view = glam::camera::rh::view::look_to_mat4(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(
        VIEWMODEL_FOVY_DEG.to_radians(),
        safe_aspect,
        VIEWMODEL_ZNEAR,
        VIEWMODEL_ZFAR,
    );
    let view_proj: Mat4 = proj * view;

    let world_view = glam::camera::rh::view::look_to_mat4(Vec3::ZERO, camera.forward(), Vec3::Y);
    let world_sun = Vec3::from_slice(&world_camera_uniform.sun_dir[..3]);
    let view_sun = world_view.transform_vector3(world_sun);
    let sun_dir_norm = if view_sun.length_squared() > 1e-8 {
        view_sun.normalize()
    } else {
        Vec3::Y
    };

    CameraUniform {
        view_proj: view_proj.to_cols_array_2d(),
        camera_pos: [0.0, 0.0, 0.0, 1.0],
        sun_dir: [sun_dir_norm.x, sun_dir_norm.y, sun_dir_norm.z, 0.0],
        sun_color: world_camera_uniform.sun_color,
        sky_color: [
            world_camera_uniform.sky_color[0],
            world_camera_uniform.sky_color[1],
            world_camera_uniform.sky_color[2],
            0.0,
        ],
    }
}

pub fn should_render_viewmodel(in_game: bool, third_person: bool, is_dead: bool) -> bool {
    in_game && !third_person && !is_dead
}

pub fn build_first_person_arm_mesh(
    appearance: &CharacterAppearance,
    light: [f32; 2],
    anim_xform: Mat4,
) -> CharacterMesh {
    let app = appearance.sanitized();
    let dims = frame_dimensions(app.body_frame);
    let clamped_light = [light[0].clamp(0.0, 1.0), light[1].clamp(0.0, 1.0)];

    let skin = app.skin_tone.to_f32_array();
    let shirt_p = app.shirt_primary.to_f32_array();
    let shirt_p_dark = app.shirt_primary.scale(0.84).to_f32_array();
    let shirt_a = app.shirt_accent.to_f32_array();

    let (upper_arm_color, forearm_color, has_cuff) = match app.shirt_style {
        ShirtStyle::TShirt => (shirt_p, skin, false),
        ShirtStyle::LongSleeve | ShirtStyle::Hoodie | ShirtStyle::Jacket => {
            (shirt_p, shirt_p, true)
        }
        ShirtStyle::Tunic => (shirt_p, shirt_p_dark, true),
        ShirtStyle::Vest => (skin, skin, false),
    };

    let elbow_xform = anim_xform
        * Mat4::from_translation(Vec3::new(0.42, -0.29, -0.60))
        * Mat4::from_rotation_y(0.32)
        * Mat4::from_rotation_x(1.90)
        * Mat4::from_rotation_y(0.45)
        * Mat4::from_scale(Vec3::splat(1.15));

    let shoulder_xform = elbow_xform
        * Mat4::from_rotation_x(0.24)
        * Mat4::from_translation(Vec3::new(0.0, 0.28, 0.0));

    let mut mesh = CharacterMesh::new();

    // Upper arm (sleeve on shirt styles other than Vest)
    mesh.add_tapered_prism(
        shoulder_xform,
        0.0,
        0.0,
        -0.28,
        0.02,
        dims.arm_half * 0.90,
        dims.arm_half * 0.90,
        dims.arm_half,
        dims.arm_half,
        upper_arm_color,
        clamped_light,
    );

    // Forearm
    mesh.add_tapered_prism(
        elbow_xform,
        0.0,
        0.0,
        -0.22,
        0.02,
        dims.arm_half * 0.78,
        dims.arm_half * 0.78,
        dims.arm_half * 0.88,
        dims.arm_half * 0.88,
        forearm_color,
        clamped_light,
    );

    // Sleeve cuff accent band
    if has_cuff {
        mesh.add_tapered_prism(
            elbow_xform,
            0.0,
            0.0,
            -0.225,
            -0.185,
            dims.arm_half * 0.84,
            dims.arm_half * 0.84,
            dims.arm_half * 0.86,
            dims.arm_half * 0.86,
            shirt_a,
            clamped_light,
        );
    }

    // Stylized low-poly hand
    mesh.add_tapered_prism(
        elbow_xform,
        0.0,
        0.008,
        -0.31,
        -0.215,
        dims.arm_half * 0.68,
        dims.arm_half * 0.64,
        dims.arm_half * 0.76,
        dims.arm_half * 0.74,
        skin,
        clamped_light,
    );

    mesh
}

pub fn build_first_person_item_mesh(
    item_id: ItemId,
    cache: &ItemModelCache,
    light: [f32; 2],
    anim_xform: Mat4,
) -> ChunkMesh {
    let mut mesh = ChunkMesh::new();
    if item_id == ItemId::EMPTY {
        return mesh;
    }
    let Some(model) = cache.get(item_id) else {
        return mesh;
    };
    let clamped_light = [light[0].clamp(0.0, 1.0), light[1].clamp(0.0, 1.0)];
    let transform = anim_xform * model.display_preset.transforms().first_person;
    model.append_transformed_to_chunk_mesh(&mut mesh, transform, clamped_light);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::TextureAtlas;
    use blockgame_core::{
        block::BlockRegistry,
        character::{BodyFrame, RgbColor},
        item::ItemRegistry,
    };
    use glam::Vec4;

    #[test]
    fn test_viewmodel_camera_uniform_fixed_projection_fog_off_and_sun_space() {
        assert!((VIEWMODEL_FOVY_DEG - 70.0).abs() < 1e-6);
        assert!((VIEWMODEL_ZNEAR - 0.05).abs() < 1e-6);
        assert!((VIEWMODEL_ZFAR - 10.0).abs() < 1e-6);

        let mut world_cam_narrow = Camera::new(Vec3::new(123.0, 64.0, -456.0), 0.0, 0.0);
        world_cam_narrow.fovy = 50.0_f32.to_radians();
        world_cam_narrow.znear = 0.1;
        world_cam_narrow.zfar = 500.0;

        let mut world_cam_wide = Camera::new(Vec3::new(-40.0, 12.0, 99.0), 0.0, 0.0);
        world_cam_wide.fovy = 110.0_f32.to_radians();
        world_cam_wide.znear = 0.25;
        world_cam_wide.zfar = 1200.0;

        let world_uniform = CameraUniform {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            camera_pos: [123.0, 64.0, -456.0, 1.0],
            sun_dir: [1.0, 0.0, 0.0, 0.0], // Sun in East (+X world)
            sun_color: [0.2, 0.55, 0.85, 0.6], // Underwater blue tint
            sky_color: [0.05, 0.22, 0.45, 2.0], // Underwater fog enabled in world pass
        };

        let aspect = 16.0 / 9.0;
        let vm_narrow = build_viewmodel_camera_uniform(aspect, &world_cam_narrow, &world_uniform);
        let vm_wide = build_viewmodel_camera_uniform(aspect, &world_cam_wide, &world_uniform);

        // Fixed projection invariant to world FOV, near/far, and world position
        assert_eq!(vm_narrow.view_proj, vm_wide.view_proj);
        assert_eq!(vm_narrow.camera_pos, [0.0, 0.0, 0.0, 1.0]);

        // Fog disabled while preserving underwater/day-night sun tint
        assert_eq!(vm_narrow.sky_color[3], 0.0);
        assert_eq!(vm_narrow.sun_color, [0.2, 0.55, 0.85, 0.6]);

        // Looking East (yaw=0, pitch=0) with sun in +X world => sun is forward (-Z in camera view space)
        let sun = Vec3::from_slice(&vm_narrow.sun_dir[..3]);
        assert!((sun.length() - 1.0).abs() < 1e-5);
        assert!(
            (sun - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-4,
            "Expected sun_dir (0, 0, -1) in view space, got {:?}",
            sun
        );

        // Looking North (yaw=-90 deg, pitch=0) with sun overhead (+Y world) => sun is +Y in view space
        let cam_north = Camera::new(Vec3::ZERO, (-90.0_f32).to_radians(), 0.0);
        let overhead_uniform = CameraUniform {
            sun_dir: [0.0, 1.0, 0.0, 0.0],
            ..world_uniform
        };
        let vm_overhead = build_viewmodel_camera_uniform(aspect, &cam_north, &overhead_uniform);
        let sun_overhead = Vec3::from_slice(&vm_overhead.sun_dir[..3]);
        assert!(
            (sun_overhead - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-4,
            "Expected overhead sun (0, 1, 0), got {:?}",
            sun_overhead
        );

        // Verify DirectX perspective projection bounds: znear=0.05 -> ndc z=0, zfar=10.0 -> ndc z=1, top at 35 deg
        let vp = Mat4::from_cols_array_2d(&vm_narrow.view_proj);
        let p_near = vp * Vec4::new(0.0, 0.0, -VIEWMODEL_ZNEAR, 1.0);
        assert!((p_near.z / p_near.w - 0.0).abs() < 1e-4);
        let p_far = vp * Vec4::new(0.0, 0.0, -VIEWMODEL_ZFAR, 1.0);
        assert!((p_far.z / p_far.w - 1.0).abs() < 1e-4);
        let half_h = (VIEWMODEL_FOVY_DEG * 0.5).to_radians().tan();
        let p_top = vp * Vec4::new(0.0, half_h, -1.0, 1.0);
        assert!((p_top.y / p_top.w - 1.0).abs() < 1e-4);
    }

    #[test]
    fn test_should_render_viewmodel_suppression() {
        assert!(should_render_viewmodel(true, false, false));
        assert!(!should_render_viewmodel(true, true, false)); // F5 third person
        assert!(!should_render_viewmodel(true, false, true)); // Dead
        assert!(!should_render_viewmodel(true, true, true)); // F5 + Dead
        assert!(!should_render_viewmodel(false, false, false)); // Menu / Title / Paused
        assert!(!should_render_viewmodel(false, true, false));
        assert!(!should_render_viewmodel(false, false, true));
        assert!(!should_render_viewmodel(false, true, true));
    }

    #[test]
    fn test_first_person_arm_mesh_body_frames_shirt_styles_lighting_and_winding() {
        let skin_rgb = RgbColor::new(224, 172, 132);
        let shirt_p_rgb = RgbColor::new(36, 112, 214);
        let shirt_a_rgb = RgbColor::new(244, 200, 48);

        let color_eq = |a: [f32; 3], b: [f32; 3]| -> bool {
            (a[0] - b[0]).abs() < 1e-4
                && (a[1] - b[1]).abs() < 1e-4
                && (a[2] - b[2]).abs() < 1e-4
        };

        let mut spans_by_frame = Vec::new();
        for frame in BodyFrame::ALL {
            let mut last_mesh_for_frame = None;
            for shirt_style in ShirtStyle::ALL {
                let mut app = CharacterAppearance::default();
                app.body_frame = frame;
                app.skin_tone = skin_rgb;
                app.shirt_primary = shirt_p_rgb;
                app.shirt_accent = shirt_a_rgb;
                app.shirt_style = shirt_style;

                let mesh = build_first_person_arm_mesh(&app, [0.25, 0.75], Mat4::IDENTITY);
                assert!(
                    !mesh.is_empty(),
                    "Arm mesh empty for {:?}/{:?}",
                    frame,
                    shirt_style
                );
                assert_eq!(mesh.indices.len() % 3, 0);

                let mut sum_pos = Vec3::ZERO;
                for v in &mesh.vertices {
                    let p = Vec3::from(v.position);
                    assert!(p.is_finite());
                    assert!(Vec3::from(v.normal).is_finite());
                    assert!(
                        p.z < -VIEWMODEL_ZNEAR && p.z > -VIEWMODEL_ZFAR,
                        "Vertex z={} out of viewmodel clip range for {:?}/{:?}",
                        p.z,
                        frame,
                        shirt_style
                    );
                    assert_eq!(v.light, [0.25, 0.75]);
                    sum_pos += p;
                }
                let avg = sum_pos / (mesh.vertices.len() as f32);
                assert!(avg.x > 0.0 && avg.y < 0.0 && avg.z < -VIEWMODEL_ZNEAR);

                // Outward CCW winding matching vertex normal
                for tri in mesh.indices.chunks_exact(3) {
                    let v0 = mesh.vertices[tri[0] as usize];
                    let v1 = mesh.vertices[tri[1] as usize];
                    let v2 = mesh.vertices[tri[2] as usize];
                    let p0 = Vec3::from(v0.position);
                    let p1 = Vec3::from(v1.position);
                    let p2 = Vec3::from(v2.position);
                    let geo_n = (p1 - p0).cross(p2 - p0);
                    assert!(
                        geo_n.dot(Vec3::from(v0.normal)) > 0.0,
                        "Arm triangle has inward winding for {:?}/{:?}",
                        frame,
                        shirt_style
                    );
                }

                // Shirt style color checks
                let skin_f = skin_rgb.to_f32_array();
                let sp_f = shirt_p_rgb.to_f32_array();
                let sp_dark_f = shirt_p_rgb.scale(0.84).to_f32_array();
                let sa_f = shirt_a_rgb.to_f32_array();

                let has_skin = mesh.vertices.iter().any(|v| color_eq(v.color, skin_f));
                let has_primary = mesh.vertices.iter().any(|v| color_eq(v.color, sp_f));
                let has_dark = mesh.vertices.iter().any(|v| color_eq(v.color, sp_dark_f));
                let has_accent = mesh.vertices.iter().any(|v| color_eq(v.color, sa_f));

                assert!(has_skin, "Hand skin missing for {:?}", shirt_style);
                match shirt_style {
                    ShirtStyle::Vest => {
                        assert!(!has_primary && !has_accent, "Vest should have bare arms");
                    }
                    ShirtStyle::TShirt => {
                        assert!(has_primary && !has_accent, "TShirt should have sleeve + bare forearm, no cuff");
                    }
                    ShirtStyle::LongSleeve | ShirtStyle::Hoodie | ShirtStyle::Jacket => {
                        assert!(has_primary && has_accent, "{:?} must have sleeve and accent cuff", shirt_style);
                    }
                    ShirtStyle::Tunic => {
                        assert!(has_primary && has_dark && has_accent, "Tunic must have sleeve, shaded forearm, and accent cuff");
                    }
                }

                last_mesh_for_frame = Some(mesh);
            }

            let m = last_mesh_for_frame.unwrap();
            let mut min = Vec3::splat(f32::MAX);
            let mut max = Vec3::splat(f32::MIN);
            for v in &m.vertices {
                let p = Vec3::from(v.position);
                min = min.min(p);
                max = max.max(p);
            }
            let extent = max - min;
            spans_by_frame.push((frame, extent.x * extent.y * extent.z));
        }

        // BodyFrame arm thickness ordering: Masculine > Neutral > Feminine
        let masc = spans_by_frame.iter().find(|(f, _)| *f == BodyFrame::Masculine).unwrap().1;
        let neut = spans_by_frame.iter().find(|(f, _)| *f == BodyFrame::Neutral).unwrap().1;
        let fem = spans_by_frame.iter().find(|(f, _)| *f == BodyFrame::Feminine).unwrap().1;
        assert!(masc > neut && neut > fem, "Expected masc({}) > neut({}) > fem({})", masc, neut, fem);

        // Light clamping & anim_xform propagation
        let app = CharacterAppearance::default();
        let base = build_first_person_arm_mesh(&app, [1.5, -0.2], Mat4::IDENTITY);
        assert!(base.vertices.iter().all(|v| v.light == [1.0, 0.0]));

        let delta = Vec3::new(-0.1, 0.05, 0.0);
        let animated = build_first_person_arm_mesh(&app, [1.0, 0.0], Mat4::from_translation(delta));
        assert_eq!(base.vertices.len(), animated.vertices.len());
        for (vb, va) in base.vertices.iter().zip(animated.vertices.iter()) {
            let diff = Vec3::from(va.position) - Vec3::from(vb.position);
            assert!((diff - delta).length() < 1e-5);
        }
    }

    #[test]
    fn test_first_person_item_mesh_presets_streams_emissive_and_anim_hook() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);

        // Empty item yields empty ChunkMesh
        assert!(build_first_person_item_mesh(ItemId::EMPTY, &cache, [1.0, 0.0], Mat4::IDENTITY).is_empty());

        // Representative items across all 6 display presets and all 3 render streams
        let cases = [
            (ItemId::STONE, true, false, false),
            (ItemId::GLASS, false, true, false),
            (ItemId::ICE, false, false, true),
            (ItemId::DIAMOND_PICKAXE, true, false, false),
            (ItemId::WOODEN_FISHING_ROD, true, false, false),
            (ItemId::BOW, true, false, false),
            (ItemId::TORCH, true, false, false),
            (ItemId::APPLE, true, false, false),
            (ItemId::MINERS_LANTERN, true, false, false),
        ];

        for (item_id, exp_opaque, exp_cutout, exp_water) in cases {
            let mesh = build_first_person_item_mesh(item_id, &cache, [0.5, 0.25], Mat4::IDENTITY);
            assert_eq!(!mesh.indices.is_empty(), exp_opaque, "opaque mismatch for {:?}", item_id);
            assert_eq!(!mesh.cutout_indices.is_empty(), exp_cutout, "cutout mismatch for {:?}", item_id);
            assert_eq!(!mesh.water_indices.is_empty(), exp_water, "translucent mismatch for {:?}", item_id);

            let all_verts = mesh
                .vertices
                .iter()
                .chain(mesh.cutout_vertices.iter())
                .chain(mesh.water_vertices.iter());
            let mut sum = Vec3::ZERO;
            let mut count = 0usize;
            for v in all_verts {
                let p = Vec3::from(v.position);
                assert!(p.is_finite());
                assert!(Vec3::from(v.normal).is_finite());
                assert!(v.uv[0] >= 0.0 && v.uv[0] <= 1.0 && v.uv[1] >= 0.0 && v.uv[1] <= 1.0);
                assert!(
                    p.z < -VIEWMODEL_ZNEAR && p.z > -VIEWMODEL_ZFAR,
                    "{:?} vertex z={} out of viewmodel frustum",
                    item_id,
                    p.z
                );
                sum += p;
                count += 1;
            }
            assert!(count > 0);
            let center = sum / count as f32;
            assert!(
                center.x > 0.0 && center.y < 0.0 && center.z < -VIEWMODEL_ZNEAR,
                "{:?} viewmodel center {:?} not in lower-right front camera space",
                item_id,
                center
            );

            // Outward CCW winding on all emitted stream triangles
            for (verts, idxs) in [
                (&mesh.vertices, &mesh.indices),
                (&mesh.cutout_vertices, &mesh.cutout_indices),
                (&mesh.water_vertices, &mesh.water_indices),
            ] {
                for tri in idxs.chunks_exact(3) {
                    let v0 = verts[tri[0] as usize];
                    let v1 = verts[tri[1] as usize];
                    let v2 = verts[tri[2] as usize];
                    let p0 = Vec3::from(v0.position);
                    let p1 = Vec3::from(v1.position);
                    let p2 = Vec3::from(v2.position);
                    let n = (p1 - p0).cross(p2 - p0);
                    assert!(
                        n.dot(Vec3::from(v0.normal)) > 0.0,
                        "{:?} triangle has inward winding",
                        item_id
                    );
                }
            }
        }

        // Non-emissive items respond to world eye light (cave darkness & torch light)
        let dark_stone = build_first_person_item_mesh(ItemId::STONE, &cache, [0.0, 0.0], Mat4::IDENTITY);
        assert!(dark_stone.vertices.iter().all(|v| v.light == [0.0, 0.0]));
        let torchlit_pick = build_first_person_item_mesh(ItemId::DIAMOND_PICKAXE, &cache, [0.0, 0.75], Mat4::IDENTITY);
        assert!(torchlit_pick.vertices.iter().all(|v| v.light == [0.0, 0.75]));
        let clamped_stone = build_first_person_item_mesh(ItemId::STONE, &cache, [1.4, -0.1], Mat4::IDENTITY);
        assert!(clamped_stone.vertices.iter().all(|v| v.light == [1.0, 0.0]));

        // Emissive items self-illuminate at [1.0, 1.0] even in total darkness [0.0, 0.0]
        for emissive_id in [
            ItemId::TORCH,
            ItemId::GLOW_CRYSTAL,
            ItemId::SEA_LANTERN,
            ItemId::LAVA_BUCKET,
            ItemId::MINERS_LANTERN,
            ItemId::JACK_O_LANTERN,
            ItemId::ELECTRIC_LAMP,
        ] {
            let m = build_first_person_item_mesh(emissive_id, &cache, [0.0, 0.0], Mat4::IDENTITY);
            assert!(!m.is_empty());
            assert!(
                m.vertices.iter().all(|v| v.light == [1.0, 1.0]),
                "Emissive item {:?} must self-illuminate [1.0, 1.0] in darkness",
                emissive_id
            );
        }

        // anim_xform hook shifts final viewmodel geometry cleanly
        let base_pick = build_first_person_item_mesh(ItemId::DIAMOND_PICKAXE, &cache, [1.0, 0.0], Mat4::IDENTITY);
        let delta = Vec3::new(0.05, -0.08, 0.02);
        let anim_pick = build_first_person_item_mesh(
            ItemId::DIAMOND_PICKAXE,
            &cache,
            [1.0, 0.0],
            Mat4::from_translation(delta),
        );
        assert_eq!(base_pick.vertices.len(), anim_pick.vertices.len());
        for (vb, va) in base_pick.vertices.iter().zip(anim_pick.vertices.iter()) {
            let diff = Vec3::from(va.position) - Vec3::from(vb.position);
            assert!((diff - delta).length() < 1e-5);
        }
    }

    #[test]
    fn test_viewmodel_anim_state_rest_and_reset() {
        let mut anim = crate::ViewmodelAnimState::new(2, ItemId::DIAMOND_PICKAXE);
        assert_eq!(anim.displayed_item(), ItemId::DIAMOND_PICKAXE);

        let rest_input = crate::ViewmodelAnimInput {
            dt: 0.016,
            active_slot: 2,
            held_item: ItemId::DIAMOND_PICKAXE,
            walk_distance: 0.0,
            is_moving_on_ground: false,
            view_bobbing: true,
            swing_progress: 0.0,
            eating_progress: None,
            eating_time: 0.0,
            is_fishing_cast: false,
        };
        let xform = anim.update(&rest_input);
        assert_eq!(xform, Mat4::IDENTITY);
        assert_eq!(anim.displayed_item(), ItemId::DIAMOND_PICKAXE);

        anim.reset(0, ItemId::EMPTY);
        assert_eq!(anim.displayed_item(), ItemId::EMPTY);
        let empty_rest = crate::ViewmodelAnimInput {
            active_slot: 0,
            held_item: ItemId::EMPTY,
            ..rest_input
        };
        assert_eq!(anim.update(&empty_rest), Mat4::IDENTITY);
        assert_eq!(anim.displayed_item(), ItemId::EMPTY);
    }

    #[test]
    fn test_viewmodel_walk_bobbing_figure_eight_and_view_bobbing_setting() {
        let pivot = Vec3::new(0.42, -0.34, -0.60);
        let mut anim = crate::ViewmodelAnimState::new(0, ItemId::STONE);

        let mut walk_dist = 0.0_f32;
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        let mut prev_pos = pivot;
        let dt = 0.016_f32;

        // Walk for ~1.5 seconds (enough for smooth ramp-up and full stride cycle)
        for i in 0..90 {
            walk_dist += dt * 5.5;
            let xf = anim.update(&crate::ViewmodelAnimInput {
                dt,
                active_slot: 0,
                held_item: ItemId::STONE,
                walk_distance: walk_dist,
                is_moving_on_ground: true,
                view_bobbing: true,
                swing_progress: 0.0,
                eating_progress: None,
                eating_time: 0.0,
                is_fishing_cast: false,
            });
            let pos = xf.transform_point3(pivot);
            assert!(pos.is_finite());
            let delta = pos - pivot;
            assert!(delta.length() < 0.15, "Bob offset too large: {:?}", delta);
            if i > 0 {
                assert!(
                    (pos - prev_pos).length() < 0.03,
                    "Walk bob jumped discontinuously: {:?} -> {:?}",
                    prev_pos,
                    pos
                );
            }
            if i >= 15 {
                min_x = min_x.min(delta.x);
                max_x = max_x.max(delta.x);
                min_y = min_y.min(delta.y);
                max_y = max_y.max(delta.y);
            }
            prev_pos = pos;
        }

        // Figure-eight sway covers both negative & positive lateral X and vertical Y
        assert!(min_x < -0.005 && max_x > 0.005, "Expected lateral sway, got [{}, {}]", min_x, max_x);
        assert!(min_y < -0.004 && max_y > 0.004, "Expected vertical sway, got [{}, {}]", min_y, max_y);

        // Stopping movement decays smoothly back to rest
        let stop_first = anim.update(&crate::ViewmodelAnimInput {
            dt,
            active_slot: 0,
            held_item: ItemId::STONE,
            walk_distance: walk_dist,
            is_moving_on_ground: false,
            view_bobbing: true,
            ..Default::default()
        });
        assert!((stop_first.transform_point3(pivot) - prev_pos).length() < 0.03);
        let mut final_stop = stop_first;
        for _ in 0..60 {
            final_stop = anim.update(&crate::ViewmodelAnimInput {
                dt,
                active_slot: 0,
                held_item: ItemId::STONE,
                walk_distance: walk_dist,
                is_moving_on_ground: false,
                view_bobbing: true,
                ..Default::default()
            });
        }
        assert!(final_stop.abs_diff_eq(Mat4::IDENTITY, 1e-5));

        // Disabling view_bobbing yields strictly zero bob offset (even while moving on ground)
        let mut no_bob_anim = crate::ViewmodelAnimState::new(0, ItemId::STONE);
        for step in 1..=30 {
            let xf = no_bob_anim.update(&crate::ViewmodelAnimInput {
                dt,
                active_slot: 0,
                held_item: ItemId::STONE,
                walk_distance: step as f32 * 0.15,
                is_moving_on_ground: true,
                view_bobbing: false,
                ..Default::default()
            });
            assert_eq!(xf, Mat4::IDENTITY, "view_bobbing=false must produce zero bob");
        }

        // Toggling view_bobbing off mid-walk also zeroes bob immediately
        let mut toggled_anim = crate::ViewmodelAnimState::new(0, ItemId::STONE);
        for step in 1..=20 {
            toggled_anim.update(&crate::ViewmodelAnimInput {
                dt,
                active_slot: 0,
                held_item: ItemId::STONE,
                walk_distance: step as f32 * 0.15,
                is_moving_on_ground: true,
                view_bobbing: true,
                ..Default::default()
            });
        }
        let disabled_xf = toggled_anim.update(&crate::ViewmodelAnimInput {
            dt,
            active_slot: 0,
            held_item: ItemId::STONE,
            walk_distance: 21.0 * 0.15,
            is_moving_on_ground: true,
            view_bobbing: false,
            ..Default::default()
        });
        assert_eq!(disabled_xf, Mat4::IDENTITY);
    }

    #[test]
    fn test_viewmodel_swing_arc_arm_and_items_within_frustum() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);
        let app = CharacterAppearance::default();

        let mut anim = crate::ViewmodelAnimState::new(0, ItemId::EMPTY);
        let rest = anim.update(&crate::ViewmodelAnimInput {
            dt: 0.016,
            active_slot: 0,
            held_item: ItemId::EMPTY,
            swing_progress: 0.0,
            ..Default::default()
        });
        assert_eq!(rest, Mat4::IDENTITY);

        let rest_arm = build_first_person_arm_mesh(&app, [1.0, 0.0], rest);
        let rest_arm_center = rest_arm
            .vertices
            .iter()
            .fold(Vec3::ZERO, |acc, v| acc + Vec3::from(v.position))
            / rest_arm.vertices.len() as f32;

        let mid = anim.update(&crate::ViewmodelAnimInput {
            dt: 0.016,
            active_slot: 0,
            held_item: ItemId::EMPTY,
            swing_progress: 0.45,
            ..Default::default()
        });
        assert_ne!(mid, Mat4::IDENTITY);

        let swing_arm = build_first_person_arm_mesh(&app, [1.0, 0.0], mid);
        let swing_arm_center = swing_arm
            .vertices
            .iter()
            .fold(Vec3::ZERO, |acc, v| acc + Vec3::from(v.position))
            / swing_arm.vertices.len() as f32;
        assert!(
            swing_arm_center.x < rest_arm_center.x - 0.05
                && swing_arm_center.z < rest_arm_center.z - 0.03,
            "Expected arm swing inward/forward: rest={:?}, swing={:?}",
            rest_arm_center,
            swing_arm_center
        );

        // Verify arm vertices remain in viewmodel frustum across full swing arc
        for p in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let xf = anim.update(&crate::ViewmodelAnimInput {
                dt: 0.016,
                active_slot: 0,
                held_item: ItemId::EMPTY,
                swing_progress: p,
                ..Default::default()
            });
            let m = build_first_person_arm_mesh(&app, [1.0, 0.0], xf);
            for v in &m.vertices {
                assert!(v.position[2] < -VIEWMODEL_ZNEAR && v.position[2] > -VIEWMODEL_ZFAR);
            }
        }

        // Verify swing_progress = 1.0 returns smoothly to rest
        let end_xf = anim.update(&crate::ViewmodelAnimInput {
            dt: 0.016,
            active_slot: 0,
            held_item: ItemId::EMPTY,
            swing_progress: 1.0,
            ..Default::default()
        });
        assert!(end_xf.abs_diff_eq(Mat4::IDENTITY, 1e-5));

        // Held Item Models also swing inward/forward with non-zero 3D rotation and stay inside frustum
        for item_id in [ItemId::DIAMOND_PICKAXE, ItemId::STONE, ItemId::TORCH] {
            let mut item_anim = crate::ViewmodelAnimState::new(1, item_id);
            let rest_item = build_first_person_item_mesh(item_id, &cache, [1.0, 0.0], Mat4::IDENTITY);
            let rest_center = rest_item
                .vertices
                .iter()
                .fold(Vec3::ZERO, |acc, v| acc + Vec3::from(v.position))
                / rest_item.vertices.len() as f32;

            let xf = item_anim.update(&crate::ViewmodelAnimInput {
                dt: 0.016,
                active_slot: 1,
                held_item: item_id,
                swing_progress: 0.45,
                ..Default::default()
            });
            // Non-trivial rotation verified on vector transformation
            assert!((xf.transform_vector3(Vec3::Y) - Vec3::Y).length() > 0.1);

            let swung = build_first_person_item_mesh(item_id, &cache, [1.0, 0.0], xf);
            let swung_center = swung
                .vertices
                .iter()
                .fold(Vec3::ZERO, |acc, v| acc + Vec3::from(v.position))
                / swung.vertices.len() as f32;
            assert!(
                swung_center.x < rest_center.x - 0.05 && swung_center.z < rest_center.z - 0.03,
                "Expected {:?} swing inward/forward: rest={:?}, swung={:?}",
                item_id,
                rest_center,
                swung_center
            );
            for v in &swung.vertices {
                assert!(v.position[2] < -VIEWMODEL_ZNEAR && v.position[2] > -VIEWMODEL_ZFAR);
            }
        }
    }

    #[test]
    fn test_viewmodel_hotbar_equip_dip_and_raise_swap_timing() {
        let pivot = Vec3::new(0.42, -0.34, -0.60);
        let dt = 0.016_f32;
        let mut anim = crate::ViewmodelAnimState::new(0, ItemId::STONE);

        // 1. Switch slot 0 (STONE) -> slot 1 (DIAMOND_SWORD)
        let mut ys = Vec::new();
        let mut items = Vec::new();
        for _ in 0..40 {
            let xf = anim.update(&crate::ViewmodelAnimInput {
                dt,
                active_slot: 1,
                held_item: ItemId::DIAMOND_SWORD,
                ..Default::default()
            });
            ys.push(xf.transform_point3(pivot).y - pivot.y);
            items.push(anim.displayed_item());
        }

        // Find the bottom of the dip (minimum Y)
        let (min_idx, &min_y) = ys
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap())
            .unwrap();
        assert!(min_y < -0.35, "Expected significant downward dip, got {}", min_y);
        assert!(min_idx > 2, "Expected multi-frame dip before bottom, got idx={}", min_idx);

        // Before bottom: old item stays displayed and Y strictly decreases
        for i in 0..min_idx {
            assert_eq!(items[i], ItemId::STONE, "Swapped too early at frame {}", i);
            if i > 0 {
                assert!(ys[i] < ys[i - 1], "Dip should descend smoothly at frame {}", i);
            }
        }

        // At and after bottom: new item is displayed and Y rises smoothly back to 0
        assert_eq!(items[min_idx], ItemId::DIAMOND_SWORD);
        for i in (min_idx + 1)..ys.len() {
            assert_eq!(items[i], ItemId::DIAMOND_SWORD);
            assert!(ys[i] >= ys[i - 1] - 1e-6, "Raise should ascend smoothly at frame {}", i);
        }
        assert!(ys.last().unwrap().abs() < 1e-5, "Should settle back to rest, got {}", ys.last().unwrap());

        // 2. Same slot item change (EMPTY <-> APPLE) triggers equip dip-and-raise
        let mut pickup = crate::ViewmodelAnimState::new(3, ItemId::EMPTY);
        let first_dip = pickup.update(&crate::ViewmodelAnimInput {
            dt,
            active_slot: 3,
            held_item: ItemId::APPLE,
            ..Default::default()
        });
        assert!(first_dip.transform_point3(pivot).y < pivot.y - 0.01);
        assert_eq!(pickup.displayed_item(), ItemId::EMPTY);
        for _ in 0..30 {
            pickup.update(&crate::ViewmodelAnimInput {
                dt,
                active_slot: 3,
                held_item: ItemId::APPLE,
                ..Default::default()
            });
        }
        assert_eq!(pickup.displayed_item(), ItemId::APPLE);

        // 3. Switching slots with identical item IDs (slot 0 STONE -> slot 1 STONE) still dips
        let mut same_id = crate::ViewmodelAnimState::new(0, ItemId::STONE);
        let dip_same = same_id.update(&crate::ViewmodelAnimInput {
            dt,
            active_slot: 1,
            held_item: ItemId::STONE,
            ..Default::default()
        });
        assert!(dip_same.transform_point3(pivot).y < pivot.y - 0.01);

        // 4. Reverting mid-dip reverses smoothly back up without snapping
        let mut revert = crate::ViewmodelAnimState::new(0, ItemId::STONE);
        let mut y_mid = 0.0;
        for _ in 0..3 {
            y_mid = revert
                .update(&crate::ViewmodelAnimInput {
                    dt,
                    active_slot: 1,
                    held_item: ItemId::DIAMOND_SWORD,
                    ..Default::default()
                })
                .transform_point3(pivot)
                .y;
        }
        assert_eq!(revert.displayed_item(), ItemId::STONE);
        let y_back = revert
            .update(&crate::ViewmodelAnimInput {
                dt,
                active_slot: 0,
                held_item: ItemId::STONE,
                ..Default::default()
            })
            .transform_point3(pivot)
            .y;
        assert!(y_back > y_mid && (y_back - y_mid).abs() < 0.12);
        assert_eq!(revert.displayed_item(), ItemId::STONE);
    }

    #[test]
    fn test_viewmodel_eating_drinking_motion_swing_damping_and_cancel() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);
        let pivot = Vec3::new(0.42, -0.34, -0.60);
        let dt = 0.016_f32;

        for consumable in [ItemId::APPLE, ItemId::HERBAL_TEA] {
            let mut anim = crate::ViewmodelAnimState::new(0, consumable);
            let mut ys = Vec::new();
            let mut last_pos = pivot;

            for step in 1..=35 {
                let t = step as f32 * dt;
                let xf = anim.update(&crate::ViewmodelAnimInput {
                    dt,
                    active_slot: 0,
                    held_item: consumable,
                    eating_progress: Some((t / 1.2).min(1.0)),
                    eating_time: t,
                    ..Default::default()
                });
                let pos = xf.transform_point3(pivot);
                ys.push(pos.y - pivot.y);
                assert!((pos - last_pos).length() < 0.08, "Eating step jumped abruptly");
                last_pos = pos;

                let mesh = build_first_person_item_mesh(consumable, &cache, [1.0, 0.0], xf);
                for v in &mesh.vertices {
                    assert!(v.position[2] < -VIEWMODEL_ZNEAR && v.position[2] > -VIEWMODEL_ZFAR);
                }
            }

            // Moves inward (-X) and upward (+Y) toward mouth
            assert!(last_pos.x < pivot.x - 0.10, "Expected inward shift for {:?}", consumable);
            assert!(last_pos.y > pivot.y + 0.05, "Expected upward shift for {:?}", consumable);

            // Rhythmic chew oscillation occurs once blended in
            let chew_min = ys[10..].iter().copied().fold(f32::MAX, f32::min);
            let chew_max = ys[10..].iter().copied().fold(f32::MIN, f32::max);
            assert!(
                chew_max - chew_min > 0.015,
                "Expected rhythmic chew bobbing for {:?}, span={}",
                consumable,
                chew_max - chew_min
            );

            // Canceling mid-chew returns smoothly without a snap
            let cancel_first = anim.update(&crate::ViewmodelAnimInput {
                dt,
                active_slot: 0,
                held_item: consumable,
                eating_progress: None,
                eating_time: 0.0,
                ..Default::default()
            });
            let first_cancel_pos = cancel_first.transform_point3(pivot);
            assert!(
                (first_cancel_pos - last_pos).length() < 0.08,
                "Cancel snapped abruptly: {:?} -> {:?}",
                last_pos,
                first_cancel_pos
            );

            let mut settle = cancel_first;
            for _ in 0..40 {
                settle = anim.update(&crate::ViewmodelAnimInput {
                    dt,
                    active_slot: 0,
                    held_item: consumable,
                    eating_progress: None,
                    eating_time: 0.0,
                    ..Default::default()
                });
            }
            assert!(settle.abs_diff_eq(Mat4::IDENTITY, 1e-5));
        }

        // Crunch punch_timer pulse (swing_progress) is damped/suppressed during eating
        let mut normal_swing = crate::ViewmodelAnimState::new(0, ItemId::APPLE);
        let normal_0 = normal_swing.update(&crate::ViewmodelAnimInput {
            dt,
            active_slot: 0,
            held_item: ItemId::APPLE,
            swing_progress: 0.0,
            ..Default::default()
        });
        let normal_half = normal_swing.update(&crate::ViewmodelAnimInput {
            dt,
            active_slot: 0,
            held_item: ItemId::APPLE,
            swing_progress: 0.5,
            ..Default::default()
        });
        let normal_delta = (normal_half.transform_point3(pivot) - normal_0.transform_point3(pivot)).length();

        let mut eat_a = crate::ViewmodelAnimState::new(0, ItemId::APPLE);
        let mut eat_b = crate::ViewmodelAnimState::new(0, ItemId::APPLE);
        for step in 1..=20 {
            let t = step as f32 * dt;
            let base_in = crate::ViewmodelAnimInput {
                dt,
                active_slot: 0,
                held_item: ItemId::APPLE,
                eating_progress: Some(t / 1.2),
                eating_time: t,
                ..Default::default()
            };
            eat_a.update(&base_in);
            eat_b.update(&base_in);
        }
        let eat_no_swing = eat_a.update(&crate::ViewmodelAnimInput {
            dt,
            active_slot: 0,
            held_item: ItemId::APPLE,
            eating_progress: Some(0.4),
            eating_time: 0.4,
            swing_progress: 0.0,
            ..Default::default()
        });
        let eat_with_crunch_swing = eat_b.update(&crate::ViewmodelAnimInput {
            dt,
            active_slot: 0,
            held_item: ItemId::APPLE,
            eating_progress: Some(0.4),
            eating_time: 0.4,
            swing_progress: 0.5,
            ..Default::default()
        });
        let eat_delta = (eat_with_crunch_swing.transform_point3(pivot) - eat_no_swing.transform_point3(pivot)).length();
        assert!(
            eat_delta < normal_delta * 0.25,
            "Expected eating to suppress/damp swing pulse: eat_delta={}, normal_delta={}",
            eat_delta,
            normal_delta
        );
    }

    #[test]
    fn test_viewmodel_fishing_rod_cast_tilt_and_non_rod_invariance() {
        let atlas = TextureAtlas::generate_default();
        let block_reg = BlockRegistry::new();
        let item_reg = ItemRegistry::new();
        let cache = ItemModelCache::build(&atlas, &block_reg, &item_reg);
        let pivot = Vec3::new(0.42, -0.34, -0.60);
        let dt = 0.016_f32;

        for rod_id in [
            ItemId::WOODEN_FISHING_ROD,
            ItemId::COPPER_FISHING_ROD,
            ItemId::IRON_FISHING_ROD,
            ItemId::DIAMOND_FISHING_ROD,
        ] {
            let mut anim = crate::ViewmodelAnimState::new(0, rod_id);
            let mut last_xf = Mat4::IDENTITY;
            let mut prev_z_up = 0.0_f32;

            for _ in 1..=25 {
                let xf = anim.update(&crate::ViewmodelAnimInput {
                    dt,
                    active_slot: 0,
                    held_item: rod_id,
                    is_fishing_cast: true,
                    ..Default::default()
                });
                let up_dir = xf.transform_vector3(Vec3::Y);
                assert!(up_dir.z <= prev_z_up + 1e-6, "Tilt should pitch smoothly forward (-Z)");
                prev_z_up = up_dir.z;
                last_xf = xf;

                let mesh = build_first_person_item_mesh(rod_id, &cache, [1.0, 0.0], xf);
                for v in &mesh.vertices {
                    assert!(v.position[2] < -VIEWMODEL_ZNEAR && v.position[2] > -VIEWMODEL_ZFAR);
                }
            }

            // Cast tilt pitches forward (-Z for up-axis) and shifts forward (-Z)
            let cast_up = last_xf.transform_vector3(Vec3::Y);
            assert!(
                cast_up.z < -0.25,
                "Expected forward pitch on {:?}, got up_dir={:?}",
                rod_id,
                cast_up
            );
            assert!(last_xf.transform_point3(pivot).z < pivot.z - 0.02);

            // Reeling in returns smoothly to rest
            let mut reel_xf = last_xf;
            for _ in 0..35 {
                reel_xf = anim.update(&crate::ViewmodelAnimInput {
                    dt,
                    active_slot: 0,
                    held_item: rod_id,
                    is_fishing_cast: false,
                    ..Default::default()
                });
            }
            assert!(reel_xf.abs_diff_eq(Mat4::IDENTITY, 1e-5));
        }

        // Bow and non-rod items never trigger fishing cast tilt
        for non_rod in [ItemId::BOW, ItemId::DIAMOND_SWORD, ItemId::EMPTY] {
            let mut anim = crate::ViewmodelAnimState::new(0, non_rod);
            for _ in 0..20 {
                let xf = anim.update(&crate::ViewmodelAnimInput {
                    dt,
                    active_slot: 0,
                    held_item: non_rod,
                    is_fishing_cast: true,
                    ..Default::default()
                });
                assert_eq!(xf, Mat4::IDENTITY, "{:?} must not apply fishing cast tilt", non_rod);
            }
        }
    }
}
