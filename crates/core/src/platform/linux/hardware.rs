use crate::runtime::{pci_bus, uuid_hex, DeviceKind, Gpu, Hardware};
use anyhow::{ensure, Context, Result};
use ash::{vk, Entry};
use std::ffi::{c_char, c_int, CStr};
use std::fs;
use std::path::Path;

const NVIDIA: u32 = 0x10de;

struct Adapter {
    vendor: u32,
    device: Option<u32>,
    pci: Option<String>,
    gpu: Gpu,
}

pub(crate) fn detect_hardware() -> Hardware {
    let mut hardware = Hardware::default();
    let mut adapters = inventory(Path::new("/proc"), Path::new("/sys"), &mut hardware);
    match vulkan() {
        Ok(devices) => {
            for device in devices {
                merge_vulkan(&mut adapters, device);
            }
        }
        Err(error) => hardware
            .warnings
            .push(format!("Vulkan detection unavailable: {error:#}")),
    }
    // A machine without an NVIDIA display adapter may still have a CUDA
    // compute card. A missing CUDA driver is ordinary on a non-NVIDIA machine.
    match cuda() {
        Ok(devices) => {
            for device in devices {
                merge_cuda(&mut adapters, device);
            }
        }
        Err(error) if adapters.iter().any(|adapter| adapter.vendor == NVIDIA) => {
            hardware
                .warnings
                .push(format!("CUDA detection unavailable: {error:#}"));
        }
        Err(_) => {}
    }
    let pci_ids = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"]
        .into_iter()
        .find_map(|file| fs::read_to_string(file).ok());
    hardware.gpus = adapters
        .into_iter()
        .map(|mut adapter| {
            if let (Some(ids), Some(device)) = (&pci_ids, adapter.device) {
                let name = pci_name(ids, adapter.vendor, device)
                    .filter(|_| adapter.vendor != NVIDIA || adapter.gpu.name.starts_with("PCI "));
                if let Some(name) = name {
                    adapter.gpu.name = name.to_owned();
                }
            }
            if adapter.gpu.kind != DeviceKind::Integrated {
                adapter.gpu.shared_vram_bytes = None;
            }
            adapter.gpu
        })
        .collect();
    hardware
}

fn merge_vulkan(adapters: &mut Vec<Adapter>, mut device: Adapter) {
    if let Some(system) = match_adapter(adapters, &device) {
        if system.gpu.vulkan_index.is_some() {
            return;
        }
        system.pci = system.pci.take().or(device.pci);
        device.gpu.pci_bus.clone_from(&system.pci);
        system.gpu = Gpu {
            vram_bytes: system.gpu.vram_bytes.or(device.gpu.vram_bytes),
            shared_vram_bytes: system
                .gpu
                .shared_vram_bytes
                .or(device.gpu.shared_vram_bytes),
            ..device.gpu
        };
    } else {
        adapters.push(device);
    }
}

fn merge_cuda(adapters: &mut Vec<Adapter>, device: Adapter) {
    if let Some(system) = match_adapter(adapters, &device) {
        system.gpu.cuda_uuid = device.gpu.cuda_uuid;
        system.pci = system.pci.take().or(device.pci);
        system.gpu.pci_bus.clone_from(&system.pci);
        if device.gpu.kind == DeviceKind::Integrated {
            system.gpu.shared_vram_bytes = system
                .gpu
                .shared_vram_bytes
                .or(device.gpu.shared_vram_bytes);
        } else {
            system.gpu.vram_bytes = device.gpu.vram_bytes;
        }
        system.gpu.name = device.gpu.name;
        if system.gpu.kind == DeviceKind::Unknown {
            system.gpu.kind = device.gpu.kind;
        }
    } else {
        adapters.push(device);
    }
}

fn match_adapter<'a>(adapters: &'a mut [Adapter], device: &Adapter) -> Option<&'a mut Adapter> {
    if let Some(index) = adapters
        .iter()
        .position(|adapter| adapter.same_address(device))
    {
        return adapters.get_mut(index);
    }
    // Some Vulkan drivers omit PCI addresses. A CUDA UUID can still identify
    // the same NVIDIA board. A PCI model match is safe only for one unclaimed card.
    let mut matches = adapters.iter_mut().filter(|adapter| {
        if adapter.pci.is_some() && device.pci.is_some() {
            return false;
        }
        if let (Some(left), Some(right)) = (&adapter.gpu.vulkan_uuid, &device.gpu.vulkan_uuid) {
            return left == right;
        }
        if let (Some(vk), Some(cuda)) = (&adapter.gpu.vulkan_uuid, &device.gpu.cuda_uuid) {
            return cuda
                .strip_prefix("GPU-")
                .is_some_and(|id| id.replace('-', "") == *vk);
        }
        adapter.gpu.vulkan_uuid.is_none()
            && adapter.vendor == device.vendor
            && adapter.device.is_some()
            && adapter.device == device.device
    });
    let matched = matches.next()?;
    matches.next().is_none().then_some(matched)
}

