use blockgame_core::{
    character::{CharacterAppearance, ShirtStyle},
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
}
