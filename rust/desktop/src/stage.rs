//! The 3D director's scene, in the original's saved shape (`stage3d`), and a
//! small flat-shaded renderer for it. The same polygons are drawn in the window
//! and rasterised into captures, so both look alike.

use std::f32::consts::{FRAC_PI_2, TAU};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub type Vec3 = [f32; 3];

/// Marker colours, as the original offers them.
pub const COLORS: [&str; 6] = [
    "#22d3ee", "#fb7185", "#f5b942", "#a78bfa", "#34d399", "#fb923c",
];
pub const POSES: [&str; 8] = [
    "idle", "walk", "run", "sit", "dialogue", "action", "crouch", "point",
];
pub const PROP_KINDS: [&str; 10] = [
    "box", "cylinder", "sphere", "wall", "floor", "desk", "chair", "pillar", "stairs", "arch",
];
/// The original's lighting presets.
pub const LIGHTING: [&str; 3] = ["studio", "cyber", "golden"];
/// What a lighting preset changes in this flat rendering.
pub struct Mood {
    pub backdrop: [u8; 3],
    grid: [u8; 3],
    tint: [f32; 3],
}

pub fn mood(stage: &Stage) -> Mood {
    let (backdrop, grid, tint) = match stage.lighting() {
        "cyber" => ([0x09, 0x0b, 0x16], [0x1f, 0x5f, 0x78], [0.75, 0.95, 1.2]),
        "golden" => ([0x18, 0x13, 0x10], [0x52, 0x42, 0x34], [1.2, 0.98, 0.75]),
        _ => ([0x13, 0x15, 0x1d], [0x33, 0x39, 0x4a], [1., 1., 1.]),
    };
    Mood {
        backdrop,
        grid,
        tint,
    }
}
const NEAR: f32 = 0.1;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Actor {
    pub id: String,
    pub label: String,
    pub color: String,
    /// Metres; Y is up and the floor is at 0.
    pub position: Vec3,
    /// Radians. At 0 the figure faces +X.
    pub rotation_y: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uniform_scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pose_preset: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prop {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
    pub color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Camera {
    pub id: String,
    pub label: String,
    pub position: Vec3,
    pub target: Vec3,
    /// Vertical field of view in degrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fov: Option<f32>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Stage {
    pub cameras: Vec<Camera>,
    pub actors: Vec<Actor>,
    pub props: Vec<Prop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_camera_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_camera_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_camera_id: Option<String>,
    pub show_grid: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

fn camera(id: &str, label: &str, position: Vec3, target: Vec3, fov: f32) -> Camera {
    Camera {
        id: id.to_owned(),
        label: label.to_owned(),
        position,
        target,
        fov: Some(fov),
        rest: Map::new(),
    }
}

impl Default for Stage {
    /// The original's starting scene: two actors and four cameras.
    fn default() -> Self {
        let actor = |id: &str, label: &str, color: &str, position, rotation_y| Actor {
            id: id.to_owned(),
            label: label.to_owned(),
            color: color.to_owned(),
            position,
            rotation_y,
            ..Actor::default()
        };
        Self {
            cameras: vec![
                camera("cam-1", "Cam 1 Wide", [3.8, 2.4, 4.2], [0., 1., 0.], 45.),
                camera(
                    "cam-2",
                    "Cam 2 OTS",
                    [-1.8, 1.65, 2.2],
                    [0.6, 1.25, -0.3],
                    40.,
                ),
                camera("cam-3", "Cam 3 Low", [1.6, 0.55, 2.6], [0., 1.55, 0.], 42.),
                camera("cam-4", "Cam 4 Top", [0.2, 5.2, 1.8], [0., 0.5, 0.], 48.),
            ],
            actors: vec![
                actor("actor-a", "Actor A", COLORS[0], [-0.8, 0., 0.3], 0.4),
                actor("actor-b", "Actor B", COLORS[1], [0.8, 0., -0.3], 2.8),
            ],
            props: Vec::new(),
            active_camera_id: Some("cam-1".to_owned()),
            start_camera_id: Some("cam-1".to_owned()),
            end_camera_id: Some("cam-2".to_owned()),
            show_grid: true,
            rest: Map::new(),
        }
    }
}

impl Stage {
    /// The lighting preset in use.
    pub fn lighting(&self) -> &str {
        self.rest
            .get("lightingPreset")
            .and_then(Value::as_str)
            .unwrap_or("studio")
    }

    pub fn active_camera(&self) -> Option<&Camera> {
        self.cameras
            .iter()
            .find(|c| Some(&c.id) == self.active_camera_id.as_ref())
            .or_else(|| self.cameras.first())
    }
}

/// Where the picture is taken from.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov: f32,
}

impl View {
    pub fn of(camera: &Camera) -> Self {
        Self {
            eye: camera.position,
            target: camera.target,
            fov: camera.fov.unwrap_or(45.),
        }
    }

    /// Circles the target: `yaw` around it, `pitch` above it, in radians.
    pub fn orbit(target: Vec3, yaw: f32, pitch: f32, distance: f32) -> Self {
        let eye = [
            target[0] + distance * pitch.cos() * yaw.sin(),
            target[1] + distance * pitch.sin(),
            target[2] + distance * pitch.cos() * yaw.cos(),
        ];
        Self {
            eye,
            target,
            fov: 45.,
        }
    }

    /// Part of the way from this view to `other`.
    pub fn between(self, other: Self, amount: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * amount;
        let point = |a: Vec3, b: Vec3| [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])];
        Self {
            eye: point(self.eye, other.eye),
            target: point(self.target, other.target),
            fov: mix(self.fov, other.fov),
        }
    }
}

