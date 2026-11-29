//! A live 3D preview of the LEDs in the Rerun viewer.

use std::f64::consts::TAU;

use rerun::Points3D;
use rerun::RecordingStream;
use rerun::components::PointShading;

use crate::cone::Cone;
use crate::error::Error;
use crate::positions::Led;

/// The LEDs logged once, as faint dots in their groups, ready to be lit frame by frame.
///
/// With a cone, the tree is drawn so an LED off it shows as off the tree rather than as a color
/// to remember: as a wireframe of its surface, or with `occlude` as a solid cone just inside it
/// that hides the LEDs behind the tree, so the effect reads as it would from one side. Every dot
/// carries its index for hover.
pub struct Preview {
    stream: RecordingStream,
    positions: Vec<[f32; 3]>,
    labels: Vec<String>,
    groups: Vec<(Group, Vec<usize>)>,
}

impl Preview {
    pub fn new(
        stream: RecordingStream,
        leds: &[Led],
        cone: Option<&Cone>,
        occlude: bool,
    ) -> Result<Self, Error> {
        stream.log_static("/", &rerun::ViewCoordinates::RIGHT_HAND_Y_UP())?;
        // f32 is all the viewer takes, and millimeters survive it.
        #[allow(clippy::cast_possible_truncation)]
        let positions = leds.iter().map(|l| [l.x as f32, l.y as f32, l.z as f32]).collect();
        let preview = Self {
            stream,
            positions,
            labels: leds.iter().map(label).collect(),
            groups: groups(leds),
        };
        for (group, indices) in &preview.groups {
            preview.stream.log_static(
                format!("sockets/{}", group.name()),
                &preview
                    .points(indices)
                    .with_colors([group.socket_color()])
                    .with_radii([SOCKET_RADIUS]),
            )?; // cov-excl-line: logging fails only to serialize.
        }

        let Some(cone) = cone else {
            return Ok(preview);
        };
        let (low, high) = span(leds, cone);
        if occlude {
            // The solid cone in place of the wireframe, not alongside it: Rerun draws line strips
            // over meshes, so the two together read as a gridded cone rather than a tree.
            let mesh = cone_mesh(cone, low, high, CONE_INSET);
            preview.stream.log_static(
                "tree",
                &rerun::Mesh3D::new(mesh.positions)
                    .with_triangle_indices(mesh.faces)
                    .with_vertex_normals(mesh.normals)
                    .with_albedo_factor(CONE_COLOR),
            )?; // cov-excl-line: logging fails only to serialize.
        } else {
            preview.stream.log_static(
                "tree",
                &rerun::LineStrips3D::new(wireframe(cone, low, high))
                    .with_colors([CONE_COLOR])
                    .with_radii([0.002]),
            )?; // cov-excl-line: logging fails only to serialize.
        }
        Ok(preview)
    }

    /// Show one unscaled RGB frame at `t` seconds; black LEDs are left out.
    pub fn show(&self, t: f64, frame: &[u8]) -> Result<(), Error> {
        self.stream.set_duration_secs("t", t);
        let (pixels, _) = frame.as_chunks::<3>();
        for (group, indices) in &self.groups {
            let lit = lit(indices, pixels);
            self.stream.log(
                format!("leds/{}", group.name()),
                &self
                    .points(&lit)
                    .with_colors(lit.iter().filter_map(|&i| pixels.get(i).copied()))
                    .with_radii([LED_RADIUS])
                    .with_point_shading(group.shading()),
            )?; // cov-excl-line: logging fails only to serialize, and these points always do.
        }
        Ok(())
    }

    fn points(&self, indices: &[usize]) -> Points3D {
        Points3D::new(indices.iter().filter_map(|&i| self.positions.get(i).copied()))
            .with_labels(indices.iter().filter_map(|&i| self.labels.get(i).cloned()))
            .with_show_labels(false)
    }
}

/// What kind of guess an LED's position is, if it is one. Each kind gets its own color in the
/// preview; the warm ones are the guesses to distrust most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Seen,
    Suspect,
    Extrapolated,
    Interpolated,
}

