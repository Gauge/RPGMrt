use super::platform;
use crate::config::Settings;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Cuda,
    Vulkan,
    Cpu,
}

impl std::fmt::Display for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cuda => "CUDA",
            Self::Vulkan => "Vulkan",
            Self::Cpu => "CPU",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Discrete,
    Integrated,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gpu {
    pub vendor: String,
    pub name: String,
    pub vram_bytes: Option<u64>,
    pub kind: DeviceKind,
    pub shared_vram_bytes: Option<u64>,
    pub pci_bus: Option<String>,
    pub vulkan_uuid: Option<String>,
    pub(crate) pci_ids: Option<(u32, u32)>,
    pub cuda_uuid: Option<String>,
    pub vulkan_index: Option<usize>,
}

impl Gpu {
    pub fn identity(&self) -> Option<String> {
        self.cuda_identity()
            .or_else(|| self.vulkan_uuid.clone())
            .map(|uuid| self.qualified_id(&uuid))
            .or_else(|| self.pci_bus.clone())
    }

    fn cuda_identity(&self) -> Option<String> {
        self.cuda_uuid.as_ref().map(|uuid| {
            let Some(hex) = uuid.strip_prefix("GPU-") else {
                return uuid.clone();
            };
            let hex = hex.replace('-', "");
            if hex.len() == 32 && hex.bytes().all(|digit| digit.is_ascii_hexdigit()) {
                hex
            } else {
                uuid.clone()
            }
        })
    }

    fn qualified_id(&self, uuid: &str) -> String {
        self.pci_bus
            .as_ref()
            .map_or_else(|| uuid.to_owned(), |pci| format!("{pci}/{uuid}"))
    }

    pub fn matches_identity(&self, selection: &str) -> bool {
        [
            self.vulkan_uuid.as_deref(),
            self.cuda_uuid.as_deref(),
            self.cuda_identity().as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|uuid| selection == uuid || selection == self.qualified_id(uuid))
            || self.pci_bus.as_deref() == Some(selection)
    }

    pub(crate) fn available_vram(&self) -> Option<u64> {
        platform::gpu_available_vram(self)
    }

    pub(crate) fn usable_vram(&self) -> Option<u64> {
        match (self.vram_bytes, self.shared_vram_bytes) {
            (Some(dedicated), Some(shared)) if self.kind == DeviceKind::Integrated => {
                Some(dedicated.saturating_add(shared))
            }
            (None, shared) if self.kind == DeviceKind::Integrated => shared,
            (dedicated, _) => dedicated,
        }
    }

    pub fn choice_label(&self) -> String {
        let name = if self.name.starts_with(&self.vendor) {
            self.name.clone()
        } else {
            format!("{} {}", self.vendor, self.name)
        };
        let mut label = format!("{name} · {} dedicated", memory(self.vram_bytes));
        if self.kind == DeviceKind::Integrated {
            write!(label, " + {} shared", memory(self.shared_vram_bytes))
                .expect("writing to a String");
        }
        if let Some(bus) = &self.pci_bus {
            write!(label, " · {bus}").expect("writing to a String");
        }
        label
    }

    pub fn backends(&self) -> impl Iterator<Item = Backend> {
        [
            self.cuda_uuid.as_ref().map(|_| Backend::Cuda),
            self.vulkan_index.map(|_| Backend::Vulkan),
        ]
        .into_iter()
        .flatten()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub backend: Backend,
    pub gpu_index: Option<usize>,
    pub(crate) id: Option<String>,
    pub(crate) selector: Option<String>,
    pub(super) cpu_reason: Option<&'static str>,
}

impl Device {
    pub(crate) fn same_placement(&self, other: &Self) -> bool {
        self.backend == other.backend && self.id == other.id && self.selector == other.selector
    }