/// A filled convex shape on the picture, in pixels.
#[derive(Clone, Debug)]
pub struct Polygon {
    pub points: Vec<[f32; 2]>,
    pub color: [u8; 3],
    depth: f32,
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: Vec3) -> Vec3 {
    let length = dot(a, a).sqrt().max(1e-6);
    [a[0] / length, a[1] / length, a[2] / length]
}

fn rotate(point: Vec3, rotation: Vec3) -> Vec3 {
    let [mut x, mut y, mut z] = point;
    let (s, c) = rotation[0].sin_cos();
    (y, z) = (y * c - z * s, y * s + z * c);
    let (s, c) = rotation[2].sin_cos();
    (x, y) = (x * c - y * s, x * s + y * c);
    let (s, c) = rotation[1].sin_cos();
    (x, z) = (x * c + z * s, -x * s + z * c);
    [x, y, z]
}

pub fn parse_color(text: &str) -> [u8; 3] {
    let hex = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0x9a9a9a);
    let [_, r, g, b] = hex.to_be_bytes();
    [r, g, b]
}

/// One flat face in the world, with the colour before lighting.
struct Face {
    corners: Vec<Vec3>,
    color: [u8; 3],
}

/// A closed solid between two rings of points, plus its end caps.
fn prism(bottom: &[Vec3], top: &[Vec3], color: [u8; 3], faces: &mut Vec<Face>) {
    let count = bottom.len();
    for i in 0..count {
        let next = (i + 1) % count;
        faces.push(Face {
            corners: vec![bottom[i], bottom[next], top[next], top[i]],
            color,
        });
    }
    faces.push(Face {
        corners: bottom.iter().rev().copied().collect(),
        color,
    });
    faces.push(Face {
        corners: top.to_vec(),
        color,
    });
}

/// A ring of `sides` points at height `y`, counter-clockwise seen from below.
fn ring(sides: usize, radius_x: f32, radius_z: f32, y: f32, turn: f32) -> Vec<Vec3> {
    (0..sides)
        .map(|i| {
            let angle = turn + i as f32 / sides as f32 * TAU;
            [radius_x * angle.cos(), y, radius_z * angle.sin()]
        })
        .collect()
}

/// A box of the given size around the origin.
fn block(size: Vec3) -> (Vec<Vec3>, Vec<Vec3>) {
    let turn = TAU / 8.;
    let (x, z) = (
        size[0] / 2. * std::f32::consts::SQRT_2,
        size[2] / 2. * std::f32::consts::SQRT_2,
    );
    (
        ring(4, x, z, -size[1] / 2., turn),
        ring(4, x, z, size[1] / 2., turn),
    )
}

