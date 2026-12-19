// =============================================================================
// EH3D-COMMON - crates/gpucanvas/src/renderer.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The pipeline of the canvas and the buffers of one drawing on the card.

use crate::{Canvas, Instance, View};

/// The uniform of the shader; the same fields in the same order.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    centre: [f32; 2],
    half_size: [f32; 2],
    scale: f32,
    pixels_per_point: f32,
    linear_output: u32,
    unused: u32,
}

/// Draws one [`Canvas`] on the card.
pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    instances: Option<wgpu::Buffer>,
    /// How many instances the buffer holds room for.
    capacity: u32,
    /// How many of them are drawn.
    count: u32,
    /// How many instances one buffer may hold on this device.
    limit: u32,
    origin: [f64; 2],
    linear_output: bool,
}

impl Renderer {
    /// A renderer for targets of the given format.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Renderer {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("eh3d canvas"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("eh3d canvas view"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("eh3d canvas"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("eh3d canvas"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("eh3d canvas"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32, 4 => Float32, 5 => Unorm8x4, 6 => Uint32
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("eh3d canvas"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let bytes = device.limits().max_buffer_size;
        let limit =
            u32::try_from(bytes / std::mem::size_of::<Instance>() as u64).unwrap_or(u32::MAX);
        Renderer {
            pipeline,
            globals,
            bind_group,
            instances: None,
            capacity: 0,
            count: 0,
            limit,
            origin: [0.0; 2],
            linear_output: format.is_srgb(),
        }
    }

    /// Sends a drawing to the card, in place of the one before. Returns how many of its things did not fit in
    /// the largest buffer of the device (they are the last ones, and are not drawn).
    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, canvas: &Canvas) -> usize {
        self.origin = canvas.origin();
        let count = u32::try_from(canvas.instances.len())
            .unwrap_or(u32::MAX)
            .min(self.limit);
        self.count = count;
        if count == 0 {
            return 0;
        }
        if count > self.capacity {
            let capacity = count
                .checked_next_power_of_two()
                .unwrap_or(count)
                .min(self.limit);
            self.instances = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("eh3d canvas instances"),
                size: u64::from(capacity) * std::mem::size_of::<Instance>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.capacity = capacity;
        }
        if let Some(buffer) = &self.instances {
            queue.write_buffer(
                buffer,
                0,
                bytemuck::cast_slice(&canvas.instances[..count as usize]),
            );
        }
        canvas.instances.len() - count as usize
    }

    /// Says what part of the drawing the next pass shows.
    pub fn set_view(&self, queue: &wgpu::Queue, view: &View) {
        let ppp = view.pixels_per_point;
        let globals = Globals {
            centre: [
                (view.centre[0] - self.origin[0]) as f32,
                (view.centre[1] - self.origin[1]) as f32,
            ],
            half_size: [
                (view.size[0] * ppp / 2.0).max(0.5),
                (view.size[1] * ppp / 2.0).max(0.5),
            ],
            scale: (view.scale * f64::from(ppp)) as f32,
            pixels_per_point: ppp,
            linear_output: u32::from(self.linear_output),
            unused: 0,
        };
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
    }

    /// Draws the drawing into a pass; the viewport of the pass is the area of the [`View`].
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(buffer) = &self.instances else {
            return;
        };
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..6, 0..self.count);
    }
}
