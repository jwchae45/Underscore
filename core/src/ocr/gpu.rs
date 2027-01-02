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
use sha2::{Digest, Sha256};
use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gpu {
    pub name: String,
    /// Its place among the GPUs of Windows, the fastest first. `None` where the system does not
    /// count them, which is no matter as long as there is only one.
    pub index: Option<u32>,
}

const PROVIDER: &str = "WebGpuExecutionProvider";
static IS_LOADED: Mutex<bool> = Mutex::new(false);

/// `OrtDawnCacheInterface` of the provider, which keeps what the driver of a GPU has made of a model.
#[repr(C)]
struct ShaderCache {
    version: u32,
    load: unsafe extern "C" fn(*const c_void, usize, *mut c_void, usize, *mut c_void) -> usize,
    store: unsafe extern "C" fn(*const c_void, usize, *const c_void, usize, *mut c_void),
    userdata: *mut c_void,
    isolation_key: *const c_char,
}

// SAFETY: nothing of it changes, and both pointers in it are null.
unsafe impl Send for ShaderCache {}
unsafe impl Sync for ShaderCache {}

static SHADER_CACHE: ShaderCache = ShaderCache {
    version: 1,
    load: load_shader,
    store: store_shader,
    userdata: std::ptr::null_mut(),
    isolation_key: std::ptr::null(),
};
static SHADERS: OnceLock<PathBuf> = OnceLock::new();

/// # Safety
/// The pointer is null or to that many bytes.
unsafe fn bytes<'a>(at: *const c_void, count: usize) -> &'a [u8] {
    match at.is_null() {
        true => &[],
        false => std::slice::from_raw_parts(at.cast(), count),
    }
}

fn shader_file(folder: &Path, key: &[u8]) -> PathBuf {
    folder.join(format!("{:x}", Sha256::digest(key)))
}

/// Gives the size when `value` is null, and zero for what is not kept.
unsafe extern "C" fn load_shader(
    key: *const c_void,
    key_size: usize,
    value: *mut c_void,
    size: usize,
    _: *mut c_void,
) -> usize {
    let Some(folder) = SHADERS.get() else {
        return 0;
    };
    let Ok(kept) = std::fs::read(shader_file(folder, bytes(key, key_size))) else {
        return 0;
    };
    // One that was not written to its end would go to the driver as it is.
    let Some((digest, shader)) = kept.split_first_chunk::<32>() else {
        return 0;
    };
    if Sha256::digest(shader)[..] != digest[..] {
        return 0;
    }
    if !value.is_null() {
        if size != shader.len() {
            return 0;
        }
        std::ptr::copy_nonoverlapping(shader.as_ptr(), value.cast(), size);
    }
    shader.len()
}

unsafe extern "C" fn store_shader(
    key: *const c_void,
    key_size: usize,
    value: *const c_void,
    size: usize,
    _: *mut c_void,
) {
    let Some(folder) = SHADERS.get() else {
        return;
    };
    let shader = bytes(value, size);
    let kept = [&Sha256::digest(shader)[..], shader].concat();
    // Without it the driver only does the same work again.
    let _ = std::fs::create_dir_all(folder);
    let _ = std::fs::write(shader_file(folder, bytes(key, key_size)), kept);
}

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
            SHADERS.get_or_init(|| folders.shaders());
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
    let cache = std::ptr::from_ref(&SHADER_CACHE).addr();
    let mut options = vec![
        ("powerPreference", "high-performance".to_owned()),
        ("dawnCacheInterface", cache.to_string()),
    ];
    options.extend(gpu.index.map(|index| ("adapterIndex", index.to_string())));
    let options: Vec<(String, String)> = (options.into_iter())
        .map(|(name, value)| (format!("{PROVIDER}.{name}"), value))
        .collect();
    let mut devices = environment.devices();
    let device = devices.find(|device| device.ep().is_ok_and(|ep| ep == PROVIDER));
    builder.with_devices(device, Some(&options)).map_err(failed)
}
