//! The GPUs that can recognise print. Nothing here is loaded before one is asked for.

use super::engine::{environment, failed, library_name};
use super::model::Folders;
use crate::error::CoreError;
use ort::device::HardwareDevice;
use ort::environment::Environment;
use ort::memory::DeviceType;
use ort::session::builder::SessionBuilder;
use ort::AsPointer;
use serde::{Deserialize, Serialize};
use std::ffi::CStr;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gpu {
    pub name: String,
    /// Its place among the GPUs of Windows, the fastest first. `None` where the system does not
    /// count them, which is no matter as long as there is only one.
    pub index: Option<u32>,
}

const PROVIDER: &str = "WebGpuExecutionProvider";
static IS_LOADED: Mutex<bool> = Mutex::new(false);

fn metadata(device: &HardwareDevice<'_>, name: &CStr) -> Option<String> {
    let api = ort::api();
    // SAFETY: the device belongs to the environment, which is never closed, and the runtime gives a
    // null pointer for a name it does not know.
    unsafe {
        let pairs = (api.HardwareDevice_Metadata)(device.ptr());
        let value = (api.GetKeyValue)(pairs, name.as_ptr());
        (!value.is_null()).then(|| CStr::from_ptr(value).to_string_lossy().into_owned())
    }
}

/// The GPUs of this machine, first those that are built into its processor, which no other program
/// needs for long work. Loads the library for them and does no work on them.
pub(super) fn all(folders: &Folders) -> Result<Vec<Gpu>, CoreError> {
    let environment = environment(folders)?;
    {
        let mut is_loaded = IS_LOADED.lock().unwrap_or_else(|p| p.into_inner());
        if !*is_loaded {
            let library = folders.shipped(&library_name("onnxruntime_providers_webgpu"))?;
            environment
                .register_ep_library("webgpu", library)
                .map_err(failed)?;
            *is_loaded = true;
        }
    }
    let gpus = environment.devices().filter_map(|device| {
        let hardware = device.hardware_device();
        let is_gpu = hardware.ty() == DeviceType::GPU && device.ep().is_ok_and(|ep| ep == PROVIDER);
        is_gpu.then(|| {
            let gpu = Gpu {
                name: metadata(&hardware, c"Description")
                    .unwrap_or_else(|| format!("GPU {:04x}", hardware.id())),
                index: metadata(&hardware, c"DxgiHighPerformanceIndex")
                    .and_then(|i| i.parse().ok()),
            };
            let is_built_in = metadata(&hardware, c"Discrete").as_deref() == Some("0");
            (!is_built_in, gpu)
        })
    });
    let mut gpus: Vec<(bool, Gpu)> = gpus.collect();
    gpus.sort_by_key(|(is_apart, _)| *is_apart);
    let is_only = gpus.len() == 1;
    Ok(gpus
        .into_iter()
        .map(|(_, gpu)| gpu)
        .filter(|gpu| is_only || gpu.index.is_some())
        .collect())
}

pub(super) fn put_on(
    builder: SessionBuilder,
    environment: &Environment,
    gpu: &Gpu,
) -> Result<SessionBuilder, CoreError> {
    // The provider counts the GPUs as Windows does when it is asked for the fastest first. The
    // device that is given to it does not say which one it works on.
    let mut options = vec![("powerPreference", "high-performance".to_owned())];
    options.extend(gpu.index.map(|index| ("adapterIndex", index.to_string())));
    let options: Vec<(String, String)> = (options.into_iter())
        .map(|(name, value)| (format!("{PROVIDER}.{name}"), value))
        .collect();
    let mut devices = environment.devices();
    let device = devices.find(|device| device.ep().is_ok_and(|ep| ep == PROVIDER));
    builder.with_devices(device, Some(&options)).map_err(failed)
}
