//! A live 3D preview of the LEDs in the Rerun viewer.

use rerun::components::PointShading;
use rerun::{Points3D, RecordingStream, RecordingStreamBuilder, RecordingStreamResult};

use crate::positions::Led;

// Unlit LEDs as faint dots, so the strand's shape stays visible when the effect is dark.
// Interpolated ones get their own color, since their positions are guesses.
const SOCKET_RADIUS: f32 = 0.006;
const LED_RADIUS: f32 = 0.015;

struct Group {
    name: &'static str,
    socket_color: [u8; 3],
    shading: PointShading,
    indices: Vec<usize>,
}

pub fn label(led: &Led) -> String {
    match led.views {
        0 => format!("LED {}, interpolated", led.index),
        1 => format!("LED {}, 1 view", led.index),
        n => format!("LED {}, {n} views", led.index),
    }
}

pub struct Preview {
    stream: RecordingStream,
    positions: Vec<[f32; 3]>,
    labels: Vec<String>,
    groups: Vec<Group>,
}

impl Preview {
    /// Spawn a viewer (the `rerun` command on PATH) and show the unlit LEDs in it.
    pub fn spawn(leds: &[Led]) -> RecordingStreamResult<Self> {
        let stream = RecordingStreamBuilder::new("firmament").spawn()?;
        stream.log_static("/", &rerun::ViewCoordinates::RIGHT_HAND_Y_UP())?;
        let positions = leds.iter().map(|l| [l.x as f32, l.y as f32, l.z as f32]).collect();
        let labels = leds.iter().map(label).collect();
        let indices = |seen: bool| -> Vec<usize> {
            leds.iter().enumerate().filter(|(_, l)| (l.views > 0) == seen).map(|(i, _)| i).collect()
        };
        let groups = [
            Group {
                name: "seen",
                socket_color: [60, 60, 60],
                shading: PointShading::Gradient,
                indices: indices(true),
            },
            Group {
                name: "interpolated",
                socket_color: [150, 50, 150],
                shading: PointShading::Flat,
                indices: indices(false),
            },
        ]
        .into_iter()
        .filter(|g| !g.indices.is_empty())
        .collect();
        let preview = Self { stream, positions, labels, groups };
        for group in &preview.groups {
            preview.stream.log_static(
                format!("sockets/{}", group.name),
                &preview
                    .points(&group.indices)
                    .with_colors([group.socket_color])
                    .with_radii([SOCKET_RADIUS]),
            )?;
        }
        Ok(preview)
    }

    /// Show one unscaled RGB frame at `t` seconds; black LEDs are left out.
    pub fn show(&self, t: f64, frame: &[u8]) -> RecordingStreamResult<()> {
        self.stream.set_duration_secs("t", t);
        let rgb = |i: usize| [frame[3 * i], frame[3 * i + 1], frame[3 * i + 2]];
        for group in &self.groups {
            let lit: Vec<usize> =
                group.indices.iter().copied().filter(|&i| rgb(i) != [0, 0, 0]).collect();
            self.stream.log(
                format!("leds/{}", group.name),
                &self
                    .points(&lit)
                    .with_colors(lit.iter().map(|&i| rgb(i)))
                    .with_radii([LED_RADIUS])
                    .with_point_shading(group.shading),
            )?;
        }
        Ok(())
    }

    fn points(&self, indices: &[usize]) -> Points3D {
        Points3D::new(indices.iter().map(|&i| self.positions[i]))
            .with_labels(indices.iter().map(|&i| self.labels[i].clone()))
            .with_show_labels(false)
    }
}
