use crate::activity;
use crate::runtime::{pci_bus, uuid_hex, Backend, DeviceKind, Gpu, Hardware};
use anyhow::{ensure, Context, Result};
use ash::vk;
use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_SYSTEM32};
use std::ffi::c_void;
use std::fmt::Write;
use std::ptr::{self, NonNull};
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::LUID;
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformation, GlobalMemoryStatusEx, RelationProcessorCore, MEMORYSTATUSEX,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
};

const NVIDIA: u32 = 0x10de;
type AdapterLuid = [u8; 8];

struct Adapter {
    luid: AdapterLuid,
    vendor: u32,
    device: u32,
    gpu: Gpu,
}

struct VulkanDevice {
    luid: Option<AdapterLuid>,
    vendor: u32,
    device: u32,
    kind: DeviceKind,
    index: usize,
    uuid: Option<String>,
    pci: Option<String>,
}

struct CudaDevice {
    luid: AdapterLuid,
    uuid: String,
    pci: Option<String>,
    kind: DeviceKind,
}

fn memory_status() -> Option<MEMORYSTATUSEX> {
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // The length describes the writable structure passed to Windows.
    (unsafe { GlobalMemoryStatusEx(&mut memory) } != 0).then_some(memory)
}

pub(crate) fn available_ram() -> Option<u64> {
    Some(memory_status()?.ullAvailPhys)
}

fn nvml() -> Option<&'static crate::platform::Nvml> {
    static NVML: std::sync::OnceLock<Option<crate::platform::Nvml>> = std::sync::OnceLock::new();
    crate::platform::cached_once(&NVML, || {
        let library = system_library("nvml.dll").ok()?.into();
        crate::platform::Nvml::init(library)
    })
}

pub(crate) fn available_vram(uuid: &str) -> Option<u64> {
    nvml()?.free_vram(uuid)
}

pub(crate) fn gpu_available_vram(gpu: &Gpu) -> Option<u64> {
    gpu.cuda_uuid
        .as_deref()
        .and_then(available_vram)
        .or_else(|| {
            (gpu.kind == DeviceKind::Integrated)
                .then(|| Some(gpu.shared_vram_bytes?.min(available_ram()?)))?
        })
}

pub(crate) fn detect_hardware() -> Hardware {
    let mut hardware = Hardware {
        cpu_model: cpu_name(),
        cpu_cores: physical_cores(),
        cpu_features: cpu_features(),
        ..Hardware::default()
    };
    if let Some(memory) = memory_status() {
        hardware.ram_bytes = Some(memory.ullTotalPhys);
    } else {
        hardware.warnings.push(format!(
            "RAM detection unavailable: {}",
            std::io::Error::last_os_error()
        ));
    }
    let note = detect_graphics(&mut hardware, dxgi, cuda, vulkan);
    activity::hardware_note(&crate::config::app_dir().join(HARDWARE_NOTE), &note);
    hardware
}

/// The last hardware note logged to Activity, so it's logged once per change.
const HARDWARE_NOTE: &str = "data/hardware-note.txt";

/// The marketing name ("AMD Ryzen 9 …"), not `PROCESSOR_IDENTIFIER`'s
/// family and model numbers, which stay the fallback.
fn cpu_name() -> Option<String> {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    super::desktop::registry_string(
        HKEY_LOCAL_MACHINE,
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    )
    .map(|name| name.to_string_lossy().trim().to_owned())
    .filter(|name| !name.is_empty())
    .or_else(|| std::env::var("PROCESSOR_IDENTIFIER").ok())
}

