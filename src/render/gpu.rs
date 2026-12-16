use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};

/// The adapter, device and queue of the window.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// The first error the device reported, which ends the program (see [`Gpu::take_error`]).
    failure: Arc<Mutex<Option<String>>>,
}

/// Fails with `no GPU adapter found` when the instance (limited by `WGPU_BACKEND`) sees none.
/// Without this, a machine with no usable backend would fail later, on the window surface, with
/// a message that does not name the cause.
pub fn require_adapter(instance: &wgpu::Instance) -> Result<()> {
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    anyhow::ensure!(!adapters.is_empty(), "no GPU adapter found");
    Ok(())
}

impl Gpu {
    /// A device with no window, for the pictures written to files. The instance reads
    /// `WGPU_BACKEND` like the window's.
    pub fn headless() -> Result<Self> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        Self::new(instance, None)
    }

    /// Picks the fastest adapter (one that can present to `surface`, when given) and opens a
    /// device on it.
    pub fn new(instance: wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<Self> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            ..Default::default()
        }))
        .context("no GPU adapter found")?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("kf5 device"),
            ..Default::default()
        }))
        .context("could not open the GPU device")?;

        // wgpu panics on an error nobody handles; the program ends with the message instead.
        let failure = Arc::new(Mutex::new(None));
        let on_error = failure.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            record(&on_error, error.to_string());
        }));
        let on_lost = failure.clone();
        device.set_device_lost_callback(move |reason, message| {
            // Dropping the device reports `Destroyed`, which is not a failure.
            if reason != wgpu::DeviceLostReason::Destroyed {
                record(&on_lost, format!("the GPU device was lost: {message}"));
            }
        });

        let info = adapter.get_info();
        log::info!("GPU: {} ({:?})", info.name, info.backend);
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            failure,
        })
    }

    /// The device's first error or loss, once: the caller ends the program with it.
    pub fn take_error(&self) -> Option<String> {
        self.failure
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

fn record(failure: &Mutex<Option<String>>, message: String) {
    failure
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert(message);
}

impl Drop for Gpu {
    /// Keeps the device alive until the process ends: `Dungeon` ended with exit code 2173 when it
    /// destroyed the device at exit with the Vulkan and Direct3D 12 backends both loaded (the
    /// default on Windows; an NVIDIA GeForce RTX 4080, wgpu 31.0.1), and closing the window must
    /// exit 0. This program has not shown the crash without the leak (B11). The operating system
    /// frees the device either way.
    fn drop(&mut self) {
        std::mem::forget(self.device.clone());
    }
}
