use super::platform;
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
    pub(crate) cuda_uuid: Option<String>,
    pub(crate) vulkan_index: Option<usize>,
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

    pub(crate) fn choice_label(&self) -> String {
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

    pub(crate) fn label(&self, hardware: &Hardware) -> String {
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
    pub(crate) gpu_preference: Option<String>,
}

impl Hardware {
    pub fn detect() -> Self {
        platform::detect_hardware()
    }

    pub fn with_preference(mut self, cfg: &serde_json::Map<String, serde_json::Value>) -> Self {
        self.gpu_preference = Some(translation_preference(cfg).to_owned());
        self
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

    #[cfg(any(test, debug_assertions))]
    pub(crate) fn preview(kind: &str) -> Self {
        let (cpu, ram, gpu) = match kind {
            "cpu" => ("Pentium Silver", 8, None),
            "laptop" => ("Ryzen 9 5900HS", 22, Some(("RTX 3070 Mobile", 8))),
            _ => ("Ryzen 9 9950X", 91, Some(("RTX 5080", 16))),
        };
        Self {
            cpu_model: Some(cpu.into()),
            cpu_cores: Some(match kind {
                "cpu" => 4,
                "laptop" => 8,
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

pub(crate) fn translation_preference(cfg: &serde_json::Map<String, serde_json::Value>) -> &str {
    crate::config::get_str(
        cfg,
        "translation_gpu",
        if crate::config::get_bool(cfg, "cpu_only", false) {
            "cpu"
        } else {
            "auto"
        },
    )
}

pub fn cpu_only(cfg: &serde_json::Map<String, serde_json::Value>) -> bool {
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