/// The instruction sets that decide which CPU build of llama.cpp is fast,
/// with the names Linux uses in `/proc/cpuinfo`.
fn cpu_features() -> Vec<String> {
    #[cfg(target_arch = "x86_64")]
    {
        [
            ("sse4_2", std::arch::is_x86_feature_detected!("sse4.2")),
            ("avx", std::arch::is_x86_feature_detected!("avx")),
            ("avx2", std::arch::is_x86_feature_detected!("avx2")),
            ("fma", std::arch::is_x86_feature_detected!("fma")),
            ("f16c", std::arch::is_x86_feature_detected!("f16c")),
            ("avx512f", std::arch::is_x86_feature_detected!("avx512f")),
            ("avx512bw", std::arch::is_x86_feature_detected!("avx512bw")),
        ]
        .into_iter()
        .filter(|(_, present)| *present)
        .map(|(name, _)| name.to_owned())
        .collect()
    }
    #[cfg(not(target_arch = "x86_64"))]
    Vec::new()
}

fn physical_cores() -> Option<usize> {
    let mut bytes = 0;
    // Windows first reports the buffer length, then fills that many bytes.
    unsafe { GetLogicalProcessorInformation(ptr::null_mut(), &mut bytes) };
    let size = std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
    if bytes == 0 {
        return None;
    }
    let mut records =
        vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); (bytes as usize).div_ceil(size)];
    // The allocated array holds at least the reported number of bytes.
    if unsafe { GetLogicalProcessorInformation(records.as_mut_ptr(), &mut bytes) } == 0 {
        return None;
    }
    let cores = records[..bytes as usize / size]
        .iter()
        .filter(|record| record.Relationship == RelationProcessorCore)
        .count();
    (cores > 0).then(|| cores.min(std::thread::available_parallelism().map_or(1, usize::from)))
}

fn detect_graphics(
    hardware: &mut Hardware,
    dxgi: impl FnOnce() -> Result<Vec<Adapter>>,
    cuda: impl FnOnce() -> Result<Vec<CudaDevice>>,
    vulkan: impl FnOnce() -> Result<Vec<VulkanDevice>>,
) -> String {
    match dxgi() {
        Ok(mut adapters) if !adapters.is_empty() => {
            if adapters.iter().any(|adapter| adapter.vendor == NVIDIA) {
                match cuda() {
                    Ok(devices) => {
                        for device in devices {
                            if let Some(adapter) = adapters.iter_mut().find(|adapter| {
                                adapter.luid == device.luid && adapter.vendor == NVIDIA
                            }) {
                                adapter.gpu.cuda_uuid = Some(device.uuid);
                                adapter.gpu.pci_bus = device.pci;
                                adapter.gpu.kind = device.kind;
                            }
                        }
                        if !adapters
                            .iter()
                            .any(|adapter| adapter.gpu.cuda_uuid.is_some())
                        {
                            hardware
                                .warnings
                                .push("No CUDA device matched a DXGI adapter".into());
                        }
                    }
                    Err(error) => hardware
                        .warnings
                        .push(format!("CUDA detection unavailable: {error:#}")),
                }
            }
            match vulkan() {
                Ok(devices) => {
                    match_vulkan(&mut adapters, &devices);
                    if !adapters
                        .iter()
                        .any(|adapter| adapter.gpu.vulkan_index.is_some())
                    {
                        hardware
                            .warnings
                            .push("No Vulkan 1.2 compute device matched a DXGI adapter".into());
                    }
                }
                Err(error) => hardware
                    .warnings
                    .push(format!("Vulkan detection unavailable: {error:#}")),
            }
            hardware.gpus = adapters.into_iter().map(|adapter| adapter.gpu).collect();
        }
        Ok(_) => hardware
            .warnings
            .push("DXGI found no hardware adapters".into()),
        Err(error) => hardware
            .warnings
            .push(format!("DXGI detection unavailable: {error:#}")),
    }
    // The note for Activity when the CPU is used because of these, empty
    // otherwise.
    if hardware.select(false).backend == Backend::Cpu && !hardware.warnings.is_empty() {
        format!(
            "{}. Using the CPU for managed local models.",
            hardware.warnings.join(". ")
        )
    } else {
        String::new()
    }
}