impl Group {
    /// The order the groups are logged in.
    pub const ALL: [Self; 4] = [Self::Seen, Self::Suspect, Self::Extrapolated, Self::Interpolated];

    pub fn of(led: &Led) -> Self {
        if led.views > 0 {
            Self::Seen
        } else if led.suspect {
            Self::Suspect
        } else if led.extrapolated {
            Self::Extrapolated
        } else {
            Self::Interpolated
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Seen => "seen",
            Self::Suspect => "suspect",
            Self::Extrapolated => "extrapolated",
            Self::Interpolated => "interpolated",
        }
    }

    /// Unlit LEDs show as faint dots, so the strand's shape stays visible when the effect is dark.
    fn socket_color(self) -> [u8; 3] {
        match self {
            Self::Seen => [60, 60, 60],
            Self::Suspect => [220, 50, 50],
            Self::Extrapolated => [230, 140, 40],
            Self::Interpolated => [150, 50, 150],
        }
    }

    fn shading(self) -> PointShading {
        match self {
            Self::Seen => PointShading::Gradient,
            Self::Suspect | Self::Extrapolated | Self::Interpolated => PointShading::Flat,
        }
    }
}

/// Indices into `leds` for each group that has any, in [`Group::ALL`] order.
pub fn groups(leds: &[Led]) -> Vec<(Group, Vec<usize>)> {
    Group::ALL
        .into_iter()
        .map(|group| {
            let indices = (0..leds.len()).filter(|&i| leds.get(i).map(Group::of) == Some(group));
            (group, indices.collect::<Vec<_>>())
        })
        .filter(|(_, indices)| !indices.is_empty())
        .collect()
}

pub fn label(led: &Led) -> String {
    match (Group::of(led), led.views) {
        (Group::Seen, 1) => format!("LED {}, 1 view", led.index),
        (Group::Seen, views) => format!("LED {}, {views} views", led.index),
        (group, _) => format!("LED {}, {}", led.index, group.name()),
    }
}

const SOCKET_RADIUS: f32 = 0.006;
const LED_RADIUS: f32 = 0.015;
const CONE_COLOR: [u8; 3] = [70, 110, 70];
const CONE_RINGS: u32 = 6;
const CONE_RIBS: u32 = 12;
const CONE_SEGMENTS: u32 = 48;
/// The occluding mesh sits this far inside the fitted surface, in meters. The tree's LEDs sit on
/// branches at varying depth, so a quarter of them are more than 2 cm inside a cone fit through
/// them all; 8 cm clears all but the deepest few.
const CONE_INSET: f64 = 0.08;

/// The indices in `indices` whose pixel isn't black.
fn lit(indices: &[usize], pixels: &[[u8; 3]]) -> Vec<usize> {
    indices.iter().copied().filter(|&i| pixels.get(i).is_some_and(|p| *p != [0; 3])).collect()
}

/// The heights to draw the tree between: from the lowest LED up to the highest, or to the apex
/// if that's lower. LEDs above the apex, from a bad fit or a hand-edited file, are off the tree
/// by definition, and the tree doesn't follow them there.
fn span(leds: &[Led], cone: &Cone) -> (f64, f64) {
    let low = leds.iter().map(|l| l.y).fold(f64::INFINITY, f64::min);
    let high = leds.iter().map(|l| l.y).fold(f64::NEG_INFINITY, f64::max).min(cone.apex_y);
    (low, high)
}

/// A point at height `y`, `radius` from the cone's axis, `theta` radians around it from +z
/// toward +x.
fn around(cone: &Cone, y: f64, radius: f64, theta: f64) -> [f32; 3] {
    #[allow(clippy::cast_possible_truncation)]
    let point = [
        (cone.axis_x + radius * theta.sin()) as f32,
        y as f32,
        (cone.axis_z + radius * theta.cos()) as f32,
    ];
    point
}

/// `n` angles evenly around a circle, from 0; with `closed`, the last is 2 pi, back at the start.
fn angles(n: u32, closed: bool) -> impl Iterator<Item = f64> {
    let steps = if closed { n.saturating_sub(1) } else { n };
    (0..n).map(move |k| TAU * f64::from(k) / f64::from(steps))
}

