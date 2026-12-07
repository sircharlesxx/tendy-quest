//! Billary Clinton: the 3 Card Poker dealer in the Tendy Palace Casino (`casino.rs`).
//!
//! Built from the same procedural shapes as Chillary's dealer rig (`chillary.rs`) and tagged with
//! `ChillaryDealerPart`, so `update_chillary_dealers` animates his head and dealing arm too.
//! Look: thick swept-back silver hair, ruddy cheeks and a big rounded nose, a wide grin, navy suit,
//! white shirt, red tie and a little flag pin, with a playing card ready in his dealing hand.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::chillary::{ChillaryDealerLimb, ChillaryDealerPart};

struct BillaryMats {
    skin: Handle<StandardMaterial>,
    blush: Handle<StandardMaterial>,
    suit: Handle<StandardMaterial>,
    shirt: Handle<StandardMaterial>,
    tie: Handle<StandardMaterial>,
    hair: Handle<StandardMaterial>,
    brow: Handle<StandardMaterial>,
    lip: Handle<StandardMaterial>,
    teeth: Handle<StandardMaterial>,
    gold: Handle<StandardMaterial>,
    flag_blue: Handle<StandardMaterial>,
    eye_white: Handle<StandardMaterial>,
    eye_iris: Handle<StandardMaterial>,
    eye_pupil: Handle<StandardMaterial>,
    shoe: Handle<StandardMaterial>,
}

fn mat(materials: &mut Assets<StandardMaterial>, r: f32, g: f32, b: f32, rough: f32) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::srgb(r, g, b),
        perceptual_roughness: rough,
        ..default()
    })
}

fn make_mats(materials: &mut Assets<StandardMaterial>) -> BillaryMats {
    BillaryMats {
        skin: mat(materials, 0.94, 0.72, 0.62, 0.56),
        blush: mat(materials, 0.93, 0.56, 0.52, 0.60),
        suit: mat(materials, 0.08, 0.11, 0.22, 0.62),
        shirt: mat(materials, 0.96, 0.96, 0.98, 0.65),
        tie: mat(materials, 0.74, 0.08, 0.12, 0.45),
        hair: mat(materials, 0.86, 0.86, 0.88, 0.45),
        brow: mat(materials, 0.70, 0.68, 0.66, 0.60),
        lip: mat(materials, 0.78, 0.42, 0.42, 0.40),
        teeth: mat(materials, 0.97, 0.97, 0.95, 0.28),
        gold: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.76, 0.26),
            metallic: 0.8,
            perceptual_roughness: 0.3,
            ..default()
        }),
        flag_blue: mat(materials, 0.12, 0.22, 0.62, 0.5),
        eye_white: mat(materials, 0.97, 0.97, 0.97, 0.3),
        eye_iris: mat(materials, 0.30, 0.44, 0.62, 0.3),
        eye_pupil: mat(materials, 0.04, 0.04, 0.06, 0.3),
        shoe: mat(materials, 0.05, 0.04, 0.04, 0.35),
    }
}

