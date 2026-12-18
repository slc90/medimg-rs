use futures_lite::future::block_on;
use std::{sync::mpsc, time::Duration};
use wgpu::{BufferUsages as Usage, Device, Queue};

pub struct Gpu {
    device: Device,
    queue: Queue,
    pipeline: wgpu::ComputePipeline,
    voxels: wgpu::Buffer,
}

impl Gpu {
    pub fn headless(voxels: &[f32], shader: &str) -> Result<Self, String> {
        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| format!("request GPU adapter: {e}"))?;
        let info = adapter.get_info();
        eprintln!(
            "wgpu: {} ({:?}, {:?}, software={})",
            info.name,
            info.backend,
            info.device_type,
            info.device_type == wgpu::DeviceType::Cpu
        );
        let (device, queue) = block_on(adapter.request_device(&Default::default()))
            .map_err(|e| format!("request GPU device: {e}"))?;
        Self::new(device, queue, voxels, shader)
    }

    pub fn new(device: Device, queue: Queue, voxels: &[f32], shader: &str) -> Result<Self, String> {
        let pipeline = checked(&device, || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("volume"),
                source: wgpu::ShaderSource::Wgsl(shader.into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("volume"),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            })
        })?;
        let data = bytemuck::cast_slice(voxels);
        let voxels = buffer(
            &device,
            "voxels",
            data.len() as u64,
            Usage::STORAGE | Usage::COPY_DST,
        )?;
        checked(&device, || queue.write_buffer(&voxels, 0, data))?;
        Ok(Self {
            device,
            queue,
            pipeline,
            voxels,
        })
    }

    pub fn render(&self, params: &[[f32; 4]], side: u32) -> Result<Vec<[f32; 4]>, String> {
        let device = &self.device;
        let groups = side.div_ceil(8);
        if groups == 0 || groups > device.limits().max_compute_workgroups_per_dimension {
            return Err(format!("invalid GPU image side: {side}"));
        }
        let size = u64::from(side)
            .pow(2)
            .checked_mul(size_of::<[f32; 4]>() as u64)
            .ok_or("GPU image size overflow")?;
        let data = bytemuck::cast_slice(params);
        let uniform = buffer(
            device,
            "params",
            data.len() as u64,
            Usage::UNIFORM | Usage::COPY_DST,
        )?;
        let output = buffer(device, "RGBA", size, Usage::STORAGE | Usage::COPY_SRC)?;
        let readback = buffer(device, "readback", size, Usage::COPY_DST | Usage::MAP_READ)?;

        let submission = checked(device, || {
            self.queue.write_buffer(&uniform, 0, data);
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("volume"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.voxels.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: output.as_entire_binding(),
                    },
                ],
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &bindings, &[]);
                pass.dispatch_workgroups(groups, groups, 1);
            }
            encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
            self.queue.submit([encoder.finish()])
        })?;

        // The viewer shares this queue; wait only for our copy, not subsequent frames.
        let (tx, rx) = mpsc::channel();
        readback.map_async(wgpu::MapMode::Read, .., move |result| drop(tx.send(result)));
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(Duration::from_secs(60)),
            })
            .map_err(|e| format!("GPU wait: {e}"))?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|e| format!("GPU map callback: {e}"))?
            .map_err(|e| format!("GPU mapping: {e}"))?;
        let view = readback
            .get_mapped_range(..)
            .map_err(|e| format!("GPU readback: {e}"))?;
        let pixels = bytemuck::try_cast_slice(&view)
            .map_err(|e| format!("GPU RGBA layout: {e}"))?
            .to_vec();
        drop(view);
        readback.unmap();
        Ok(pixels)
    }
}

fn buffer(device: &Device, label: &str, size: u64, usage: Usage) -> Result<wgpu::Buffer, String> {
    let limits = device.limits();
    let mut max = limits.max_buffer_size;
    if usage.contains(Usage::STORAGE) {
        max = max.min(limits.max_storage_buffer_binding_size);
    }
    if usage.contains(Usage::UNIFORM) {
        max = max.min(limits.max_uniform_buffer_binding_size);
    }
    if size == 0 || size > max {
        return Err(format!(
            "GPU {label} buffer: {size} bytes, expected 1..={max}"
        ));
    }
    checked(device, || {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        })
    })
}

// Keep errors local without replacing the shared device's uncaptured-error handler.
fn checked<T>(device: &Device, operation: impl FnOnce() -> T) -> Result<T, String> {
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let value = operation();
    let errors = [memory, internal, validation].map(|scope| block_on(scope.pop()));
    match errors.into_iter().flatten().next() {
        Some(error) => Err(error.to_string()),
        None => Ok(value),
    }
}
