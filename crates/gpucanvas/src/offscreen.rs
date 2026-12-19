// =============================================================================
// EH3D-COMMON - crates/gpucanvas/src/offscreen.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The canvas without a window: into an image, for the tests, and the measure of the frame times.
//!
//! The times are of the draw of the canvas and of the wait for the card to end it. They do not hold the rest of
//! a window (its panels, its texts) nor the wait for the screen.

use std::future::Future;
use std::task::{Context, Poll, Waker};
use std::time::Instant;

use crate::{Canvas, Renderer, Rgba, View};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Waits for a future of the native backends of wgpu, which are ready at once or after a few polls.
fn wait<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

/// A card (or the software one of the system) used without a window.
pub struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    adapter: String,
}

/// A picture: rows from the top, four bytes for each pixel.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// Pixels across.
    pub width: u32,
    /// Pixels down.
    pub height: u32,
    /// Red, green, blue and alpha of each pixel.
    pub rgba: Vec<u8>,
}

impl Image {
    /// The pixel at a column and a row, or `None` outside the picture.
    pub fn pixel(&self, x: u32, y: u32) -> Option<Rgba> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba.get(at..at + 4)?.try_into().ok()
    }
}

impl Offscreen {
    /// Takes the fastest adapter of the computer, and failing that the software one. The error says why
    /// there is none (no graphics driver).
    pub fn new() -> Result<Offscreen, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let ask = |fallback| {
            wait(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: fallback,
                ..Default::default()
            }))
        };
        let adapter = ask(false)
            .or_else(|_| ask(true))
            .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("eh3d canvas off screen"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let renderer = Renderer::new(&device, FORMAT);
        Ok(Offscreen {
            device,
            queue,
            renderer,
            adapter: format!("{} ({:?}, {:?})", info.name, info.device_type, info.backend),
        })
    }

    /// The adapter in use: its name, its kind and its backend.
    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// Sends a drawing to the card; returns how many of its things did not fit.
    pub fn upload(&mut self, canvas: &Canvas) -> usize {
        self.renderer.upload(&self.device, &self.queue, canvas)
    }

    fn target(&self, view: &View) -> (wgpu::Texture, u32, u32) {
        let max = self.device.limits().max_texture_dimension_2d;
        let side = |points: f32| ((points * view.pixels_per_point).round() as u32).clamp(1, max);
        let (width, height) = (side(view.size[0]), side(view.size[1]));
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("eh3d canvas picture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        (texture, width, height)
    }

    fn frame(
        &self,
        target: &wgpu::TextureView,
        view: &View,
        background: Rgba,
    ) -> wgpu::CommandEncoder {
        self.renderer.set_view(&self.queue, view);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let channel = |i: usize| f64::from(background[i]) / 255.0;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("eh3d canvas"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: channel(0),
                            g: channel(1),
                            b: channel(2),
                            a: channel(3),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer.draw(&mut pass);
        }
        encoder
    }

    fn finish(&self, encoder: wgpu::CommandEncoder) -> Result<(), String> {
        self.queue.submit([encoder.finish()]);
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Draws the drawing that was uploaded, over a background colour.
    pub fn render(&self, view: &View, background: Rgba) -> Result<Image, String> {
        let (texture, width, height) = self.target(view);
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.frame(&target, view, background);
        // a row copied to a buffer starts at a multiple of 256 bytes
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("eh3d canvas read"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        let data = slice.get_mapped_range().map_err(|e| e.to_string())?;
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for line in data.chunks(row as usize) {
            rgba.extend_from_slice(&line[..width as usize * 4]);
        }
        Ok(Image {
            width,
            height,
            rgba,
        })
    }

    /// The time in milliseconds of each of the frames, one for each view. All the views have the size of the
    /// first one. One frame is drawn first and not counted, so the start of the card is not in the numbers.
    pub fn frame_times(&self, views: &[View], background: Rgba) -> Result<Vec<f64>, String> {
        let Some(first) = views.first() else {
            return Ok(Vec::new());
        };
        let (texture, _, _) = self.target(first);
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.finish(self.frame(&target, first, background))?;
        let mut times = Vec::with_capacity(views.len());
        for view in views {
            let started = Instant::now();
            self.finish(self.frame(&target, view, background))?;
            times.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(times)
    }
}