fn match_vulkan(adapters: &mut [Adapter], devices: &[VulkanDevice]) {
    for device in devices {
        let adapter = match device.luid {
            Some(luid) => adapters.iter_mut().find(|adapter| adapter.luid == luid),
            None => {
                // A driver that omits its LUID can still identify a unique PCI
                // model. Identical boards cannot be distinguished by PCI IDs.
                let key = (device.vendor, device.device);
                if devices
                    .iter()
                    .filter(|other| (other.vendor, other.device) == key)
                    .count()
                    != 1
                {
                    continue;
                }
                let mut matches = adapters
                    .iter_mut()
                    .filter(|adapter| (adapter.vendor, adapter.device) == key);
                let first = matches.next();
                if matches.next().is_some() {
                    continue;
                }
                first
            }
        };
        if let Some(adapter) = adapter {
            adapter.gpu.vulkan_index = Some(device.index);
            adapter.gpu.vulkan_uuid.clone_from(&device.uuid);
            if adapter.gpu.pci_bus.is_none() {
                adapter.gpu.pci_bus.clone_from(&device.pci);
            }
            if adapter.gpu.cuda_uuid.is_none() {
                adapter.gpu.kind = device.kind;
            }
        }
    }
}

fn system_library(name: &str) -> Result<Library> {
    // Driver code runs in-process. Restrict loading to the system directory so
    // a DLL beside a game or in the current directory cannot become the driver.
    unsafe { Library::load_with_flags(name, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .with_context(|| format!("loading {name}"))
}

// windows-sys supplies the Win32 ABI types but omits DXGI's COM interfaces.
// These DXGI 1.1 ABI definitions cover CreateDXGIFactory1, EnumAdapters1,
// GetDesc1 and Release. Unused inherited slots preserve the SDK vtable layout.
const IID_IDXGI_FACTORY1: GUID = GUID::from_u128(0x770aae78_f26f_4dba_a829_253c83d1b387);
const DXGI_ERROR_NOT_FOUND: HRESULT = 0x887a0002_u32 as i32;
const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;

#[repr(C)]
struct AdapterDesc {
    description: [u16; 128],
    vendor: u32,
    device: u32,
    subsystem: u32,
    revision: u32,
    dedicated_video_memory: usize,
    dedicated_system_memory: usize,
    shared_system_memory: usize,
    luid: LUID,
    flags: u32,
}

#[repr(C)]
struct ComVTable {
    query_interface_and_add_ref: [usize; 2],
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct FactoryVTable {
    unknown: ComVTable,
    object_and_factory: [usize; 9],
    enum_adapters1: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct AdapterVTable {
    unknown: ComVTable,
    object_and_adapter: [usize; 7],
    get_desc1: unsafe extern "system" fn(*mut c_void, *mut AdapterDesc) -> HRESULT,
}

struct ComObject<'library, T> {
    object: NonNull<*const T>,
    _library: &'library Library,
}

impl<'library, T> ComObject<'library, T> {
    fn new(object: *mut c_void, _library: &'library Library) -> Result<Self> {
        Ok(Self {
            object: NonNull::new(object.cast()).context("DXGI returned an empty interface")?,
            _library,
        })
    }

    fn as_ptr(&self) -> *mut c_void {
        self.object.as_ptr().cast()
    }

    fn vtable(&self) -> &T {
        // A successful DXGI call returned a live interface with this ABI.
        unsafe { &**self.object.as_ptr() }
    }
}

impl<T> Drop for ComObject<'_, T> {
    fn drop(&mut self) {
        // Each interface begins with IUnknown and owns one COM reference.
        let unknown = unsafe { &*ptr::from_ref(self.vtable()).cast::<ComVTable>() };
        unsafe { (unknown.release)(self.as_ptr()) };
    }
}

fn cached_system_library(
    cell: &'static std::sync::OnceLock<std::result::Result<Library, String>>,
    name: &str,
) -> Result<&'static Library> {
    cell.get_or_init(|| system_library(name).map_err(|error| format!("{error:#}")))
        .as_ref()
        .map_err(|message| anyhow::anyhow!("{message}"))
}

fn dxgi() -> Result<Vec<Adapter>> {
    static LIBRARY: std::sync::OnceLock<std::result::Result<Library, String>> =
        std::sync::OnceLock::new();
    let library = cached_system_library(&LIBRARY, "dxgi.dll")?;
    // The loader and interfaces stay live through all driver calls. Each call
    // receives the SDK signature and writable storage for its result.
    unsafe {
        let create = library
            .get::<unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> HRESULT>(
                b"CreateDXGIFactory1",
            )?;
        let mut factory = ptr::null_mut();
        dxgi_ok(create(&IID_IDXGI_FACTORY1, &mut factory)).context("creating the DXGI factory")?;
        let factory = ComObject::<FactoryVTable>::new(factory, library)?;
        let mut adapters = Vec::new();
        for index in 0.. {
            let mut object = ptr::null_mut();
            let status = (factory.vtable().enum_adapters1)(factory.as_ptr(), index, &mut object);
            if status == DXGI_ERROR_NOT_FOUND {
                break;
            }
            dxgi_ok(status).context("enumerating DXGI adapters")?;
            let adapter = ComObject::<AdapterVTable>::new(object, library)?;
            let mut desc = std::mem::MaybeUninit::uninit();
            dxgi_ok((adapter.vtable().get_desc1)(
                adapter.as_ptr(),
                desc.as_mut_ptr(),
            ))
            .context("reading the DXGI adapter description")?;
            adapters.extend(adapter_description(&desc.assume_init()));
        }
        Ok(adapters)
    }
}

fn dxgi_ok(status: HRESULT) -> Result<()> {
    ensure!(status >= 0, "DXGI returned error {:#010x}", status as u32);
    Ok(())
}

fn adapter_description(desc: &AdapterDesc) -> Option<Adapter> {
    if desc.flags & DXGI_ADAPTER_FLAG_SOFTWARE != 0 {
        return None;
    }
    let mut luid = [0; 8];
    luid[..4].copy_from_slice(&desc.luid.LowPart.to_le_bytes());
    luid[4..].copy_from_slice(&desc.luid.HighPart.to_le_bytes());
    let end = desc
        .description
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(desc.description.len());
    Some(Adapter {
        vendor: desc.vendor,
        device: desc.device,
        luid,
        gpu: Gpu {
            name: String::from_utf16_lossy(&desc.description[..end]),
            vendor: match desc.vendor {
                NVIDIA => "NVIDIA".into(),
                0x1002 => "AMD".into(),
                0x8086 => "Intel".into(),
                vendor => format!("vendor {vendor:#06x}"),
            },
            vram_bytes: (desc.dedicated_video_memory != 0)
                .then_some(desc.dedicated_video_memory as u64),
            shared_vram_bytes: Some(desc.shared_system_memory as u64),
            pci_bus: None,
            pci_ids: Some((desc.vendor, desc.device)),
            vulkan_uuid: None,
            kind: DeviceKind::Unknown,
            cuda_uuid: None,
            vulkan_index: None,
        },
    })
}

fn cuda_driver() -> Result<&'static Library> {
    static LIBRARY: std::sync::OnceLock<std::result::Result<Library, String>> =
        std::sync::OnceLock::new();
    LIBRARY
        .get_or_init(|| {
            (|| -> Result<Library> {
                // SAFETY: nvcuda.dll stays loaded for the process lifetime and
                // `cuInit(0)` runs once on first load.
                unsafe {
                    let library = system_library("nvcuda.dll")?;
                    let init = library.get::<unsafe extern "system" fn(u32) -> i32>(b"cuInit")?;
                    cuda_ok(init(0))?;
                    Ok(library)
                }
            })()
            .map_err(|error| format!("{error:#}"))
        })
        .as_ref()
        .map_err(|message| anyhow::anyhow!("{message}"))
}