/// Builds a Billary Clinton 3 Card Poker dealer facing `+Z` across the table at `table_idx`.
/// Spawn it under a root tagged `ChillaryDealerPart { kind: BodyRoot }` like Chillary's rig.
pub fn spawn_billary_dealer_rig(
    parent: &mut ChildBuilder,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    table_idx: usize,
) {
    use crate::shapes::{self as sh, Torso};
    let m = make_mats(materials);

    // Suit trousers & polished oxfords
    let leg_mesh = sh::add(meshes, sh::limb_profile(0.68, &[0.118, 0.108, 0.088], 1.0));
    let shoe_mesh = sh::add(meshes, sh::shoe(0.17, 0.10, 0.28));
    for sx in [-0.135_f32, 0.135] {
        parent.spawn((
            Mesh3d(leg_mesh.clone()),
            MeshMaterial3d(m.suit.clone()),
            Transform::from_xyz(sx, 0.35, 0.0),
        ));
        parent.spawn((
            Mesh3d(shoe_mesh.clone()),
            MeshMaterial3d(m.shoe.clone()),
            Transform::from_xyz(sx, 0.055, 0.04),
        ));
    }

    // Broad navy suit jacket with a white shirt front and a red tie
    let jacket = sh::torso(&Torso {
        height: 0.80,
        hip: Vec2::new(0.285, 0.185),
        waist: Vec2::new(0.290, 0.190),
        chest: Vec2::new(0.305, 0.190),
        shoulder: Vec2::new(0.335, 0.175),
        neck: 0.085,
        sq: 0.80,
        chest_fwd: 0.012,
    });
    let shirt_front = sh::radial_shell(&jacket, 0.006, |p| {
        let in_v = sh::smoothstep(0.10, 0.07, p.x.abs() + (0.40 - p.y).max(0.0) * 0.22);
        let front = sh::smoothstep(0.0, 0.06, p.z);
        in_v * front * sh::smoothstep(0.02, 0.14, p.y)
    });
    parent.spawn((
        Mesh3d(sh::add(meshes, jacket)),
        MeshMaterial3d(m.suit.clone()),
        Transform::from_xyz(0.0, 1.03, 0.0),
    ));
    parent.spawn((
        Mesh3d(sh::add(meshes, shirt_front)),
        MeshMaterial3d(m.shirt.clone()),
        Transform::from_xyz(0.0, 1.03, 0.0),
    ));
    // Red tie: knot + blade down the shirt front
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.060, 0.050, 0.030))),
        MeshMaterial3d(m.tie.clone()),
        Transform::from_xyz(0.0, 1.50, 0.185),
    ));
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.072, 0.30, 0.016))),
        MeshMaterial3d(m.tie.clone()),
        Transform::from_xyz(0.0, 1.32, 0.196).with_rotation(Quat::from_rotation_x(-0.10)),
    ));
    // Notched lapels, jacket buttons and a little flag pin on the left lapel
    for sx in [-1.0_f32, 1.0] {
        parent.spawn((
            Mesh3d(meshes.add(Cuboid::new(0.07, 0.30, 0.024))),
            MeshMaterial3d(m.suit.clone()),
            Transform::from_xyz(sx * 0.09, 1.30, 0.178)
                .with_rotation(Quat::from_euler(EulerRot::XYZ, 0.10, sx * 0.15, -sx * 0.26)),
        ));
    }
    let btn_mesh = meshes.add(Cylinder::new(0.016, 0.012));
    for by in [1.05_f32, 0.93] {
        parent.spawn((
            Mesh3d(btn_mesh.clone()),
            MeshMaterial3d(m.suit.clone()),
            Transform::from_xyz(0.0, by, 0.196).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
        ));
    }
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.040, 0.026, 0.010))),
        MeshMaterial3d(m.tie.clone()),
        Transform::from_xyz(-0.13, 1.36, 0.200),
    ));
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.016, 0.013, 0.012))),
        MeshMaterial3d(m.flag_blue.clone()),
        Transform::from_xyz(-0.142, 1.366, 0.202),
    ));

    // Neck & shirt collar
    parent.spawn((
        Mesh3d(sh::add(meshes, sh::limb(0.18, 0.080, 0.086))),
        MeshMaterial3d(m.skin.clone()),
        Transform::from_xyz(0.0, 1.48, -0.01),
    ));
    for sx in [-1.0_f32, 1.0] {
        parent.spawn((
            Mesh3d(meshes.add(Cuboid::new(0.07, 0.045, 0.02))),
            MeshMaterial3d(m.shirt.clone()),
            Transform::from_xyz(sx * 0.045, 1.52, 0.085)
                .with_rotation(Quat::from_euler(EulerRot::XYZ, 0.2, 0.0, sx * 0.5)),
        ));
    }

    // Left arm resting over the rail
    let sleeve_mesh = sh::add(meshes, sh::limb_profile(0.62, &[0.104, 0.094, 0.080], 1.0));
    let cuff_mesh = meshes.add(Cylinder::new(0.074, 0.04));
    parent
        .spawn((
            ChillaryDealerPart {
                table_idx,
                kind: ChillaryDealerLimb::LeftIdleArm,
            },
            Transform::from_xyz(-0.41, 1.38, 0.02)
                .with_rotation(Quat::from_euler(EulerRot::XYZ, -0.48, 0.14, -0.10)),
            Visibility::default(),
        ))
        .with_children(|a| {
            a.spawn((
                Mesh3d(sleeve_mesh.clone()),
                MeshMaterial3d(m.suit.clone()),
                Transform::from_xyz(0.0, -0.25, 0.0),
            ));
            a.spawn((
                Mesh3d(cuff_mesh.clone()),
                MeshMaterial3d(m.shirt.clone()),
                Transform::from_xyz(0.0, -0.55, 0.0),
            ));
            a.spawn((
                Mesh3d(sh::add(meshes, sh::hand(0.086, -1.0, false))),
                MeshMaterial3d(m.skin.clone()),
                Transform::from_xyz(0.0, -0.60, 0.02),
            ));
        });

    // Right dealing arm holding a Tendy Palace card
    parent
        .spawn((
            ChillaryDealerPart {
                table_idx,
                kind: ChillaryDealerLimb::RightDealArm,
            },
            Transform::from_xyz(0.41, 1.38, 0.04)
                .with_rotation(Quat::from_euler(EulerRot::XYZ, -0.78, -0.16, 0.10)),
            Visibility::default(),
        ))
        .with_children(|a| {
            a.spawn((
                Mesh3d(sleeve_mesh.clone()),
                MeshMaterial3d(m.suit.clone()),
                Transform::from_xyz(0.0, -0.25, 0.0),
            ));
            a.spawn((
                Mesh3d(cuff_mesh.clone()),
                MeshMaterial3d(m.shirt.clone()),
                Transform::from_xyz(0.0, -0.55, 0.0),
            ));
            a.spawn((
                Mesh3d(sh::add(meshes, sh::hand(0.086, 1.0, true))),
                MeshMaterial3d(m.skin.clone()),
                Transform::from_xyz(0.0, -0.60, 0.03),
            ));
            a.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.095, 0.006, 0.14))),
                MeshMaterial3d(m.shirt.clone()),
                Transform::from_xyz(-0.02, -0.63, 0.07)
                    .with_rotation(Quat::from_euler(EulerRot::XYZ, 0.35, -0.18, 0.12)),
            ))
            .with_children(|card| {
                card.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.078, 0.003, 0.118))),
                    MeshMaterial3d(m.gold.clone()),
                    Transform::from_xyz(0.0, 0.004, 0.0),
                ));
            });
        });

    // Head (+Z front)
    let (hr, jaw) = (0.262_f32, 0.17_f32);
    parent
        .spawn((
            ChillaryDealerPart {
                table_idx,
                kind: ChillaryDealerLimb::Head,
            },
            Transform::from_xyz(0.0, 1.76, 0.0),
            Visibility::default(),
        ))
        .with_children(|hd| {
            hd.spawn((
                Mesh3d(sh::add(meshes, sh::head(hr, jaw))),
                MeshMaterial3d(m.skin.clone()),
            ));
            for sx in [-1.0_f32, 1.0] {
                hd.spawn((
                    Mesh3d(sh::add(meshes, sh::ear(0.115, sx))),
                    MeshMaterial3d(m.skin.clone()),
                    Transform::from_xyz(sx * 0.245, -0.01, -0.01),
                ));
            }

            // Thick silver hair: full cap, swept-back pompadour and short sides
            hd.spawn((
                Mesh3d(sh::add(meshes, sh::hair_cap(hr, jaw, 0.30, -0.30, 0.10, 0.34))),
                MeshMaterial3d(m.hair.clone()),
            ));
            hd.spawn((
                Mesh3d(sh::add(
                    meshes,
                    sh::superellipsoid(Vec3::new(0.20, 0.075, 0.13), 0.7, 0.8, 18, 10)
                        .deformed(|p| Vec3::new(p.x, p.y - 0.5 * p.x * p.x, p.z)),
                )),
                MeshMaterial3d(m.hair.clone()),
                Transform::from_xyz(0.0, 0.20, 0.10).with_rotation(Quat::from_rotation_x(-0.18)),
            ));
            for sx in [-1.0_f32, 1.0] {
                hd.spawn((
                    Mesh3d(sh::add(meshes, sh::superellipsoid(Vec3::new(0.05, 0.09, 0.12), 0.8, 0.8, 12, 8))),
                    MeshMaterial3d(m.hair.clone()),
                    Transform::from_xyz(sx * 0.225, 0.07, -0.06),
                ));
            }

            // Big rounded nose, ruddy cheeks
            hd.spawn((
                Mesh3d(sh::add(meshes, sh::superellipsoid(Vec3::new(0.045, 0.062, 0.055), 1.0, 1.0, 12, 8))),
                MeshMaterial3d(m.blush.clone()),
                Transform::from_xyz(0.0, -0.012, 0.262),
            ));
            for sx in [-1.0_f32, 1.0] {
                hd.spawn((
                    Mesh3d(meshes.add(Sphere::new(0.05))),
                    MeshMaterial3d(m.blush.clone()),
                    Transform::from_xyz(sx * 0.12, -0.035, 0.195).with_scale(Vec3::new(1.0, 0.7, 0.5)),
                ));
            }

            // Eyes (a friendly squint) & bushy grey brows
            let eye_w = meshes.add(Sphere::new(0.032));
            let eye_i = meshes.add(Sphere::new(0.019));
            let eye_p = meshes.add(Sphere::new(0.011));
            let brow_mesh = sh::add(meshes, sh::arc_bar(0.10, &[0.012, 0.020, 0.020, 0.013], 0.010, 0.012, 0.7));
            for sx in [-1.0_f32, 1.0] {
                hd.spawn((
                    Mesh3d(eye_w.clone()),
                    MeshMaterial3d(m.eye_white.clone()),
                    Transform::from_xyz(sx * 0.090, 0.050, 0.222).with_scale(Vec3::new(1.15, 0.72, 0.65)),
                ));
                hd.spawn((
                    Mesh3d(eye_i.clone()),
                    MeshMaterial3d(m.eye_iris.clone()),
                    Transform::from_xyz(sx * 0.090, 0.048, 0.236).with_scale(Vec3::new(1.0, 0.8, 1.0)),
                ));
                hd.spawn((
                    Mesh3d(eye_p.clone()),
                    MeshMaterial3d(m.eye_pupil.clone()),
                    Transform::from_xyz(sx * 0.090, 0.048, 0.247),
                ));
                hd.spawn((
                    Mesh3d(brow_mesh.clone()),
                    MeshMaterial3d(m.brow.clone()),
                    Transform::from_xyz(sx * 0.090, 0.098, 0.234).with_rotation(Quat::from_rotation_z(sx * 0.10)),
                ));
            }

            // Wide grin with teeth
            hd.spawn((Transform::from_xyz(0.0, -0.105, 0.235), Visibility::default()))
                .with_children(|mo| {
                    mo.spawn((
                        Mesh3d(sh::add(meshes, sh::arc_bar(0.14, &[0.010, 0.020, 0.022, 0.020, 0.010], -0.016, 0.018, 0.75))),
                        MeshMaterial3d(m.lip.clone()),
                    ));
                    mo.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.096, 0.022, 0.024))),
                        MeshMaterial3d(m.teeth.clone()),
                        Transform::from_xyz(0.0, 0.002, 0.006),
                    ));
                });
        });
}