/// Rings and ribs over the cone's surface, from `low` up to `high`.
fn wireframe(cone: &Cone, low: f64, high: f64) -> Vec<Vec<[f32; 3]>> {
    let ring_heights = (0..CONE_RINGS)
        .map(|k| low + (high - low) * f64::from(k) / f64::from(CONE_RINGS.saturating_sub(1)));
    let rings = ring_heights.map(|y| {
        angles(CONE_SEGMENTS, true).map(|theta| around(cone, y, cone.radius(y), theta)).collect()
    });
    let ribs = angles(CONE_RIBS, false)
        .map(|theta| [low, high].map(|y| around(cone, y, cone.radius(y), theta)).to_vec());
    rings.chain(ribs).collect()
}

struct Mesh {
    positions: Vec<[f32; 3]>,
    faces: Vec<[u32; 3]>,
    normals: Vec<[f32; 3]>,
}

/// The cone's slant from `low` to `high`, every radius shrunk by `inset` meters, with unit normals
/// facing outward. Inset so the LEDs, which sit on or near the surface, are outside it and the
/// viewer's depth test puts the far side of the tree behind it.
fn cone_mesh(cone: &Cone, low: f64, high: f64, inset: f64) -> Mesh {
    let apex = around(cone, high, 0.0, 0.0);
    let base = angles(CONE_SEGMENTS, false).map(|t| around(cone, low, cone.radius(low) - inset, t));
    // A cone's slant normal points out from the axis and up, in the ratio of radius to height.
    let slant = 1.0 / cone.slope.hypot(1.0);
    #[allow(clippy::cast_possible_truncation)]
    let normal =
        |t: f64| [(slant * t.sin()) as f32, (cone.slope * slant) as f32, (slant * t.cos()) as f32];
    Mesh {
        positions: std::iter::once(apex).chain(base).collect(),
        faces: (1..=CONE_SEGMENTS)
            .zip((2..=CONE_SEGMENTS).chain([1]))
            .map(|(k, next)| [0, k, next])
            .collect(),
        normals: std::iter::once([0.0; 3])
            .chain(angles(CONE_SEGMENTS, false).map(normal))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use rerun::RecordingStreamBuilder;

    use super::*;

    fn led(index: usize, y: f64, views: u32, suspect: bool, extrapolated: bool) -> Led {
        Led { index, x: 0.5, y, z: 0.0, views, suspect, extrapolated }
    }

    fn leds() -> Vec<Led> {
        vec![
            led(0, 0.0, 2, false, false),
            led(1, 1.0, 0, false, false),
            led(2, 2.0, 1, false, false),
            led(3, 3.0, 0, true, false),
            led(4, 4.0, 0, false, true),
        ]
    }

    const CONE: Cone = Cone { axis_x: 0.0, axis_z: 0.0, apex_y: 3.0, slope: 0.5 };

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
    }

    #[test]
    fn groups_leds_by_what_kind_of_guess_their_position_is() {
        assert_eq!(
            groups(&leds()),
            [
                (Group::Seen, vec![0, 2]),
                (Group::Suspect, vec![3]),
                (Group::Extrapolated, vec![4]),
                (Group::Interpolated, vec![1]),
            ]
        );
        assert_eq!(groups(&leds()[..1]), [(Group::Seen, vec![0])]);
        let names = Group::ALL.map(Group::name);
        assert_eq!(names, ["seen", "suspect", "extrapolated", "interpolated"]);
    }

    #[test]
    fn shades_seen_leds_and_colors_each_kind_of_guess_apart() {
        assert_eq!(
            Group::ALL.map(Group::socket_color),
            [[60, 60, 60], [220, 50, 50], [230, 140, 40], [150, 50, 150]]
        );
        assert_eq!(
            Group::ALL.map(Group::shading),
            [PointShading::Gradient, PointShading::Flat, PointShading::Flat, PointShading::Flat]
        );
    }

    #[test]
    fn points_carry_their_positions_and_hidden_labels() {
        let (stream, _storage) = RecordingStreamBuilder::new("test").memory().unwrap();
        let preview = Preview::new(stream, &leds(), None, false).unwrap();
        assert_eq!(
            preview.points(&[0, 2]),
            Points3D::new([[0.5, 0.0, 0.0], [0.5, 2.0, 0.0]])
                .with_labels(["LED 0, 2 views", "LED 2, 1 view"])
                .with_show_labels(false)
        );
    }

    #[test]
    fn labels_each_led_with_its_index_and_kind() {
        let labels: Vec<String> = leds().iter().map(label).collect();
        assert_eq!(
            labels,
            [
                "LED 0, 2 views",
                "LED 1, interpolated",
                "LED 2, 1 view",
                "LED 3, suspect",
                "LED 4, extrapolated"
            ]
        );
    }

    #[test]
    fn lights_only_the_leds_that_arent_black() {
        let pixels = [[0, 0, 0], [0, 0, 1], [9, 9, 9]];
        assert_eq!(lit(&[0, 1, 2, 3], &pixels), [1, 2]);
    }

    #[test]
    fn draws_the_tree_from_the_lowest_led_to_the_apex() {
        assert_eq!(span(&leds(), &CONE), (0.0, 3.0));
        assert_eq!(span(&leds()[..3], &CONE), (0.0, 2.0));
    }

    #[test]
    fn wireframe_rings_close_and_ribs_run_bottom_to_top() {
        let strips = wireframe(&CONE, 0.5, 2.5);
        assert_eq!(strips.len(), 6 + 12);
        let (rings, ribs) = strips.split_at(6);
        // The bottom ring, radius 1.25, starts and ends at +z.
        assert_eq!(rings[0].len(), 48);
        assert!(close(rings[0][0], [0.0, 0.5, 1.25]));
        assert!(close(rings[0][47], [0.0, 0.5, 1.25]));
        assert!(rings[0].iter().all(|p| (p[0].hypot(p[2]) - 1.25).abs() < 1e-6));
        // The rings climb evenly to the top, radius 0.25.
        let heights = rings.iter().map(|r| r[0][1]);
        let expected = [0.5, 0.9, 1.3, 1.7, 2.1, 2.5];
        assert!(heights.zip(expected).all(|(y, want)| (y - want).abs() < 1e-6));
        assert!(close(rings[5][0], [0.0, 2.5, 0.25]));
        // The fourth rib is a quarter of the way around, on +x.
        assert!(ribs.iter().all(|r| r.len() == 2));
        assert!(close(ribs[3][0], [1.25, 0.5, 0.0]) && close(ribs[3][1], [0.25, 2.5, 0.0]));
    }

    #[test]
    fn cone_mesh_fans_from_the_apex_with_outward_normals() {
        let mesh = cone_mesh(&CONE, 0.0, 2.0, 0.5);
        assert_eq!((mesh.positions.len(), mesh.faces.len(), mesh.normals.len()), (49, 48, 49));
        assert!(close(mesh.positions[0], [0.0, 2.0, 0.0]));
        // The base is inset from radius 1.5 to 1.
        assert!(close(mesh.positions[1], [0.0, 0.0, 1.0]));
        assert!(close(mesh.positions[13], [1.0, 0.0, 0.0]));
        assert_eq!([mesh.faces[0], mesh.faces[47]], [[0, 1, 2], [0, 48, 1]]);
        // Out and up, in the ratio of the slope, at unit length.
        let s = 1.0 / 1.25_f32.sqrt();
        assert!(close(mesh.normals[1], [0.0, 0.5 * s, s]));
        assert!(close(mesh.normals[13], [s, 0.5 * s, 0.0]));
        assert_eq!(mesh.normals[0], [0.0; 3]);
    }

    #[test]
    fn logs_the_sockets_and_tree_once_and_the_leds_each_frame() {
        for (cone, occlude) in [(None, false), (Some(&CONE), false), (Some(&CONE), true)] {
            let (stream, storage) = RecordingStreamBuilder::new("test").memory().unwrap();
            let preview = Preview::new(stream, &leds(), cone, occlude).unwrap();
            let before = storage.num_msgs();
            assert!(before > 0);
            preview.show(0.5, &[255; 15]).unwrap();
            assert!(storage.num_msgs() > before);
        }
    }
}