fn cuda() -> Result<Vec<CudaDevice>> {
    let library = cuda_driver()?;
    // CUDA Driver API entry points use the Windows system convention.
    // The loaded module and all output buffers outlive the calls.
    unsafe {
        let version =
            library.get::<unsafe extern "system" fn(*mut i32) -> i32>(b"cuDriverGetVersion")?;
        let count =
            library.get::<unsafe extern "system" fn(*mut i32) -> i32>(b"cuDeviceGetCount")?;
        let device =
            library.get::<unsafe extern "system" fn(*mut i32, i32) -> i32>(b"cuDeviceGet")?;
        let luid = library
            .get::<unsafe extern "system" fn(*mut AdapterLuid, *mut u32, i32) -> i32>(
                b"cuDeviceGetLuid",
            )?;
        let address = library
            .get::<unsafe extern "system" fn(*mut u8, i32, i32) -> i32>(b"cuDeviceGetPCIBusId")?;
        let uuid = library
            .get::<unsafe extern "system" fn(*mut [u8; 16], i32) -> i32>(b"cuDeviceGetUuid")?;
        let attribute = library
            .get::<unsafe extern "system" fn(*mut i32, i32, i32) -> i32>(b"cuDeviceGetAttribute")?;

        let mut api_version = 0;
        cuda_ok(version(&mut api_version))?;
        ensure!(
            api_version >= 12040,
            "pinned Windows CUDA build needs a driver supporting CUDA 12.4"
        );
        let mut num = 0;
        cuda_ok(count(&mut num))?;
        let mut devices = Vec::new();
        for ordinal in 0..num {
            let (mut handle, mut node_mask, mut integrated) = (0, 0, 0);
            let (mut adapter_luid, mut id) = ([0; 8], [0; 16]);
            cuda_ok(device(&mut handle, ordinal))?;
            cuda_ok(luid(&mut adapter_luid, &mut node_mask, handle))?;
            cuda_ok(uuid(&mut id, handle))?;
            const CU_DEVICE_ATTRIBUTE_INTEGRATED: i32 = 18;
            cuda_ok(attribute(
                &mut integrated,
                CU_DEVICE_ATTRIBUTE_INTEGRATED,
                handle,
            ))?;
            let mut bus = [0u8; 32];
            let pci = (address(bus.as_mut_ptr(), bus.len() as i32, handle) == 0)
                .then(|| std::ffi::CStr::from_bytes_until_nul(&bus).ok())
                .flatten()
                .map(|value| value.to_string_lossy().to_ascii_lowercase());
            devices.push(CudaDevice {
                luid: adapter_luid,
                uuid: cuda_uuid(id),
                pci,
                kind: if integrated == 0 {
                    DeviceKind::Discrete
                } else {
                    DeviceKind::Integrated
                },
            });
        }
        Ok(devices)
    }
}