impl Adapter {
    fn same_address(&self, other: &Self) -> bool {
        self.pci.is_some() && self.pci == other.pci
    }

    fn new(vendor: u32, device: Option<u32>, pci: Option<String>, name: String) -> Self {
        Self {
            vendor,
            device,
            pci: pci.clone(),
            gpu: Gpu {
                vendor: match vendor {
                    NVIDIA => "NVIDIA".into(),
                    0x1002 => "AMD".into(),
                    0x8086 => "Intel".into(),
                    0x1af4 => "Virtio".into(),
                    0x102b => "Matrox".into(),
                    0x1a03 => "ASPEED".into(),
                    _ => format!("vendor {vendor:#06x}"),
                },
                name,
                vram_bytes: None,
                shared_vram_bytes: None,
                pci_bus: pci,
                pci_ids: device.map(|device| (vendor, device)),
                vulkan_uuid: None,
                kind: DeviceKind::Unknown,
                cuda_uuid: None,
                vulkan_index: None,
            },
        }
    }
}

fn field<'a>(info: &'a str, key: &str) -> Option<&'a str> {
    info.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim() == key)
        .map(|(_, value)| value.trim())
}

pub(crate) fn available_ram() -> Option<u64> {
    memory_field(&fs::read_to_string("/proc/meminfo").ok()?, "MemAvailable")
}

fn memory_field(info: &str, key: &str) -> Option<u64> {
    let mut value = field(info, key)?.split_whitespace();
    let kib = value.next()?.parse::<u64>().ok()?;
    (value.next()? == "kB").then_some(())?;
    kib.checked_mul(1024)
}

fn nvml() -> Option<&'static crate::platform::Nvml> {
    static NVML: std::sync::OnceLock<Option<crate::platform::Nvml>> = std::sync::OnceLock::new();
    crate::platform::cached_once(&NVML, || {
        // Only the system driver library exposes the NVIDIA device's free VRAM.
        let library = unsafe { libloading::Library::new("libnvidia-ml.so.1") }.ok()?;
        crate::platform::Nvml::init(library)
    })
}

pub(crate) fn available_vram(uuid: &str) -> Option<u64> {
    nvml()?.free_vram(uuid)
}

fn inventory(proc: &Path, sys: &Path, hardware: &mut Hardware) -> Vec<Adapter> {
    let mem = fs::read_to_string(proc.join("meminfo"));
    hardware.ram_bytes = mem.ok().and_then(|mem| memory_field(&mem, "MemTotal"));
    if hardware.ram_bytes.is_none() {
        hardware.warnings.push("RAM detection unavailable".into());
    }
    match fs::read_to_string(proc.join("cpuinfo")) {
        Ok(cpu) => {
            hardware.cpu_model = ["model name", "Hardware", "Processor"]
                .into_iter()
                .find_map(|key| field(&cpu, key))
                .map(str::to_owned);
            let physical_cores = cpu
                .split("\n\n")
                .filter_map(|processor| {
                    Some((
                        field(processor, "physical id")?,
                        field(processor, "core id")?,
                    ))
                })
                .collect::<std::collections::HashSet<_>>()
                .len();
            hardware.cpu_cores = (physical_cores > 0).then(|| {
                let available = std::thread::available_parallelism().map_or(1, usize::from);
                physical_cores.min(available)
            });
            hardware.cpu_features = field(&cpu, "flags")
                .or_else(|| field(&cpu, "Features"))
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_owned)
                .collect();
        }
        Err(e) => hardware
            .warnings
            .push(format!("CPU detection unavailable: {e}")),
    }

    let mut cards = match drm(sys) {
        Ok(adapters) => adapters,
        Err(e) => {
            hardware
                .warnings
                .push(format!("DRM inventory unavailable: {e}"));
            Vec::new()
        }
    };
    match pci_adapters(sys) {
        Ok(pci) => {
            for adapter in pci {
                if !cards.iter().any(|card| card.same_address(&adapter)) {
                    cards.push(adapter);
                }
            }
        }
        Err(e) => hardware
            .warnings
            .push(format!("PCI graphics inventory unavailable: {e}")),
    }
    cards
}