/// Places a solid: turned by `rotation`, then moved to `at`.
fn place(
    solid: (Vec<Vec3>, Vec<Vec3>),
    rotation: Vec3,
    at: Vec3,
    color: [u8; 3],
    faces: &mut Vec<Face>,
) {
    let put = |points: Vec<Vec3>| -> Vec<Vec3> {
        points
            .into_iter()
            .map(|p| add(rotate(p, rotation), at))
            .collect()
    };
    prism(&put(solid.0), &put(solid.1), color, faces);
}

fn sphere(radius: f32, at: Vec3, color: [u8; 3], faces: &mut Vec<Face>) {
    const BANDS: usize = 6;
    let band = |i: usize| {
        let angle = -FRAC_PI_2 + i as f32 / BANDS as f32 * 2. * FRAC_PI_2;
        let size = radius * angle.cos().max(0.04);
        ring(10, size, size, radius * angle.sin(), 0.)
            .into_iter()
            .map(|p| add(p, at))
            .collect::<Vec<_>>()
    };
    for i in 0..BANDS {
        let (low, high) = (band(i), band(i + 1));
        for side in 0..low.len() {
            let next = (side + 1) % low.len();
            faces.push(Face {
                corners: vec![low[side], low[next], high[next], high[side]],
                color,
            });
        }
    }
}

/// How a pose bends the figure, in radians.
struct Pose {
    lean: f32,
    arms: [f32; 2],
    elbows: [f32; 2],
    legs: [f32; 2],
    knees: [f32; 2],
    hip: f32,
}

fn pose(name: &str) -> Pose {
    let still = Pose {
        lean: 0.,
        arms: [0.08, 0.08],
        elbows: [0.15, 0.15],
        legs: [0., 0.],
        knees: [0., 0.],
        hip: 0.92,
    };
    match name {
        "walk" => Pose {
            arms: [-0.4, 0.4],
            legs: [0.4, -0.4],
            knees: [0.1, 0.35],
            hip: 0.89,
            ..still
        },
        "run" => Pose {
            lean: 0.3,
            arms: [-0.9, 0.9],
            elbows: [1.3, 1.3],
            legs: [0.85, -0.6],
            knees: [0.5, 1.2],
            hip: 0.86,
        },
        "sit" => Pose {
            arms: [0.35, 0.35],
            elbows: [0.9, 0.9],
            legs: [1.5, 1.5],
            knees: [1.5, 1.5],
            hip: 0.52,
            ..still
        },
        "dialogue" => Pose {
            arms: [0.5, 0.15],
            elbows: [1.4, 0.5],
            ..still
        },
        "action" => Pose {
            lean: 0.25,
            arms: [1.5, -0.7],
            elbows: [0.4, 1.5],
            legs: [0.55, -0.5],
            knees: [0.7, 0.3],
            hip: 0.82,
        },
        "crouch" => Pose {
            lean: 0.5,
            arms: [0.7, 0.7],
            elbows: [0.9, 0.9],
            legs: [1.3, 1.1],
            knees: [2.1, 1.9],
            hip: 0.55,
        },
        "point" => Pose {
            arms: [1.55, 0.08],
            elbows: [0., 0.15],
            ..still
        },
        _ => still,
    }
}

/// A limb hanging from `from`, swung forward (+X) by `angle`. Returns its end.
fn limb(
    from: Vec3,
    angle: f32,
    length: f32,
    width: f32,
    faces: &mut Vec<Face>,
    color: [u8; 3],
) -> Vec3 {
    let along = [angle.sin() * length, -angle.cos() * length, 0.];
    let end = add(from, along);
    let middle = add(from, [along[0] / 2., along[1] / 2., 0.]);
    let shape = (
        ring(6, width * 0.45, width * 0.45, -length / 2., 0.),
        ring(6, width * 0.55, width * 0.55, length / 2., 0.),
    );
    place(shape, [0., 0., angle], middle, color, faces);
    sphere(width * 0.55, from, color, faces);
    end
}