fn cuda_ok(status: i32) -> Result<()> {
    ensure!(status == 0, "CUDA driver returned error {status}");
    Ok(())
}

fn cuda_uuid(id: [u8; 16]) -> String {
    let mut uuid = String::from("GPU-");
    for (index, byte) in id.into_iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            uuid.push('-');
        }
        write!(uuid, "{byte:02x}").expect("writing to a String");
    }
    uuid
}

fn vulkan() -> Result<Vec<VulkanDevice>> {
    static LIBRARY: std::sync::OnceLock<std::result::Result<Library, String>> =
        std::sync::OnceLock::new();
    let library = cached_system_library(&LIBRARY, "vulkan-1.dll")?;
    // Ash wraps the system Vulkan ABI. The loader remains live until after
    // the instance and all objects used for discovery are gone.
    unsafe {
        let get_instance_proc_addr =
            *library.get::<vk::PFN_vkGetInstanceProcAddr>(b"vkGetInstanceProcAddr")?;
        let entry = ash::Entry::from_static_fn(ash::StaticFn {
            get_instance_proc_addr,
        });
        let version = entry
            .try_enumerate_instance_version()?
            .unwrap_or(vk::API_VERSION_1_0);
        ensure!(version >= vk::API_VERSION_1_2, "llama.cpp needs Vulkan 1.2");
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
        let create = vk::InstanceCreateInfo::default().application_info(&app);
        let instance = entry
            .create_instance(&create, None)
            .context("creating a Vulkan instance")?;
        let devices = vulkan_devices(&instance);
        instance.destroy_instance(None);
        devices
    }
}