pub(crate) fn display_gpu_pci_ids(drm: &Path) -> Option<(u32, u32)> {
    let mut display_card = None;
    for connector in fs::read_dir(drm).ok()?.filter_map(std::result::Result::ok) {
        let name = connector.file_name();
        let Some((card, _)) = name.to_str().and_then(|name| name.split_once('-')) else {
            continue;
        };
        if fs::read_to_string(connector.path().join("enabled"))
            .is_ok_and(|value| value.trim() == "enabled")
            && fs::read_to_string(connector.path().join("status"))
                .is_ok_and(|value| value.trim() == "connected")
        {
            if display_card
                .as_deref()
                .is_some_and(|current| current != card)
            {
                return None;
            }
            display_card = Some(card.to_owned());
        }
    }
    let device = drm.join(display_card?).join("device");
    Some((
        read_hex(&device.join("vendor"))?,
        read_hex(&device.join("device"))?,
    ))
}

fn drm(sys: &Path) -> Result<Vec<Adapter>> {
    let mut cards = fs::read_dir(sys.join("class/drm"))?.collect::<std::io::Result<Vec<_>>>()?;
    cards.sort_by_key(|entry| entry.file_name());
    let mut adapters = Vec::new();
    for card in cards {
        let name = card.file_name();
        if !name
            .to_string_lossy()
            .strip_prefix("card")
            .is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        adapters.extend(sys_adapter(
            &card.path().join("device"),
            &name.to_string_lossy(),
        ));
    }
    Ok(adapters)
}

fn pci_adapters(sys: &Path) -> Result<Vec<Adapter>> {
    let devices = match fs::read_dir(sys.join("bus/pci/devices")) {
        Ok(devices) => devices,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut devices = devices.collect::<std::io::Result<Vec<_>>>()?;
    devices.sort_by_key(|device| device.file_name());
    let mut adapters = Vec::new();
    for device in devices {
        let path = device.path();
        if read_hex(&path.join("class")).is_some_and(|class| class >> 16 == 0x03) {
            adapters.extend(sys_adapter(&path, &device.file_name().to_string_lossy()));
        }
    }
    Ok(adapters)
}

fn sys_adapter(path: &Path, fallback_name: &str) -> Option<Adapter> {
    let vendor = read_hex(&path.join("vendor"))?;
    let device = read_hex(&path.join("device"));
    let uevent = fs::read_to_string(path.join("uevent")).unwrap_or_default();
    let property = |key| {
        uevent
            .lines()
            .filter_map(|line| line.split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, value)| value)
    };
    let pci = property("PCI_SLOT_NAME").map(str::to_owned);
    let name = device.map_or_else(
        || fallback_name.to_owned(),
        |device| format!("PCI {vendor:04x}:{device:04x}"),
    );
    let mut adapter = Adapter::new(vendor, device, pci, name);
    adapter.gpu.vram_bytes = read_bytes(path, "mem_info_vram_total");
    adapter.gpu.shared_vram_bytes = read_bytes(path, "mem_info_gtt_total");
    Some(adapter)
}

fn read_bytes(path: &Path, property: &str) -> Option<u64> {
    fs::read_to_string(path.join(property))
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub(crate) fn gpu_available_vram(gpu: &Gpu) -> Option<u64> {
    if let Some(free) = gpu.cuda_uuid.as_deref().and_then(available_vram) {
        return Some(free);
    }
    let path = Path::new("/sys/bus/pci/devices").join(gpu.pci_bus.as_ref()?);
    let free =
        |total, used| Some(read_bytes(&path, total)?.saturating_sub(read_bytes(&path, used)?));
    let dedicated = free("mem_info_vram_total", "mem_info_vram_used");
    if gpu.kind != DeviceKind::Integrated {
        return dedicated;
    }
    let shared = free("mem_info_gtt_total", "mem_info_gtt_used")
        .or(gpu.shared_vram_bytes)
        .zip(available_ram())
        .map(|(shared, ram)| shared.min(ram));
    match (dedicated, shared) {
        (Some(dedicated), Some(shared)) => Some(dedicated.saturating_add(shared)),
        _ => dedicated.or(shared),
    }
}

fn pci_name(ids: &str, vendor: u32, device: u32) -> Option<&str> {
    let vendor = format!("{vendor:04x} ");
    let device = format!("\t{device:04x} ");
    ids.lines()
        .skip_while(|line| !line.starts_with(&vendor))
        .skip(1)
        .take_while(|line| line.starts_with(['\t', '#']) || line.is_empty())
        .find_map(|line| line.strip_prefix(&device))
        .map(str::trim)
}

fn read_hex(path: &Path) -> Option<u32> {
    let text = fs::read_to_string(path).ok()?;
    u32::from_str_radix(text.trim().strip_prefix("0x")?, 16).ok()
}

fn vulkan_entry() -> Result<&'static Entry> {
    static ENTRY: std::sync::OnceLock<std::result::Result<Entry, String>> =
        std::sync::OnceLock::new();
    ENTRY
        .get_or_init(|| {
            // SAFETY: ash loads the system Vulkan implementation once and keeps
            // it alive for the process so repeated hardware checks do not reload it.
            unsafe { Entry::load() }
                .context("loading the Vulkan driver")
                .map_err(|error| format!("{error:#}"))
        })
        .as_ref()
        .map_err(|message| anyhow::anyhow!("{message}"))
}