    pub fn label(&self, hardware: &Hardware) -> String {
        self.gpu_index.map_or_else(
            || "CPU".into(),
            |index| format!("{} ({})", hardware.gpus[index].name, self.backend),
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct Hardware {
    pub ram_bytes: Option<u64>,
    pub cpu_model: Option<String>,
    pub(crate) cpu_cores: Option<usize>,
    pub cpu_features: Vec<String>,
    pub gpus: Vec<Gpu>,
    pub warnings: Vec<String>,
    pub gpu_preference: Option<String>,
    /// The Settings choice of the GPU games render on ("auto" or an ID).
    pub(crate) game_gpu_preference: Option<String>,
}

impl Hardware {
    pub fn detect() -> Self {
        platform::detect_hardware()
    }

    pub fn with_preference(mut self, cfg: &Settings) -> Self {
        self.gpu_preference = Some(translation_preference(cfg).to_owned());
        self.game_gpu_preference =
            Some(cfg.playing.game_gpu.as_deref().unwrap_or("auto").to_owned());
        self
    }

    /// The GPU a game renders on, when it is known: the chosen game GPU, or
    /// on Linux the GPU driving the display (where a game renders unless
    /// told otherwise). `None` when it can't be told.
    pub(crate) fn game_gpu(&self) -> Option<usize> {
        #[cfg(target_os = "linux")]
        let display = {
            const PRIME: [&str; 4] = [
                "DRI_PRIME",
                "MESA_VK_DEVICE_SELECT",
                "__NV_PRIME_RENDER_OFFLOAD",
                "VK_LOADER_DEVICE_SELECT",
            ];
            // An inherited render preference sends the game elsewhere.
            let redirected = PRIME
                .iter()
                .any(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()));
            (!redirected)
                .then(|| platform::display_gpu_pci_ids(std::path::Path::new("/sys/class/drm")))
                .flatten()
        };
        #[cfg(not(target_os = "linux"))]
        let display = None;
        game_gpu_index(&self.gpus, self.game_gpu_preference.as_deref(), display)
    }

    /// The graphics memory the translation server leaves free on `device`'s
    /// GPU: the game's share when the game may render there, else headroom.
    pub(crate) fn vram_reserve(&self, device: &Device) -> u64 {
        vram_reserve(self.game_gpu(), device.gpu_index)
    }

    pub fn missing_preference(&self) -> Option<&str> {
        self.gpu_preference.as_deref().filter(|id| {
            !matches!(*id, "auto" | "cpu")
                && !self
                    .gpus
                    .iter()
                    .any(|gpu| gpu.matches_identity(id) && gpu.backends().next().is_some())
        })
    }

    pub fn report_missing_preference(&self) {
        if let Some(id) = self.missing_preference() {
            crate::activity::problem(
                None,
                crate::activity::Severity::Warning,
                &format!("The selected translation GPU ({id}) is unavailable."),
                "Using Automatic translation hardware.",
            );
        }
    }

    /// Neutral hardware for the GPU settings captures: an integrated GPU next to a
    /// discrete one, so both device lists have a real choice to show.
    #[cfg(debug_assertions)]
    pub fn preview_devices() -> Self {
        const GIB: u64 = 1 << 30;
        let gpu = |vendor: &str,
                   name: &str,
                   kind,
                   vram,
                   shared: Option<u64>,
                   bus: &str,
                   cuda: Option<&str>| Gpu {
            vendor: vendor.into(),
            name: name.into(),
            vram_bytes: Some(vram * GIB),
            kind,
            shared_vram_bytes: shared.map(|gib| gib * GIB),
            pci_bus: Some(bus.into()),
            vulkan_uuid: None,
            pci_ids: None,
            cuda_uuid: cuda.map(str::to_owned),
            vulkan_index: Some(0),
        };
        let mut gpus = vec![
            gpu(
                "AMD",
                "Radeon Graphics (integrated)",
                DeviceKind::Integrated,
                2,
                Some(14),
                "0000:0c:00.0",
                None,
            ),
            gpu(
                "NVIDIA",
                "NVIDIA GeForce RTX 4070",
                DeviceKind::Discrete,
                12,
                None,
                "0000:01:00.0",
                Some("preview-sample-discrete"),
            ),
        ];
        gpus[1].vulkan_index = Some(1);
        Self {
            ram_bytes: Some(32 * GIB),
            cpu_model: Some("Sample 8-core CPU".into()),
            cpu_cores: Some(8),
            gpus,
            ..Self::default()
        }
    }

    #[cfg(any(test, debug_assertions))]
    pub fn preview(kind: &str) -> Self {
        let (cpu, ram, gpu) = match kind {
            "cpu" => ("Pentium Silver", 8, None),
            "laptop" => ("Ryzen 9 5900HS", 22, Some(("RTX 3070 Mobile", 8))),
            "midrange" => ("Ryzen 5 5600H", 16, Some(("RTX 3060 Mobile", 6))),
            _ => ("Ryzen 9 9950X", 91, Some(("RTX 5080", 16))),
        };
        Self {
            cpu_model: Some(cpu.into()),
            cpu_cores: Some(match kind {
                "cpu" => 4,
                "laptop" => 8,
                "midrange" => 6,
                _ => 16,
            }),
            ram_bytes: Some(ram << 30),
            gpus: gpu
                .into_iter()
                .map(|(name, memory)| Gpu {
                    vendor: "NVIDIA".into(),
                    name: name.into(),
                    vram_bytes: Some(memory << 30),
                    kind: DeviceKind::Discrete,
                    shared_vram_bytes: None,
                    pci_bus: Some("0000:01:00.0".into()),
                    pci_ids: Some((0x10de, 0x2c02)),
                    vulkan_uuid: None,
                    cuda_uuid: Some(format!("preview-{name}")),
                    vulkan_index: None,
                })
                .collect(),
            ..Self::default()
        }
    }

    pub fn select(&self, cpu_only: bool) -> Device {
        let cpu_only = cpu_only || self.gpu_preference.as_deref() == Some("cpu");
        if !cpu_only {
            let candidates = self
                .gpus
                .iter()
                .enumerate()
                .filter(|(_, gpu)| gpu.backends().next().is_some());
            let preferred = self
                .gpu_preference
                .as_deref()
                .and_then(|id| candidates.clone().find(|(_, gpu)| gpu.matches_identity(id)));
            let gpu = preferred.or_else(|| {
                candidates.max_by_key(|(_, gpu)| {
                    (
                        gpu.kind == DeviceKind::Discrete,
                        gpu.usable_vram().unwrap_or(0),
                        gpu.cuda_uuid.is_some(),
                        std::cmp::Reverse(gpu.identity()),
                    )
                })
            });
            if let Some((index, gpu)) = gpu {
                let (backend, selector) = if let Some(uuid) = &gpu.cuda_uuid {
                    (Backend::Cuda, Some(uuid.clone()))
                } else {
                    (
                        Backend::Vulkan,
                        gpu.vulkan_index.map(|index| index.to_string()),
                    )
                };
                return Device {
                    backend,
                    gpu_index: Some(index),
                    id: gpu.identity(),
                    selector,
                    cpu_reason: None,
                };
            }
        }
        Device {
            backend: Backend::Cpu,
            gpu_index: None,
            id: None,
            selector: None,
            cpu_reason: Some(if cpu_only {
                "cpu_only is enabled"
            } else {
                "no usable GPU backend was detected"
            }),
        }
    }

    pub fn report(&self, cpu_only: bool) -> String {
        let mut report = String::new();
        writeln!(report, "RAM: {}", memory(self.ram_bytes)).expect("writing to a String");
        writeln!(
            report,
            "CPU: {}",
            self.cpu_model.as_deref().unwrap_or("unknown")
        )
        .expect("writing to a String");
        writeln!(report, "CPU features: {}", self.cpu_features.join(" "))
            .expect("writing to a String");
        for gpu in &self.gpus {
            let backends = gpu
                .backends()
                .map(|backend| backend.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                report,
                "GPU: {} ({}, {:?}, {} dedicated{}; {})",
                gpu.name,
                gpu.vendor,
                gpu.kind,
                memory(gpu.vram_bytes),
                if gpu.kind == DeviceKind::Integrated {
                    format!(", {} shared", memory(gpu.shared_vram_bytes))
                } else {
                    String::new()
                },
                if backends.is_empty() {
                    "no detected backend"
                } else {
                    &backends
                },
            )
            .expect("writing to a String");
            for (label, value) in [
                ("ID", gpu.identity().as_deref()),
                ("PCI bus", gpu.pci_bus.as_deref()),
                ("CUDA UUID", gpu.cuda_uuid.as_deref()),
                ("Vulkan deviceUUID", gpu.vulkan_uuid.as_deref()),
            ] {
                if let Some(value) = value {
                    writeln!(report, "  {label}: {value}").expect("writing to a String");
                }
            }
        }
        if let Some(id) = self.missing_preference() {
            writeln!(report, "Translation GPU {id} unavailable; using Automatic.")
                .expect("writing to a String");
        }
        for warning in &self.warnings {
            writeln!(report, "{warning}").expect("writing to a String");
        }
        let selected = self.select(cpu_only);
        match selected.gpu_index {
            Some(i) => writeln!(
                report,
                "Selected: {} on {}",
                selected.backend, self.gpus[i].name
            ),
            None => writeln!(
                report,
                "Selected: CPU ({})",
                selected.cpu_reason.expect("CPU selection reason")
            ),
        }
        .expect("writing to a String");
        report
    }
}

fn memory(bytes: Option<u64>) -> String {
    bytes.map_or_else(
        || "unknown".into(),
        |bytes| format!("{:.2} GiB", bytes as f64 / (1u64 << 30) as f64),
    )
}

/// The GPU a game renders on: the chosen one, else the one driving the
/// display, matched by its PCI vendor and device when only one GPU has them.
pub(crate) fn game_gpu_index(
    gpus: &[Gpu],
    choice: Option<&str>,
    display: Option<(u32, u32)>,
) -> Option<usize> {
    if let Some(id) = choice.filter(|id| *id != "auto") {
        return gpus.iter().position(|gpu| gpu.matches_identity(id));
    }
    let display = display?;
    let mut matching = gpus
        .iter()
        .enumerate()
        .filter(|(_, gpu)| gpu.pci_ids == Some(display));
    let (index, _) = matching.next()?;
    matching.next().is_none().then_some(index)
}

/// Only a game known to render on another GPU frees the game's share.
fn vram_reserve(game: Option<usize>, translator: Option<usize>) -> u64 {
    match (game, translator) {
        (Some(game), Some(translator)) if game != translator => {
            crate::harness::SEPARATE_VRAM_RESERVE
        }
        _ => crate::harness::SHARED_VRAM_RESERVE,
    }
}

pub fn translation_preference(cfg: &Settings) -> &str {
    cfg.playing
        .translation_gpu
        .as_deref()
        .unwrap_or(if cfg.playing.cpu_only.unwrap_or(false) {
            "cpu"
        } else {
            "auto"
        })
}

pub fn cpu_only(cfg: &Settings) -> bool {
    translation_preference(cfg) == "cpu"
}

pub(crate) fn uuid_hex(bytes: [u8; 16]) -> String {
    let mut uuid = String::new();
    for byte in bytes {
        write!(uuid, "{byte:02x}").expect("writing to a String");
    }
    uuid
}

pub(crate) fn pci_bus(domain: u32, bus: u32, device: u32, function: u32) -> String {
    format!("{domain:04x}:{bus:02x}:{device:02x}.{function:x}")
}

#[cfg(test)]
mod game_gpu_tests {
    use super::*;
    use crate::harness::{SEPARATE_VRAM_RESERVE, SHARED_VRAM_RESERVE};

    fn gpu(kind: DeviceKind, pci_ids: (u32, u32), bus: &str) -> Gpu {
        Gpu {
            vendor: String::new(),
            name: String::new(),
            vram_bytes: None,
            kind,
            shared_vram_bytes: None,
            pci_bus: Some(bus.into()),
            vulkan_uuid: None,
            pci_ids: Some(pci_ids),
            cuda_uuid: None,
            vulkan_index: None,
        }
    }

    #[test]
    fn the_game_gpu_decides_the_vram_reserve_on_the_translation_gpu() {
        // A laptop: the display runs on the iGPU, translation on the dGPU.
        let gpus = [
            gpu(DeviceKind::Discrete, (0x10de, 0x24dd), "0000:01:00.0"),
            gpu(DeviceKind::Integrated, (0x1002, 0x1638), "0000:05:00.0"),
        ];
        let igpu = Some((0x1002, 0x1638));
        let game = game_gpu_index(&gpus, Some("auto"), igpu);
        assert_eq!(game, Some(1));
        assert_eq!(vram_reserve(game, Some(0)), SEPARATE_VRAM_RESERVE);
        // The game renders on the translation GPU: the reserve stays.
        let game = game_gpu_index(&gpus, Some("auto"), Some((0x10de, 0x24dd)));
        assert_eq!(vram_reserve(game, Some(0)), SHARED_VRAM_RESERVE);
        // A chosen game GPU wins over the display.
        let game = game_gpu_index(&gpus, Some("0000:01:00.0"), igpu);
        assert_eq!(vram_reserve(game, Some(0)), SHARED_VRAM_RESERVE);
        let game = game_gpu_index(&gpus, Some("0000:05:00.0"), None);
        assert_eq!(vram_reserve(game, Some(0)), SEPARATE_VRAM_RESERVE);
        // Unknown: no display reading, or two identical cards.
        assert_eq!(game_gpu_index(&gpus, None, None), None);
        assert_eq!(vram_reserve(None, Some(0)), SHARED_VRAM_RESERVE);
        let twins = [
            gpu(DeviceKind::Discrete, (0x10de, 0x2684), "0000:01:00.0"),
            gpu(DeviceKind::Discrete, (0x10de, 0x2684), "0000:02:00.0"),
        ];
        assert_eq!(game_gpu_index(&twins, None, Some((0x10de, 0x2684))), None);
        // A second discrete card for the game frees the translation card.
        let game = game_gpu_index(&twins, Some("0000:02:00.0"), None);
        assert_eq!(vram_reserve(game, Some(0)), SEPARATE_VRAM_RESERVE);
    }
}