/// The mannequin, built facing +X with its feet at the origin.
fn figure(actor: &Actor) -> Vec<Face> {
    let color = parse_color(&actor.color);
    let bend = pose(actor.pose_preset.as_deref().unwrap_or("idle"));
    let mut faces = Vec::new();
    let hip = [0., bend.hip, 0.];
    place(block([0.2, 0.14, 0.3]), [0.; 3], hip, color, &mut faces);
    let spine = |up: f32| [bend.lean.sin() * up, bend.hip + bend.lean.cos() * up, 0.];
    let torso = (ring(8, 0.1, 0.14, -0.24, 0.), ring(8, 0.13, 0.21, 0.24, 0.));
    place(torso, [0., 0., -bend.lean], spine(0.32), color, &mut faces);
    sphere(0.13, spine(0.74), color, &mut faces);
    // The nose, so the facing can be read.
    place(
        block([0.06, 0.04, 0.04]),
        [0.; 3],
        add(spine(0.73), [0.13, 0., 0.]),
        color,
        &mut faces,
    );
    for (side, z) in [(0, -0.26), (1, 0.26)] {
        let shoulder = add(spine(0.52), [0., 0., z]);
        let elbow = limb(shoulder, bend.arms[side], 0.3, 0.09, &mut faces, color);
        let hand = limb(
            elbow,
            bend.arms[side] + bend.elbows[side],
            0.28,
            0.075,
            &mut faces,
            color,
        );
        sphere(0.05, hand, color, &mut faces);
        let top = add(hip, [0., -0.04, z * 0.42]);
        let knee = limb(top, bend.legs[side], 0.43, 0.13, &mut faces, color);
        let ankle = limb(
            knee,
            bend.legs[side] - bend.knees[side],
            0.43,
            0.1,
            &mut faces,
            color,
        );
        place(
            block([0.2, 0.07, 0.11]),
            [0.; 3],
            add(ankle, [0.05, 0., 0.]),
            color,
            &mut faces,
        );
    }
    let scale = actor.uniform_scale.unwrap_or(1.);
    for face in &mut faces {
        for corner in &mut face.corners {
            let sized = [corner[0] * scale, corner[1] * scale, corner[2] * scale];
            *corner = add(rotate(sized, [0., actor.rotation_y, 0.]), actor.position);
        }
    }
    faces
}

fn furniture(prop: &Prop, faces: &mut Vec<Face>) {
    let color = parse_color(&prop.color);
    let mut parts = Vec::new();
    let part = |size: Vec3, at: Vec3, parts: &mut Vec<Face>| {
        place(block(size), [0.; 3], at, color, parts);
    };
    // Each shape stands on its position.
    match prop.kind.as_str() {
        "cylinder" | "pillar" => {
            let (radius, height) = if prop.kind == "pillar" {
                (0.2, 2.4)
            } else {
                (0.35, 0.8)
            };
            let shape = (
                ring(12, radius, radius, 0., 0.),
                ring(12, radius, radius, height, 0.),
            );
            place(shape, [0.; 3], [0.; 3], color, &mut parts);
        }
        "sphere" => sphere(0.4, [0., 0.4, 0.], color, &mut parts),
        "wall" => part([4.2, 2.8, 0.18], [0., 1.4, 0.], &mut parts),
        "floor" => part([7.5, 0.08, 7.5], [0., -0.04, 0.], &mut parts),
        "stairs" => {
            for step in 0..6 {
                let height = 0.25 * (step + 1) as f32;
                let depth = -1. + (step as f32 + 0.5) / 3.;
                part([1.5, height, 1. / 3.], [0., height / 2., depth], &mut parts);
            }
        }
        "arch" => {
            part([0.38, 2.3, 0.42], [-1.05, 1.15, 0.], &mut parts);
            part([0.38, 2.3, 0.42], [1.05, 1.15, 0.], &mut parts);
            part([2.65, 0.24, 0.46], [0., 3.45, 0.], &mut parts);
            // The curve, as short blocks along a half circle.
            for piece in 0..12 {
                let angle = (piece as f32 + 0.5) / 12. * TAU / 2.;
                let at = [1.05 * angle.cos(), 2.3 + 1.05 * angle.sin(), 0.];
                place(
                    block([0.3, 0.34, 0.4]),
                    [0., 0., angle],
                    at,
                    color,
                    &mut parts,
                );
            }
        }
        "desk" => {
            part([1.6, 0.07, 0.85], [0., 0.75, 0.], &mut parts);
            for (x, z) in [(-0.72, -0.34), (0.72, -0.34), (-0.72, 0.34), (0.72, 0.34)] {
                part([0.06, 0.72, 0.06], [x, 0.36, z], &mut parts);
            }
        }
        "chair" => {
            part([0.5, 0.05, 0.5], [0., 0.46, 0.], &mut parts);
            part([0.06, 0.55, 0.5], [-0.22, 0.76, 0.], &mut parts);
            for (x, z) in [(-0.2, -0.2), (0.2, -0.2), (-0.2, 0.2), (0.2, 0.2)] {
                part([0.05, 0.44, 0.05], [x, 0.22, z], &mut parts);
            }
        }
        _ => part([0.8, 0.8, 0.8], [0., 0.4, 0.], &mut parts),
    }
    for face in &mut parts {
        for corner in &mut face.corners {
            let sized = [
                corner[0] * prop.scale[0],
                corner[1] * prop.scale[1],
                corner[2] * prop.scale[2],
            ];
            *corner = add(rotate(sized, prop.rotation), prop.position);
        }
    }
    faces.append(&mut parts);
}