fn vulkan() -> Result<Vec<Adapter>> {
    let entry = vulkan_entry()?;
    let version = unsafe { entry.try_enumerate_instance_version()? }.unwrap_or(vk::API_VERSION_1_0);
    ensure!(version >= vk::API_VERSION_1_2, "llama.cpp needs Vulkan 1.2");
    let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
    let create = vk::InstanceCreateInfo::default().application_info(&app);
    let instance = unsafe { entry.create_instance(&create, None)? };
    let result = vulkan_adapters(&instance);
    unsafe { instance.destroy_instance(None) };
    result
}

fn vulkan_adapters(instance: &ash::Instance) -> Result<Vec<Adapter>> {
    let mut adapters = Vec::new();
    // SAFETY: the handles are enumerated from this live instance and all
    // property/extension buffers remain valid for the duration of each call.
    for (index, device) in unsafe { instance.enumerate_physical_devices()? }
        .into_iter()
        .enumerate()
    {
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        unsafe { instance.get_physical_device_properties2(device, &mut props) };
        let props = props.properties;
        let Some(kind) = physical_kind(props.device_type) else {
            continue;
        };
        let mut bus = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
        let extensions = unsafe { instance.enumerate_device_extension_properties(device)? };
        let supports_pci = extensions
            .iter()
            .any(|ext| ext.extension_name_as_c_str().ok() == Some(ash::ext::pci_bus_info::NAME));
        let pci = supports_pci.then(|| {
            let mut more = vk::PhysicalDeviceProperties2::default().push_next(&mut bus);
            unsafe { instance.get_physical_device_properties2(device, &mut more) };
            pci_bus(
                bus.pci_domain,
                bus.pci_bus,
                bus.pci_device,
                bus.pci_function,
            )
        });
        let name = props.device_name_as_c_str()?.to_string_lossy().into_owned();
        let mut adapter = Adapter::new(props.vendor_id, Some(props.device_id), pci, name);
        adapter.gpu.kind = kind;
        let memory = unsafe { instance.get_physical_device_memory_properties(device) };
        let queues = unsafe { instance.get_physical_device_queue_family_properties(device) };
        adapter.gpu.vulkan_uuid = (id.device_uuid != [0; 16]).then(|| uuid_hex(id.device_uuid));
        let local_bytes = memory.memory_heaps[..memory.memory_heap_count as usize]
            .iter()
            .filter(|heap| heap.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL))
            .map(|heap| heap.size)
            .max();
        if kind == DeviceKind::Integrated {
            adapter.gpu.shared_vram_bytes = local_bytes;
        } else {
            adapter.gpu.vram_bytes = local_bytes;
        }
        if props.api_version >= vk::API_VERSION_1_2
            && queues.iter().any(|queue| {
                queue.queue_count > 0 && queue.queue_flags.contains(vk::QueueFlags::COMPUTE)
            })
        {
            adapter.gpu.vulkan_index = Some(index);
        }
        adapters.push(adapter);
    }
    Ok(adapters)
}

fn physical_kind(kind: vk::PhysicalDeviceType) -> Option<DeviceKind> {
    match kind {
        vk::PhysicalDeviceType::DISCRETE_GPU => Some(DeviceKind::Discrete),
        vk::PhysicalDeviceType::INTEGRATED_GPU => Some(DeviceKind::Integrated),
        vk::PhysicalDeviceType::VIRTUAL_GPU => Some(DeviceKind::Unknown),
        _ => None,
    }
}

fn cuda_driver() -> Result<&'static libloading::Library> {
    static DRIVER: std::sync::OnceLock<std::result::Result<libloading::Library, String>> =
        std::sync::OnceLock::new();
    DRIVER
        .get_or_init(|| {
            (|| -> Result<libloading::Library> {
                // SAFETY: libcuda.so.1 stays loaded for the process lifetime and
                // `cuInit(0)` runs once on first load.
                unsafe {
                    let driver = libloading::Library::new("libcuda.so.1")
                        .context("loading the CUDA driver")?;
                    let init = driver.get::<unsafe extern "C" fn(u32) -> c_int>(b"cuInit")?;
                    cuda_ok(init(0))?;
                    Ok(driver)
                }
            })()
            .map_err(|error| format!("{error:#}"))
        })
        .as_ref()
        .map_err(|message| anyhow::anyhow!("{message}"))
}

