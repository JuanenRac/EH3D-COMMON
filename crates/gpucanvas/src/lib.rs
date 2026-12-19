// =============================================================================
// EH3D-COMMON - crates/gpucanvas/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! A 2D canvas drawn by the graphics card, for the drawings of the programs of the suite.
//!
//! A drawing is a [`Canvas`]: lines, discs, rings and triangles with their places in millimetres (y up), kept in
//! the order in which they are drawn. It is sent once to the card; a pan or a zoom changes only the [`View`], so
//! nothing is cut in triangles again on the processor. The whole drawing is one instanced call.
//!
//! [`Renderer`] draws into a render pass of the program (the callback of `egui_wgpu`, a web page). Without a
//! window, [`offscreen`] draws into an image and measures the frame times.

#[cfg(not(target_arch = "wasm32"))]
pub mod offscreen;
mod renderer;

pub use renderer::Renderer;

/// A colour: red, green, blue and alpha, not premultiplied, as written in a settings file.
pub type Rgba = [u8; 4];

const KIND_CAPSULE: u32 = 0;
const KIND_RING: u32 = 1;
const KIND_TRIANGLE: u32 = 2;

/// One thing of the drawing, as the card reads it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Instance {
    a: [f32; 2],
    b: [f32; 2],
    c: [f32; 2],
    /// The half width of a line or the radius of a disc or a ring, in millimetres.
    radius: f32,
    /// The smallest half width or radius on the screen, in logical points.
    min_radius: f32,
    color: Rgba,
    kind: u32,
}

/// The drawing. The places are kept as `f32` around [`Canvas::origin`], so a board far from the origin of its
/// document does not lose precision.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Canvas {
    origin: [f64; 2],
    pub(crate) instances: Vec<Instance>,
}

impl Canvas {
    /// An empty drawing around a point, in millimetres (the middle of the drawing is a good one).
    pub fn new(origin: [f64; 2]) -> Canvas {
        Canvas {
            origin,
            instances: Vec::new(),
        }
    }

    /// The point the places are kept around.
    pub fn origin(&self) -> [f64; 2] {
        self.origin
    }

    /// How many things the drawing holds.
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    /// Whether the drawing holds nothing.
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    fn local(&self, p: [f64; 2]) -> [f32; 2] {
        [
            (p[0] - self.origin[0]) as f32,
            (p[1] - self.origin[1]) as f32,
        ]
    }

    /// A line with round ends, `width` millimetres wide and never narrower than `min_width` points.
    pub fn line(&mut self, a: [f64; 2], b: [f64; 2], width: f64, min_width: f32, color: Rgba) {
        let (a, b) = (self.local(a), self.local(b));
        self.instances.push(Instance {
            a,
            b,
            c: [0.0; 2],
            radius: (width / 2.0) as f32,
            min_radius: min_width / 2.0,
            color,
            kind: KIND_CAPSULE,
        });
    }

    /// The lines that join the points in turn, and the last with the first when `closed`.
    pub fn polyline(
        &mut self,
        points: &[[f64; 2]],
        closed: bool,
        width: f64,
        min_width: f32,
        color: Rgba,
    ) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, min_width, color);
        }
        if closed && points.len() > 2 {
            self.line(points[points.len() - 1], points[0], width, min_width, color);
        }
    }

    /// A filled circle, with a radius never smaller than `min_radius` points.
    pub fn disc(&mut self, centre: [f64; 2], radius: f64, min_radius: f32, color: Rgba) {
        let c = self.local(centre);
        self.instances.push(Instance {
            a: c,
            b: c,
            c: [0.0; 2],
            radius: radius as f32,
            min_radius,
            color,
            kind: KIND_CAPSULE,
        });
    }

    /// The border of a circle, `width` millimetres wide and never narrower than `min_width` points.
    pub fn ring(&mut self, centre: [f64; 2], radius: f64, width: f64, min_width: f32, color: Rgba) {
        let a = self.local(centre);
        self.instances.push(Instance {
            a,
            b: [(width / 2.0) as f32, min_width / 2.0],
            c: [0.0; 2],
            radius: radius as f32,
            min_radius: 0.6,
            color,
            kind: KIND_RING,
        });
    }

    /// A filled triangle.
    pub fn triangle(&mut self, a: [f64; 2], b: [f64; 2], c: [f64; 2], color: Rgba) {
        let (a, b, c) = (self.local(a), self.local(b), self.local(c));
        self.instances.push(Instance {
            a,
            b,
            c,
            radius: 0.0,
            min_radius: 0.0,
            color,
            kind: KIND_TRIANGLE,
        });
    }
}

/// What part of the drawing is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// The point of the drawing, in millimetres, at the middle of the area.
    pub centre: [f64; 2],
    /// Logical points per millimetre.
    pub scale: f64,
    /// The size of the area, in logical points.
    pub size: [f32; 2],
    /// Physical pixels per logical point.
    pub pixels_per_point: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instance_has_the_size_the_pipeline_reads() {
        assert_eq!(std::mem::size_of::<Instance>(), 40);
    }

    #[test]
    fn places_are_kept_around_the_origin() {
        let mut c = Canvas::new([1.0e6, -1.0e6]);
        c.line(
            [1.0e6 + 0.001, -1.0e6],
            [1.0e6 + 1.0, -1.0e6 + 2.0],
            0.2,
            1.0,
            [1, 2, 3, 4],
        );
        assert_eq!(c.len(), 1);
        assert!((c.instances[0].a[0] - 0.001).abs() < 1e-6);
        assert_eq!(c.instances[0].b, [1.0, 2.0]);
        assert_eq!(c.instances[0].radius, 0.1);
    }

    #[test]
    fn a_closed_polyline_joins_its_ends_and_an_open_one_does_not() {
        let points = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let mut open = Canvas::new([0.0; 2]);
        open.polyline(&points, false, 0.0, 1.0, [255; 4]);
        let mut closed = Canvas::new([0.0; 2]);
        closed.polyline(&points, true, 0.0, 1.0, [255; 4]);
        assert_eq!((open.len(), closed.len()), (2, 3));
        let mut none = Canvas::new([0.0; 2]);
        none.polyline(&points[..1], true, 0.0, 1.0, [255; 4]);
        assert!(none.is_empty());
    }
}