fn vulkan_devices(instance: &ash::Instance) -> Result<Vec<VulkanDevice>> {
    // Devices are enumerated from this live instance and the property buffers
    // remain valid for the duration of the calls.
    let mut devices = Vec::new();
    for (index, handle) in unsafe { instance.enumerate_physical_devices()? }
        .into_iter()
        .enumerate()
    {
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let extensions = unsafe { instance.enumerate_device_extension_properties(handle)? };
        let supports_pci = extensions
            .iter()
            .any(|ext| ext.extension_name_as_c_str().ok() == Some(ash::ext::pci_bus_info::NAME));
        let mut bus = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        if supports_pci {
            props = props.push_next(&mut bus);
        }
        unsafe { instance.get_physical_device_properties2(handle, &mut props) };
        let props = props.properties;
        let kind = match props.device_type {
            vk::PhysicalDeviceType::DISCRETE_GPU => DeviceKind::Discrete,
            vk::PhysicalDeviceType::INTEGRATED_GPU => DeviceKind::Integrated,
            vk::PhysicalDeviceType::VIRTUAL_GPU => DeviceKind::Unknown,
            _ => continue,
        };
        let queues = unsafe { instance.get_physical_device_queue_family_properties(handle) };
        if props.api_version >= vk::API_VERSION_1_2
            && queues.iter().any(|queue| {
                queue.queue_count > 0 && queue.queue_flags.contains(vk::QueueFlags::COMPUTE)
            })
        {
            devices.push(VulkanDevice {
                luid: (id.device_luid_valid == vk::TRUE).then_some(id.device_luid),
                vendor: props.vendor_id,
                device: props.device_id,
                kind,
                index,
                uuid: (id.device_uuid != [0; 16]).then(|| uuid_hex(id.device_uuid)),
                pci: supports_pci.then(|| {
                    pci_bus(
                        bus.pci_domain,
                        bus.pci_bus,
                        bus.pci_device,
                        bus.pci_function,
                    )
                }),
            });
        }
    }
    Ok(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_features_and_name_are_filled() {
        // Windows 11 24H2 needs SSE4.2, and every x86-64 test host has it.
        let features = cpu_features();
        assert!(features.iter().any(|name| name == "sse4_2"), "{features:?}");
        assert!(features
            .iter()
            .all(|name| !name.contains('.') && name.to_lowercase() == *name));
        let report = detect_hardware().report(false);
        assert!(report.contains("CPU features: sse4_2"), "{report}");
        assert!(cpu_name().is_some_and(|name| !name.is_empty()));
    }

    // Recorded probe fields, with synthetic names and LUIDs so the cases are
    // independent of the machine running them.
    fn dxgi_fixture() -> Vec<Adapter> {
        [
            (0x8086, 0x9a49, 0, 1, 0, "Integrated"),
            (0x10de, 0x2c02, 16, 2, 0, "NVIDIA"),
            (0x1002, 0x744c, 24, 3, 0, "AMD"),
            (0x1414, 0x008c, 0, 4, DXGI_ADAPTER_FLAG_SOFTWARE, "Software"),
        ]
        .into_iter()
        .filter_map(|(vendor, device, gib, luid, flags, name)| {
            let mut description = [0; 128];
            for (unit, value) in description.iter_mut().zip(name.encode_utf16()) {
                *unit = value;
            }
            adapter_description(&AdapterDesc {
                description,
                vendor,
                device,
                subsystem: 0,
                revision: 0,
                dedicated_video_memory: gib << 30,
                dedicated_system_memory: 0,
                shared_system_memory: 16 << 30,
                luid: LUID {
                    LowPart: luid,
                    HighPart: 0,
                },
                flags,
            })
        })
        .collect()
    }

    fn vulkan_fixture() -> Vec<VulkanDevice> {
        let dxgi = dxgi_fixture();
        vec![
            VulkanDevice {
                luid: Some(dxgi[2].luid),
                vendor: dxgi[2].vendor,
                device: dxgi[2].device,
                kind: DeviceKind::Discrete,
                index: 0,
                uuid: None,
                pci: None,
            },
            VulkanDevice {
                luid: None,
                vendor: dxgi[0].vendor,
                device: dxgi[0].device,
                kind: DeviceKind::Integrated,
                index: 2,
                uuid: None,
                pci: None,
            },
        ]
    }

    #[test]
    fn recorded_adapters_select_by_capacity_and_keep_cuda_available() {
        let mut hardware = Hardware::default();
        let mut id = [0; 16];
        id[15] = 1;
        detect_graphics(
            &mut hardware,
            || Ok(dxgi_fixture()),
            || {
                Ok(vec![CudaDevice {
                    luid: dxgi_fixture()[1].luid,
                    uuid: cuda_uuid(id),
                    pci: Some("0000:01:00.0".into()),
                    kind: DeviceKind::Discrete,
                }])
            },
            || Ok(vulkan_fixture()),
        );
        assert_eq!(hardware.gpus.len(), 3);
        assert_eq!(hardware.gpus[0].vram_bytes, None);
        assert_eq!(hardware.gpus[0].vulkan_index, Some(2));
        assert_eq!(hardware.gpus[1].vram_bytes, Some(16 << 30));
        assert_eq!(hardware.gpus[2].vram_bytes, Some(24 << 30));
        assert_eq!(hardware.select(false).gpu_index, Some(2));
        hardware.gpu_preference = hardware.gpus[1].identity();
        let selected = hardware.select(false);
        assert_eq!(selected.backend, Backend::Cuda);
        assert_eq!(selected.gpu_index, Some(1));
        assert_eq!(
            selected.selector.as_deref(),
            Some("GPU-00000000-0000-0000-0000-000000000001")
        );
        assert_eq!(hardware.select(true).backend, Backend::Cpu);

        detect_graphics(
            &mut hardware,
            || Ok(dxgi_fixture()),
            || anyhow::bail!("missing CUDA fixture"),
            || Ok(vulkan_fixture()),
        );
        let selected = hardware.select(false);
        assert_eq!(selected.backend, Backend::Vulkan);
        assert_eq!(selected.gpu_index, Some(2));
        assert_eq!(selected.selector.as_deref(), Some("0"));

        let mut hardware = Hardware::default();
        detect_graphics(
            &mut hardware,
            || Ok(dxgi_fixture()),
            || anyhow::bail!("missing CUDA fixture"),
            || anyhow::bail!("missing Vulkan fixture"),
        );
        assert_eq!(hardware.select(false).backend, Backend::Cpu);
        assert!(hardware.report(false).contains("missing Vulkan fixture"));
    }

    #[test]
    fn vulkan_without_luid_does_not_guess_between_identical_adapters() {
        let mut adapters = dxgi_fixture();
        let mut extra = dxgi_fixture().remove(0);
        extra.luid[0] = 9;
        adapters.push(extra);
        match_vulkan(&mut adapters, &vulkan_fixture());
        assert_eq!(adapters[2].gpu.vulkan_index, Some(0));
        assert_eq!(adapters[0].gpu.vulkan_index, None);
        assert_eq!(adapters[3].gpu.vulkan_index, None);
    }

    #[test]
    fn dxgi_failure_selects_cpu_and_notes_the_reason() {
        let mut hardware = Hardware::default();
        let note = detect_graphics(
            &mut hardware,
            || anyhow::bail!("synthetic DXGI failure"),
            || unreachable!(),
            || unreachable!(),
        );
        assert_eq!(hardware.select(false).backend, Backend::Cpu);
        assert!(note.contains("synthetic DXGI failure"));
        assert!(note.ends_with("Using the CPU for managed local models."));
    }
}