fn cuda() -> Result<Vec<Adapter>> {
    let driver = cuda_driver()?;
    // SAFETY: symbols use the signatures from the CUDA Driver API and do not
    // outlive the process-lifetime driver library. All output buffers use its required sizes.
    unsafe {
        let version =
            driver.get::<unsafe extern "C" fn(*mut c_int) -> c_int>(b"cuDriverGetVersion")?;
        let count = driver.get::<unsafe extern "C" fn(*mut c_int) -> c_int>(b"cuDeviceGetCount")?;
        let device =
            driver.get::<unsafe extern "C" fn(*mut c_int, c_int) -> c_int>(b"cuDeviceGet")?;
        let name = driver
            .get::<unsafe extern "C" fn(*mut c_char, c_int, c_int) -> c_int>(b"cuDeviceGetName")?;
        let address = driver.get::<unsafe extern "C" fn(*mut c_char, c_int, c_int) -> c_int>(
            b"cuDeviceGetPCIBusId",
        )?;
        let memory = driver
            .get::<unsafe extern "C" fn(*mut usize, c_int) -> c_int>(b"cuDeviceTotalMem_v2")?;
        let uuid = driver
            .get::<unsafe extern "C" fn(*mut [u8; 16], c_int) -> c_int>(b"cuDeviceGetUuid")?;
        let attribute = driver.get::<unsafe extern "C" fn(*mut c_int, c_int, c_int) -> c_int>(
            b"cuDeviceGetAttribute",
        )?;

        let mut api_version = 0;
        cuda_ok(version(&mut api_version))?;
        ensure!(
            api_version >= 12080,
            "pinned CUDA build needs a driver supporting CUDA 12.8"
        );
        let mut num = 0;
        cuda_ok(count(&mut num))?;
        let mut adapters = Vec::new();
        for ordinal in 0..num {
            let (mut handle, mut bytes, mut integrated) = (0, 0, 0);
            let (mut name_buf, mut address_buf, mut id) = ([0u8; 256], [0u8; 32], [0u8; 16]);
            cuda_ok(device(&mut handle, ordinal))?;
            cuda_ok(name(name_buf.as_mut_ptr().cast(), 256, handle))?;
            cuda_ok(address(address_buf.as_mut_ptr().cast(), 32, handle))?;
            cuda_ok(memory(&mut bytes, handle))?;
            cuda_ok(uuid(&mut id, handle))?;
            // CU_DEVICE_ATTRIBUTE_INTEGRATED is 18 in the CUDA Driver API.
            cuda_ok(attribute(&mut integrated, 18, handle))?;
            let bus = CStr::from_bytes_until_nul(&address_buf)?
                .to_str()?
                .to_ascii_lowercase();
            let model = CStr::from_bytes_until_nul(&name_buf)?
                .to_string_lossy()
                .into_owned();
            let mut adapter = Adapter::new(NVIDIA, None, Some(bus), model);
            adapter.gpu.kind = if integrated == 0 {
                DeviceKind::Discrete
            } else {
                DeviceKind::Integrated
            };
            if adapter.gpu.kind == DeviceKind::Integrated {
                adapter.gpu.shared_vram_bytes = Some(bytes as u64);
            } else {
                adapter.gpu.vram_bytes = Some(bytes as u64);
            }
            adapter.gpu.cuda_uuid = Some(cuda_uuid(id));
            adapters.push(adapter);
        }
        Ok(adapters)
    }
}

fn cuda_ok(code: c_int) -> Result<()> {
    ensure!(code == 0, "CUDA driver returned error {code}");
    Ok(())
}