/// Turns world points into the camera's own axes.
struct Lens {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    focal: f32,
    center: [f32; 2],
}

impl Lens {
    fn new(view: View, width: f32, height: f32) -> Self {
        let forward = unit(sub(view.target, view.eye));
        let right = unit(cross(forward, [0., 1., 0.]));
        Self {
            eye: view.eye,
            right,
            up: cross(right, forward),
            forward,
            focal: height / 2. / (view.fov.to_radians() / 2.).tan(),
            center: [width / 2., height / 2.],
        }
    }

    fn local(&self, point: Vec3) -> Vec3 {
        let from = sub(point, self.eye);
        [
            dot(from, self.right),
            dot(from, self.up),
            dot(from, self.forward),
        ]
    }

    fn screen(&self, local: Vec3) -> [f32; 2] {
        [
            self.center[0] + local[0] / local[2] * self.focal,
            self.center[1] - local[1] / local[2] * self.focal,
        ]
    }
}

/// Where a world point lands on the picture, if it is in front of the camera.
pub fn project(view: View, width: f32, height: f32, point: Vec3) -> Option<[f32; 2]> {
    let lens = Lens::new(view, width, height);
    let local = lens.local(point);
    (local[2] > NEAR).then(|| lens.screen(local))
}

/// Where the line of sight through a picture point meets the floor, as x and z.
pub fn floor_point(view: View, width: f32, height: f32, at: [f32; 2]) -> Option<[f32; 2]> {
    let lens = Lens::new(view, width, height);
    let across = (at[0] - lens.center[0]) / lens.focal;
    let down = (at[1] - lens.center[1]) / lens.focal;
    let ray: Vec3 =
        std::array::from_fn(|i| lens.forward[i] + lens.right[i] * across - lens.up[i] * down);
    // A ray at or above the horizon never lands.
    let distance = -lens.eye[1] / ray[1];
    (ray[1] < -0.001 && distance > 0.).then(|| {
        [
            lens.eye[0] + ray[0] * distance,
            lens.eye[2] + ray[2] * distance,
        ]
    })
}

fn grid(lens: &Lens, color: [u8; 3], out: &mut Vec<Polygon>) {
    const HALF: i32 = 8;
    for i in -HALF..=HALF {
        let (at, far) = (i as f32, HALF as f32);
        for (from, to) in [
            ([at, 0., -far], [at, 0., far]),
            ([-far, 0., at], [far, 0., at]),
        ] {
            let (mut a, mut b) = (lens.local(from), lens.local(to));
            if a[2] < NEAR && b[2] < NEAR {
                continue;
            }
            // Cut the part behind the camera away.
            let (start, end) = (a, b);
            for (near, other) in [(&mut a, end), (&mut b, start)] {
                if near[2] < NEAR {
                    let t = (NEAR - near[2]) / (other[2] - near[2]);
                    for axis in 0..3 {
                        near[axis] += (other[axis] - near[axis]) * t;
                    }
                }
            }
            let (a, b) = (lens.screen(a), lens.screen(b));
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = dx.hypot(dy).max(1e-3);
            let (ox, oy) = (-dy / length * 0.6, dx / length * 0.6);
            out.push(Polygon {
                points: vec![
                    [a[0] + ox, a[1] + oy],
                    [b[0] + ox, b[1] + oy],
                    [b[0] - ox, b[1] - oy],
                    [a[0] - ox, a[1] - oy],
                ],
                color,
                depth: f32::MAX,
            });
        }
    }
}