fn cuda_uuid(id: [u8; 16]) -> String {
    use std::fmt::Write;
    let mut uuid = String::from("GPU-");
    for (index, byte) in id.into_iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            uuid.push('-');
        }
        write!(uuid, "{byte:02x}").expect("writing to a String");
    }
    uuid
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{tests::TestHome, Backend};

    #[test]
    fn proc_and_drm_inventory_uses_synthetic_files_and_ignores_connectors() {
        let temp = TestHome::new();
        let proc = temp.path().join("proc");
        let sys = temp.path().join("sys");
        fs::create_dir(&proc).unwrap();
        fs::write(
            proc.join("meminfo"),
            "MemTotal:       8388608 kB\nMemFree: 1 kB\n",
        )
        .unwrap();
        fs::write(
            proc.join("cpuinfo"),
            "processor : 0\nmodel name : Fixture PC\nflags : sse2 avx2\n",
        )
        .unwrap();

        for (name, vendor, device, pci, vram) in [
            ("card0", "1002", "000a", "0000:02:00.0", 268_435_456u64),
            ("card1", "10de", "100b", "0000:01:00.0", 8_589_934_592),
            ("card1-HDMI-A-1", "10de", "100b", "0000:01:00.0", 0),
        ] {
            let drm = sys.join("class/drm").join(name).join("device");
            fs::create_dir_all(&drm).unwrap();
            fs::write(drm.join("vendor"), format!("0x{vendor}\n")).unwrap();
            fs::write(drm.join("device"), format!("0x{device}\n")).unwrap();
            fs::write(
                drm.join("uevent"),
                format!("PCI_ID={vendor}:{device}\nPCI_SLOT_NAME={pci}\n"),
            )
            .unwrap();
            fs::write(drm.join("mem_info_vram_total"), format!("{vram}\n")).unwrap();
        }
        let unbound = sys.join("bus/pci/devices/0000:03:00.0");
        fs::create_dir_all(&unbound).unwrap();
        fs::write(unbound.join("class"), "0x030200").unwrap();
        fs::write(unbound.join("vendor"), "0x8086").unwrap();
        fs::write(unbound.join("device"), "0x000c").unwrap();
        fs::write(unbound.join("uevent"), "PCI_SLOT_NAME=0000:03:00.0").unwrap();

        let mut hardware = Hardware::default();
        let adapters = inventory(&proc, &sys, &mut hardware);
        assert_eq!(hardware.ram_bytes, Some(8 * (1 << 30)));
        assert_eq!(hardware.cpu_model.as_deref(), Some("Fixture PC"));
        assert_eq!(hardware.cpu_features, ["sse2", "avx2"]);
        assert_eq!(adapters.len(), 3);
        assert_eq!(
            (adapters[0].gpu.vendor.as_str(), adapters[0].gpu.vram_bytes),
            ("AMD", Some(1 << 28))
        );
        assert_eq!(
            (adapters[1].gpu.vendor.as_str(), adapters[1].gpu.vram_bytes),
            ("NVIDIA", Some(8 * (1 << 30)))
        );
        assert!(hardware.warnings.is_empty());
        assert_eq!(adapters[2].gpu.vendor, "Intel");
        assert_eq!(
            pci_name("8086  Intel\n\t000c  Fixture GPU\n", 0x8086, 0x000c),
            Some("Fixture GPU")
        );
    }

    #[test]
    fn desktop_gpu_requires_all_enabled_connectors_to_use_one_card() {
        let temp = TestHome::new();
        for (card, vendor, device) in [("card0", "0x1002", "0x164e"), ("card1", "0x10de", "0x2c02")]
        {
            let path = temp.path().join(card).join("device");
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("vendor"), vendor).unwrap();
            fs::write(path.join("device"), device).unwrap();
        }
        for (connector, enabled) in [
            ("card0-eDP-1", "enabled"),
            ("card0-HDMI-A-1", "enabled"),
            ("card1-DP-1", "disabled"),
        ] {
            let path = temp.path().join(connector);
            fs::create_dir(&path).unwrap();
            fs::write(path.join("enabled"), enabled).unwrap();
            fs::write(path.join("status"), "connected").unwrap();
        }
        assert_eq!(display_gpu_pci_ids(temp.path()), Some((0x1002, 0x164e)));
        fs::write(temp.path().join("card1-DP-1/enabled"), "enabled").unwrap();
        assert_eq!(display_gpu_pci_ids(temp.path()), None);
    }

    #[test]
    fn missing_system_interfaces_report_cpu_fallback() {
        let temp = TestHome::new();
        let mut hardware = Hardware::default();
        assert!(inventory(
            &temp.path().join("proc"),
            &temp.path().join("sys"),
            &mut hardware
        )
        .is_empty());
        assert_eq!(hardware.warnings.len(), 3);
        assert_eq!(hardware.select(false).backend, Backend::Cpu);
        assert!(hardware
            .report(false)
            .contains("no usable GPU backend was detected"));
    }

    #[test]
    fn desktop_and_laptop_merge_compute_devices_with_their_pci_cards() {
        for (discrete, discrete_gib, integrated, integrated_bus, nvidia_vulkan_index) in [
            (
                "NVIDIA GeForce RTX 5080",
                16,
                "Radeon 610M",
                "0000:7a:00.0",
                0,
            ),
            (
                "NVIDIA GeForce RTX 3070 Laptop GPU",
                8,
                "Radeon Graphics",
                "0000:05:00.0",
                2,
            ),
        ] {
            let nvidia_bus = "0000:01:00.0";
            let mut adapters = vec![
                Adapter::new(
                    NVIDIA,
                    Some(1),
                    Some(nvidia_bus.into()),
                    "PCI NVIDIA".into(),
                ),
                Adapter::new(
                    0x1002,
                    Some(2),
                    Some(integrated_bus.into()),
                    "PCI AMD".into(),
                ),
            ];
            adapters[1].gpu.vram_bytes = Some(512 << 20);
            adapters[1].gpu.shared_vram_bytes = Some(8 << 30);
            // llvmpipe occupies an enumeration slot without becoming a GPU.
            assert_eq!(physical_kind(vk::PhysicalDeviceType::CPU), None);
            for (vendor, device, bus, name, index, kind) in [
                (
                    NVIDIA,
                    1,
                    nvidia_bus,
                    discrete,
                    nvidia_vulkan_index,
                    DeviceKind::Discrete,
                ),
                (
                    0x1002,
                    2,
                    integrated_bus,
                    integrated,
                    1,
                    DeviceKind::Integrated,
                ),
            ] {
                let mut probe = Adapter::new(vendor, Some(device), Some(bus.into()), name.into());
                probe.gpu.kind = kind;
                probe.gpu.vulkan_index = Some(index);
                probe.gpu.vulkan_uuid = Some(uuid_hex([device as u8; 16]));
                merge_vulkan(&mut adapters, probe);
            }
            let mut probe = Adapter::new(NVIDIA, None, Some(nvidia_bus.into()), discrete.into());
            probe.gpu.cuda_uuid = Some(cuda_uuid([1; 16]));
            probe.gpu.vram_bytes = Some(discrete_gib << 30);
            probe.gpu.kind = DeviceKind::Discrete;
            merge_cuda(&mut adapters, probe);

            assert_eq!(adapters.len(), 2);
            let hardware = Hardware {
                gpus: adapters.into_iter().map(|adapter| adapter.gpu).collect(),
                ..Hardware::default()
            };
            assert_eq!(hardware.gpus[0].name, discrete);
            assert_eq!(hardware.gpus[0].vram_bytes, Some(discrete_gib << 30));
            assert_eq!(
                hardware.gpus[0].backends().collect::<Vec<_>>(),
                [Backend::Cuda, Backend::Vulkan]
            );
            assert_eq!(hardware.gpus[1].name, integrated);
            assert_eq!(hardware.gpus[1].kind, DeviceKind::Integrated);
            assert_eq!(hardware.gpus[1].vram_bytes, Some(512 << 20));
            assert_eq!(hardware.gpus[1].shared_vram_bytes, Some(8 << 30));
            assert_eq!(hardware.select(false).backend, Backend::Cuda);
            assert!(!hardware.report(false).contains("llvmpipe"));
        }
    }

    #[test]
    fn identical_nvidia_boards_keep_distinct_identities_and_vulkan_recovers_without_cuda() {
        let mut adapters = Vec::new();
        for (card, bus) in [(0_u8, "0000:01:00.0"), (1, "0000:03:00.0")] {
            let mut vk = Adapter::new(
                NVIDIA,
                Some(0x2c02),
                Some(bus.into()),
                "NVIDIA GeForce RTX 5080".into(),
            );
            vk.gpu.kind = DeviceKind::Discrete;
            vk.gpu.vram_bytes = Some(16 << 30);
            vk.gpu.vulkan_uuid = Some(uuid_hex([card + 1; 16]));
            vk.gpu.vulkan_index = Some(usize::from(card));
            merge_vulkan(&mut adapters, vk);
            if card == 0 {
                let mut cuda = Adapter::new(
                    NVIDIA,
                    None,
                    Some(bus.into()),
                    "NVIDIA GeForce RTX 5080".into(),
                );
                cuda.gpu.cuda_uuid = Some(cuda_uuid([card + 1; 16]));
                cuda.gpu.vram_bytes = Some(16 << 30);
                merge_cuda(&mut adapters, cuda);
            }
        }
        let mut hardware = Hardware {
            gpus: adapters.into_iter().map(|adapter| adapter.gpu).collect(),
            ..Hardware::default()
        };
        assert_eq!(hardware.gpus.len(), 2);
        let first = hardware.gpus[0].identity();
        let cuda = hardware.gpus[0].cuda_uuid.take();
        assert_eq!(hardware.gpus[0].identity(), first);
        hardware.gpus[0].cuda_uuid = cuda;
        let id = hardware.gpus[1].identity().unwrap();
        assert_ne!(hardware.gpus[0].identity().as_deref(), Some(id.as_str()));
        let cfg = [("translation_gpu".into(), id.clone().into())]
            .into_iter()
            .collect();
        hardware = hardware.with_preference(&cfg);
        assert_eq!(hardware.select(false).backend, Backend::Vulkan);
        assert_eq!(hardware.select(false).selector.as_deref(), Some("1"));
        hardware.gpus.reverse();
        hardware.gpus[0].vulkan_index = Some(0);
        hardware.gpus[1].vulkan_index = Some(1);
        assert_eq!(hardware.select(false).id.as_deref(), Some(id.as_str()));
        assert_eq!(hardware.select(false).selector.as_deref(), Some("0"));
        hardware.gpus.remove(0);
        assert_eq!(hardware.missing_preference(), Some(id.as_str()));
        assert_eq!(hardware.select(false).backend, Backend::Cuda);
        crate::activity::with_test_session(|log| {
            let cursor = log.poll(Default::default(), usize::MAX).next;
            hardware.report_missing_preference();
            let events = log.poll(cursor, usize::MAX).events;
            assert!(events.iter().any(|event| event
                .to_string()
                .contains("Using Automatic translation hardware")));
        });
    }

    #[test]
    fn prefers_the_largest_usable_discrete_gpu_then_cuda_on_a_tie() {
        let mut hardware = Hardware::default();
        for (kind, memory, cuda, vulkan) in [
            (DeviceKind::Integrated, 24, None, Some(0)),
            (DeviceKind::Discrete, 32, None, None),
            (
                DeviceKind::Discrete,
                8,
                Some("GPU-small".to_owned()),
                Some(1),
            ),
            (DeviceKind::Discrete, 16, None, Some(3)),
        ] {
            let mut adapter = Adapter::new(NVIDIA, None, None, "Fixture GPU".into());
            adapter.gpu.kind = kind;
            adapter.gpu.vram_bytes = Some(memory * (1 << 30));
            adapter.gpu.cuda_uuid = cuda;
            adapter.gpu.vulkan_index = vulkan;
            hardware.gpus.push(adapter.gpu);
        }
        let device = hardware.select(false);
        assert_eq!(device.gpu_index, Some(3));
        assert_eq!(device.backend, Backend::Vulkan);
        hardware.gpus[2].vram_bytes = Some(16 << 30);
        let device = hardware.select(false);
        assert_eq!(device.gpu_index, Some(2));
        assert_eq!(device.backend, Backend::Cuda);
        assert_eq!(device.selector.as_deref(), Some("GPU-small"));
        hardware.gpus[2].cuda_uuid = None;
        hardware.gpus[2].vram_bytes = Some(8 << 30);
        let device = hardware.select(false);
        assert_eq!(device.gpu_index, Some(3));
        assert_eq!(device.backend, Backend::Vulkan);
        assert_eq!(device.selector.as_deref(), Some("3"));
        assert_eq!(hardware.select(true).backend, Backend::Cpu);
        assert!(hardware.report(true).contains("cpu_only is enabled"));
    }

    #[test]
    fn repeated_available_vram_queries_do_not_leak_fds() {
        if unsafe { libloading::Library::new("libnvidia-ml.so.1") }.is_err() {
            eprintln!("skipping repeated_available_vram_queries_do_not_leak_fds: libnvidia-ml.so.1 not available");
            return;
        }
        let hardware = detect_hardware();
        let gpu = hardware
            .gpus
            .iter()
            .find(|gpu| gpu.cuda_uuid.is_some())
            .cloned();
        // Count only eventfds, the handle NVML's init leaked once per load.
        // Other tests in this process open and close ordinary files meanwhile.
        let open_fds = || {
            fs::read_dir("/proc/self/fd")
                .unwrap()
                .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
                .filter(|target| target.to_string_lossy() == "anon_inode:[eventfd]")
                .count()
        };
        let query = || {
            if let Some(gpu) = &gpu {
                gpu_available_vram(gpu)
            } else {
                available_vram("GPU-00000000-0000-0000-0000-000000000000")
            }
        };
        // One warmup call initializes NVML once; 300 subsequent calls must not leak.
        let first = query();
        if gpu.is_some() {
            assert!(first.is_some(), "expected free VRAM from NVIDIA GPU");
        }
        let before = open_fds();
        for _ in 0..300 {
            let _ = query();
        }
        let after = open_fds();
        let growth = after.saturating_sub(before);
        eprintln!(
            "NVML fd check (gpu={:?}): before={before}, after={after}, growth={growth}",
            gpu.as_ref().map(|g| &g.name)
        );
        // The leak added one per call (300); allow a little noise from other
        // tests' runtimes, far below one per call.
        assert!(
            growth <= 10,
            "available_vram leaked file descriptors: before={before}, after={after}, growth={growth}"
        );
    }
}