/// What is left of a shape, in camera space, in front of the near plane.
fn clip(corners: &[Vec3]) -> Vec<Vec3> {
    let mut kept = Vec::with_capacity(corners.len() + 1);
    for (i, &a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        if a[2] > NEAR {
            kept.push(a);
        }
        if (a[2] > NEAR) != (b[2] > NEAR) {
            let t = (NEAR - a[2]) / (b[2] - a[2]);
            // Just in front, so that it can still be projected.
            let mut cut: Vec3 = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            cut[2] = NEAR + 1e-3;
            kept.push(cut);
        }
    }
    kept
}

/// Lights the faces and puts them on the picture, farthest first.
fn shade(faces: Vec<Face>, lens: &Lens, eye: Vec3, tint: [f32; 3]) -> Vec<Polygon> {
    let light = unit([0.5, 0.85, 0.4]);
    let mut shapes: Vec<Polygon> = faces
        .into_iter()
        .filter_map(|face| {
            let locals: Vec<Vec3> = face.corners.iter().map(|&c| lens.local(c)).collect();
            let locals = clip(&locals);
            if locals.len() < 3 {
                return None;
            }
            let normal = unit(cross(
                sub(face.corners[1], face.corners[0]),
                sub(face.corners[2], face.corners[0]),
            ));
            // The winding of the rings differs, so light both sides alike.
            let toward = sub(eye, face.corners[0]);
            let normal = if dot(normal, toward) < 0. {
                [-normal[0], -normal[1], -normal[2]]
            } else {
                normal
            };
            let lit = 0.35 + 0.65 * dot(normal, light).max(0.);
            let color =
                std::array::from_fn(|i| (f32::from(face.color[i]) * lit * tint[i]).min(255.) as u8);
            Some(Polygon {
                points: locals.iter().map(|&l| lens.screen(l)).collect(),
                color,
                depth: locals.iter().map(|l| l[2]).sum::<f32>() / locals.len() as f32,
            })
        })
        .collect();
    shapes.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    shapes
}

/// The scene as polygons, in the order to paint them.
pub fn render(stage: &Stage, view: View, width: f32, height: f32) -> Vec<Polygon> {
    let lens = Lens::new(view, width, height);
    let tint = mood(stage).tint;
    let mut floors = Vec::new();
    let mut faces = Vec::new();
    for actor in stage.actors.iter().filter(|a| a.visible != Some(false)) {
        faces.append(&mut figure(actor));
    }
    for prop in stage.props.iter().filter(|p| p.visible != Some(false)) {
        let under = if prop.kind == "floor" {
            &mut floors
        } else {
            &mut faces
        };
        furniture(prop, under);
    }
    // Floors are painted first: a wide face has no one depth to sort by.
    let mut out = shade(floors, &lens, view.eye, tint);
    if stage.show_grid {
        grid(&lens, mood(stage).grid, &mut out);
    }
    out.append(&mut shade(faces, &lens, view.eye, tint));
    out
}

/// Draws the scene into RGB pixels.
pub fn rasterize(stage: &Stage, view: View, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = mood(stage).backdrop.repeat(width * height);
    for shape in render(stage, view, width as f32, height as f32) {
        let ys = shape.points.iter().map(|p| p[1]);
        let top = ys.clone().fold(f32::MAX, f32::min).max(0.) as usize;
        let bottom = (ys.fold(f32::MIN, f32::max).max(0.) as usize).min(height.saturating_sub(1));
        for row in top..=bottom {
            let y = row as f32 + 0.5;
            let (mut left, mut right) = (f32::MAX, f32::MIN);
            for i in 0..shape.points.len() {
                let (a, b) = (shape.points[i], shape.points[(i + 1) % shape.points.len()]);
                if (a[1] <= y) != (b[1] <= y) {
                    let x = a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                    (left, right) = (left.min(x), right.max(x));
                }
            }
            if right < 0. || left >= width as f32 || left > right {
                continue;
            }
            let from = left.max(0.).round() as usize;
            let to = (right.round().max(0.) as usize).min(width);
            for x in from..to {
                let at = (row * width + x) * 3;
                pixels[at..at + 3].copy_from_slice(&shape.color);
            }
        }
    }
    pixels
}

/// The picture as a PNG file.
pub fn png(stage: &Stage, view: View, width: usize, height: usize) -> Result<Vec<u8>> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, u32::try_from(width)?, u32::try_from(height)?);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()?
        .write_image_data(&rasterize(stage, view, width, height))?;
    Ok(file)
}

/// A camera move from `from` to `to` as an MP4, made with FFmpeg.
pub fn record(
    stage: &Stage,
    from: View,
    to: View,
    size: (usize, usize),
    seconds: f32,
    target: &std::path::Path,
) -> Result<()> {
    use std::{io::Write as _, process::Stdio};

    const FPS: f32 = 24.;
    let (width, height) = size;
    let mut command = crate::thumbs::ffmpeg();
    command
        .args([
            "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s",
        ])
        .arg(format!("{width}x{height}"))
        .args(["-r", "24", "-i", "pipe:0", "-pix_fmt", "yuv420p"])
        .arg(target)
        .stdin(Stdio::piped());
    let mut child = command.spawn()?;
    let mut input = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("FFmpeg has no input"))?;
    let frames = (seconds * FPS) as usize;
    for frame in 0..frames {
        let t = frame as f32 / (frames.max(2) - 1) as f32;
        // Ease in and out.
        let eased = t * t * (3. - 2. * t);
        input.write_all(&rasterize(stage, from.between(to, eased), width, height))?;
    }
    drop(input);
    anyhow::ensure!(child.wait()?.success(), "FFmpeg could not encode the move");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_scene_is_seen_by_its_first_camera() {
        let stage = Stage::default();
        let view = View::of(stage.active_camera().unwrap());
        let pixels = rasterize(&stage, view, 320, 180);
        let drawn: Vec<&[u8]> = pixels
            .chunks(3)
            .filter(|p| *p != mood(&stage).backdrop && *p != mood(&stage).grid)
            .collect();
        // Actor A is cyan and actor B is pink.
        let cyan = drawn.iter().filter(|p| p[1] > p[0]).count();
        let pink = drawn.iter().filter(|p| p[0] > p[1]).count();
        assert!(cyan > 200 && pink > 200, "cyan {cyan}, pink {pink}");
        let middle = project(view, 320., 180., view.target).unwrap();
        assert!((middle[0] - 160.).abs() < 0.5 && (middle[1] - 90.).abs() < 0.5);
    }

    #[test]
    fn hiding_and_posing_change_the_picture() {
        let mut stage = Stage::default();
        let view = View::of(&stage.cameras[0]);
        let before = rasterize(&stage, view, 160, 90);
        stage.actors[0].pose_preset = Some("sit".to_owned());
        assert_ne!(before, rasterize(&stage, view, 160, 90));
        for actor in &mut stage.actors {
            actor.visible = Some(false);
        }
        stage.show_grid = false;
        assert!(render(&stage, view, 160., 90.).is_empty());
    }

    #[test]
    fn the_saved_shape_matches_the_original() {
        let value = serde_json::to_value(Stage::default()).unwrap();
        assert_eq!(value["activeCameraId"], "cam-1");
        assert_eq!(value["actors"][0]["position"][0], -0.8_f32);
        assert!(value["actors"][0].get("rotationY").is_some());
        let again: Stage = serde_json::from_value(value).unwrap();
        assert_eq!(again, Stage::default());
    }

    #[test]
    fn the_floor_under_a_point_projects_back_to_it() {
        let view = View::orbit([0., 0.9, 0.], 0.7, 0.35, 6.);
        let [x, z] = floor_point(view, 800., 600., [500., 450.]).unwrap();
        let [px, py] = project(view, 800., 600., [x, 0., z]).unwrap();
        assert!(
            (px - 500.).abs() < 0.5 && (py - 450.).abs() < 0.5,
            "{px} {py}"
        );
        assert!(floor_point(view, 800., 600., [400., -900.]).is_none());
    }
}
