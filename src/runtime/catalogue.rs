//! Versioned model metadata and request settings shipped with the app.

mod chrf;
mod pairs;

pub use chrf::score as pair_chrf;
pub(super) use pairs::compare_quality;
pub use pairs::{
    recommendation_for_pair, synthetic_reference, test_connection_pair, test_managed_pair,
    LanguagePair, PairEvidence, PairMeasurement, PairRating,
};

use super::download::check_pin;
use super::{Download, DownloadProgress, DownloadStore, Hardware, Server, ServerConfig};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::collections::HashSet;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

// CONTRIBUTING B5. The data test keeps these keys synchronized with the set.
pub const TESTED_LANGUAGES: &[&str] = &[
    "japanese",
    "chinese-simplified",
    "chinese-traditional",
    "korean",
    "english",
    "spanish",
    "portuguese",
    "french",
    "german",
    "russian",
    "vietnamese",
    "indonesian",
    "thai",
];

const MODELS: &str = include_str!("../../catalogue/models.json");
const PROFILES: &str = include_str!("../../catalogue/prompt-profiles.json");
// The fixture model and the benchmark-only prompt profiles live in `bench/`.
// Unit tests merge them in; the app never compiles them.
#[cfg(test)]
const FIXTURE_MODELS: &str = include_str!("../../bench/fixture-models.json");
#[cfg(test)]
const BENCH_PROFILES: &str = include_str!("../../bench/prompt-profiles.json");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Models {
    version: u32,
    models: Vec<CatalogueEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profiles {
    version: u32,
    profiles: Vec<PromptProfile>,
    #[serde(default)]
    improve_judge: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogueEntry {
    pub id: String,
    pub display_name: String,
    pub tier: Tier,
    #[serde(default)]
    pub fixture: bool,
    pub download: PinnedModel,
    pub licence: Licence,
    pub minimum_ram_bytes: u64,
    pub minimum_vram_bytes: u64,
    pub recommended_vram_bytes: u64,
    pub context_length: u32,
    pub prompt_profile: String,
    pub benchmarks: Vec<BenchmarkEvidence>,
    #[serde(default)]
    pub pair_evidence: Vec<PairEvidence>,
    #[serde(default)]
    pub speed: Option<super::speed::Reference>,
    /// Set only for a GGUF the user added; never read from the catalogue.
    #[serde(skip)]
    pub user: Option<super::user_model::UserFile>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Tier {
    AnyDevice,
    High,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedModel {
    pub file_name: String,
    pub url: String,
    pub revision: String,
    pub bytes: u64,
    pub sha256: String,
}

impl PinnedModel {
    pub fn download(&'static self) -> Download {
        Download {
            file_name: &self.file_name,
            url: &self.url,
            bytes: self.bytes,
            sha256: &self.sha256,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Licence {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkEvidence {
    pub source: String,
    pub target: String,
    pub format_pass_rate: f64,
    pub chrf: Option<f64>,
    pub seconds_per_string: f64,
    pub host: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptProfile {
    pub id: String,
    #[serde(default)]
    pub translation_only: bool,
    #[serde(default)]
    endpoint_model_markers: Vec<String>,
    pub system_prompt: String,
    pub sampling: Sampling,
    pub batch_strings: usize,
    pub batch_chars: usize,
    pub context_budget_tokens: u32,
    #[serde(default)]
    pub no_context_shift: bool,
    #[serde(default)]
    pub concurrency: Option<MeasuredConcurrency>,
    /// Shared cap on supplemental context, in rendered characters.
    pub context_budget_chars: usize,
    pub reasoning_used: bool,
    pub reasoning_off: ReasoningOff,
    pub context: ContextBlocks,
    pub output_constraint: OutputConstraint,
    #[serde(default)]
    pub preserve_edge_codes: bool,
    #[serde(default)]
    pub single_output_guard: bool,
    #[serde(default)]
    pub batch_output_multiplier: Option<u64>,
    #[serde(default)]
    pub native_prompt: Option<crate::harness::NativePrompt>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeasuredConcurrency {
    pub kv_mib_per_slot: u64,
    #[serde(default)]
    pub host_ram_mib_per_slot: Option<u64>,
    pub cuda_slots: Vec<usize>,
}

impl MeasuredConcurrency {
    pub(super) fn host_ram_bytes_per_slot(&self) -> Option<u64> {
        self.host_ram_mib_per_slot
            .and_then(|mib| mib.checked_mul(1 << 20))
    }

    fn valid(&self) -> bool {
        (1..=16384).contains(&self.kv_mib_per_slot)
            && (self.host_ram_mib_per_slot.is_none()
                || self
                    .host_ram_bytes_per_slot()
                    .is_some_and(|bytes| bytes > 0))
            && self.cuda_slots.first() == Some(&1)
            && self.cuda_slots.len() > 1
            && self.cuda_slots.windows(2).all(|pair| pair[0] < pair[1])
            && self.cuda_slots.last().is_some_and(|count| *count <= 64)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sampling {
    pub temperature: f64,
    pub top_p: f64,
    pub top_k: u32,
    pub min_p: f64,
    pub repeat_penalty: f64,
    #[serde(default)]
    pub dry: Option<DrySampling>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrySampling {
    pub multiplier: f64,
    pub allowed_length: u32,
    pub penalty_last_n: u32,
}

impl Sampling {
    pub(crate) fn apply_dry(&self, body: &mut serde_json::Value) {
        if let Some(dry) = &self.dry {
            body["dry_multiplier"] = dry.multiplier.into();
            body["dry_allowed_length"] = dry.allowed_length.into();
            body["dry_penalty_last_n"] = dry.penalty_last_n.into();
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ReasoningOff {
    None,
    Template,
    Budget,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextBlocks {
    pub glossary_entries: usize,
    pub game_names: usize,
    pub accepted_translations: usize,
    pub adjacent_chars_per_string: usize,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum OutputConstraint {
    None,
    ExactArray,
}

#[derive(Debug)]
struct Catalogue {
    improve_judge: Option<String>,
    models: Vec<CatalogueEntry>,
    profiles: Vec<PromptProfile>,
}

fn slug(text: &str) -> bool {
    !text.is_empty()
        && text.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn one_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(['\n', '\r'])
}

impl Catalogue {
    fn parse(models: &str, profiles: &str) -> Result<Self> {
        let models: Models = serde_json::from_str(models).context("read model catalogue")?;
        let profiles: Profiles = serde_json::from_str(profiles).context("read prompt profiles")?;
        ensure!(
            models.version == 1,
            "unsupported catalogue version {}",
            models.version
        );
        ensure!(
            profiles.version == 1,
            "unsupported prompt profile version {}",
            profiles.version
        );
        let mut profile_ids = HashSet::new();
        for profile in &profiles.profiles {
            let id = &profile.id;
            ensure!(
                slug(id) && profile_ids.insert(id.as_str()),
                "invalid or duplicate prompt profile id: {id}"
            );
            validate_profile(profile)?;
        }

        let mut model_ids = HashSet::new();
        let mut file_names = HashSet::new();
        for model in &models.models {
            let id = model.id.as_str();
            ensure!(
                slug(id) && model_ids.insert(id) && one_line(&model.display_name),
                "invalid or duplicate model identity: {id}"
            );
            let pin = &model.download;
            check_pin(&pin.file_name, &pin.url, pin.bytes, &pin.sha256)
                .with_context(|| format!("invalid download for {id}"))?;
            let url: ureq::http::Uri = pin
                .url
                .parse()
                .with_context(|| format!("invalid URL for {id}"))?;
            let revision = pin.revision.as_str();
            ensure!(
                url.scheme_str() == Some("https")
                    && url
                        .authority()
                        .is_some_and(|host| !host.as_str().contains('@'))
                    && url.query().is_none()
                    && !pin.url.contains(['#', '\\'])
                    && matches!(revision.len(), 40 | 64)
                    && revision.bytes().all(|b| b.is_ascii_hexdigit())
                    && url.path().split('/').any(|segment| segment == revision)
                    && url.path().rsplit('/').next() == Some(pin.file_name.as_str())
                    && file_names.insert(pin.file_name.as_str()),
                "invalid pinned revision or duplicate model filename for {id}"
            );
            ensure!(
                one_line(&model.licence.id) && one_line(&model.licence.reason),
                "missing licence evidence for {id}"
            );
            ensure!(
                model.minimum_ram_bytes > 0
                    && model.recommended_vram_bytes >= model.minimum_vram_bytes
                    && model.context_length > 0
                    && match model.tier {
                        Tier::AnyDevice => model.minimum_vram_bytes == 0,
                        Tier::High => model.minimum_vram_bytes > 0,
                    },
                "inconsistent tier or memory requirements for {id}"
            );
            let profile = profiles
                .profiles
                .iter()
                .find(|p| p.id == model.prompt_profile)
                .with_context(|| {
                    format!("unknown prompt profile {} for {id}", model.prompt_profile)
                })?;
            ensure!(
                profile.context_budget_tokens <= model.context_length,
                "profile {} exceeds the context length of {id}",
                profile.id
            );
            ensure!(
                model.fixture || profile.output_constraint == OutputConstraint::ExactArray,
                "release model {id} requires an exact-array prompt profile"
            );
            if let Some(speed) = &model.speed {
                speed
                    .validate(model.download.bytes, profile.concurrency.as_ref())
                    .with_context(|| format!("invalid reference speed for {id}"))?;
            }
            let mut pair_keys = HashSet::new();
            for row in &model.pair_evidence {
                ensure!(
                    pair_keys.insert(row.key()?),
                    "duplicate language-pair evidence for {id}"
                );
            }
            let mut evidence = HashSet::new();
            let mut sources = HashSet::new();
            ensure!(
                !model.benchmarks.is_empty(),
                "missing benchmark evidence for {id}"
            );
            for row in &model.benchmarks {
                sources.insert(row.source.as_str());
                ensure!(
                    TESTED_LANGUAGES.contains(&row.source.as_str())
                        && TESTED_LANGUAGES.contains(&row.target.as_str())
                        && row.source != row.target
                        && one_line(&row.host)
                        && evidence.insert((&row.source, &row.target, &row.host))
                        && (0.0..=1.0).contains(&row.format_pass_rate)
                        && row.chrf.is_none_or(|score| (0.0..=100.0).contains(&score))
                        && row.seconds_per_string.is_finite()
                        && row.seconds_per_string > 0.0,
                    "invalid or duplicate benchmark evidence for {id}"
                );
            }
            ensure!(
                model.fixture
                    || TESTED_LANGUAGES
                        .iter()
                        .all(|source| sources.contains(source)),
                "benchmark evidence for {id} is missing part of the tested source-language matrix"
            );
        }
        Ok(Self {
            models: models.models,
            profiles: profiles.profiles,
            improve_judge: profiles.improve_judge,
        })
    }
}

pub(super) fn validate_profile(profile: &PromptProfile) -> Result<()> {
    let id = &profile.id;
    ensure!(
        profile.system_prompt.contains("{src}") && profile.system_prompt.contains("{tgt}"),
        "prompt profile {id} needs source and target template fields"
    );
    if let Some(native) = &profile.native_prompt {
        ensure!(
            native.model_card.starts_with("https://")
                && native.user.contains("{text}")
                && native.constrained_user.as_ref().is_none_or(|prompt| {
                    prompt.contains("{text}") && prompt.contains("{notes}")
                }),
            "native prompt profile {id} needs a model card and valid template fields"
        );
    }
    let sampling = &profile.sampling;
    ensure!(
        !profile.single_output_guard || !profile.reasoning_used,
        "single-line output guard requires a non-reasoning profile for {id}"
    );
    ensure!(
        sampling.temperature.is_finite()
            && sampling.temperature >= 0.0
            && (0.0..=1.0).contains(&sampling.top_p)
            && sampling.top_p > 0.0
            && (0.0..=1.0).contains(&sampling.min_p)
            && sampling.repeat_penalty.is_finite()
            && sampling.repeat_penalty > 0.0
            && sampling.dry.as_ref().is_none_or(|dry| {
                dry.multiplier.is_finite()
                    && dry.multiplier > 0.0
                    && dry.allowed_length > 0
                    && dry.penalty_last_n > dry.allowed_length
                    && dry.penalty_last_n <= profile.context_budget_tokens
            }),
        "invalid sampling settings for {id}"
    );
    ensure!(
        profile.batch_strings > 0 && profile.batch_chars > 0 && profile.context_budget_tokens > 0,
        "invalid batch or context budget for {id}"
    );
    ensure!(
        profile.concurrency.as_ref().is_none_or(|row| row.valid()),
        "invalid measured concurrency for {id}"
    );
    ensure!(
        !profile.reasoning_used || profile.reasoning_off == ReasoningOff::None,
        "profile {id} uses reasoning and requests that it be disabled"
    );
    ensure!(
        profile
            .batch_output_multiplier
            .is_none_or(|multiplier| { multiplier > 0 && !profile.reasoning_used }),
        "invalid batch output multiplier for {id}"
    );
    Ok(())
}

fn catalogue() -> Result<&'static Catalogue> {
    static CATALOGUE: OnceLock<Result<Catalogue, String>> = OnceLock::new();
    CATALOGUE
        .get_or_init(|| {
            #[cfg(not(test))]
            let parsed = Catalogue::parse(MODELS, PROFILES);
            #[cfg(test)]
            let parsed = Catalogue::parse(&tests::fixture_models(), &tests::fixture_profiles());
            parsed.map_err(|error| format!("{error:#}"))
        })
        .as_ref()
        .map_err(|error| anyhow::anyhow!("{error}"))
}

/// Models eligible for the picker. Fixtures are present only for format validation.
pub fn catalogue_models() -> Result<impl Iterator<Item = &'static CatalogueEntry>> {
    Ok(catalogue()?.models.iter().filter(|entry| !entry.fixture))
}

pub(crate) fn improve_judge_prompt() -> Result<&'static str> {
    catalogue()?
        .improve_judge
        .as_deref()
        .context("Improve judge prompt is missing")
}

/// Parse prompt profiles kept outside the shipped catalogue, such as the
/// benchmark's `bench/prompt-profiles.json`, with the catalogue's checks.
pub fn parse_prompt_profiles(json: &str) -> Result<Vec<PromptProfile>> {
    let profiles: Profiles = serde_json::from_str(json).context("parse prompt profiles")?;
    ensure!(
        profiles.version == 1,
        "unsupported prompt profile version {}",
        profiles.version
    );
    let mut ids = HashSet::new();
    for profile in &profiles.profiles {
        ensure!(
            slug(&profile.id) && ids.insert(profile.id.as_str()),
            "invalid or duplicate prompt profile id: {}",
            profile.id
        );
        validate_profile(profile)?;
    }
    Ok(profiles.profiles)
}

pub fn prompt_profile(id: &str) -> Result<&'static PromptProfile> {
    if let Some(profile) = generic_profiles().iter().find(|profile| profile.id == id) {
        return Ok(profile);
    }
    catalogue()?
        .profiles
        .iter()
        .find(|profile| profile.id == id)
        .with_context(|| format!("unknown prompt profile: {id}"))
}

/// Generic prompt profiles for a user's GGUF that RPGMrt has not tested. One
/// variant per thinking switch the chat template exposes; everything else is
/// shared. Each choice follows what tuning on real Japanese → English lines
/// showed:
/// - JSON-string answers (`exact-array`) carry line breaks. Most real
///   Japanese dialogue is multi-line and one-line answers rejected 119 lines.
/// - No per-line "t"/"c" neighbour context (`adjacent_chars_per_string: 0`).
///   Neighbour objects under an exact-count schema let wrong-row
///   answers pass silently. Glossary and names stay in their own labelled
///   blocks in the system prompt, and accepted translations are left out
///   because examples hurt.
/// - The schema stays: lesson 6 found models that drift out of format without
///   it. With no neighbour objects it no longer hides row shifts, and an HTTP
///   400 demotes it for the job as for any profile.
/// - The minimal English prompt already shipped for the small catalogue models
///   (lessons 4 and 7), with the numbered `§N§` markers (lesson 8).
/// - Thinking off (lesson 7: no gain, double the run time).
/// - A moderate batch with the existing output caps and recovery ladder, one
///   server slot (CONTRIBUTING E5: no unmeasured parallel setting).
pub const GENERIC_PROFILE: &str = "generic-untested";

pub(super) fn generic_profile_id(switch: super::gguf::ThinkingSwitch) -> &'static str {
    generic_profiles()[match switch {
        super::gguf::ThinkingSwitch::None => 0,
        super::gguf::ThinkingSwitch::Template => 1,
        super::gguf::ThinkingSwitch::Tags => 2,
    }]
    .id
    .as_str()
}

fn generic_profiles() -> &'static [PromptProfile; 3] {
    static PROFILES: OnceLock<[PromptProfile; 3]> = OnceLock::new();
    PROFILES.get_or_init(|| {
        let profile = |id: &str, reasoning_off| PromptProfile {
            id: id.to_owned(),
            translation_only: true,
            endpoint_model_markers: Vec::new(),
            system_prompt: "Translate game text from {src} into {tgt}. Return a JSON array with one string per input in order. Copy numbered markers such as §1§ exactly. Keep the order of state markers and preserve paired formatting around the matching text. Follow supplied terminology.".into(),
            sampling: Sampling {
                temperature: 0.3,
                top_p: 0.95,
                top_k: 40,
                min_p: 0.05,
                repeat_penalty: 1.0,
                dry: None,
            },
            batch_strings: 8,
            batch_chars: 1200,
            context_budget_tokens: 4096,
            no_context_shift: false,
            concurrency: None,
            context_budget_chars: 900,
            reasoning_used: false,
            reasoning_off,
            context: ContextBlocks {
                glossary_entries: 24,
                game_names: 24,
                accepted_translations: 0,
                adjacent_chars_per_string: 0,
            },
            output_constraint: OutputConstraint::ExactArray,
            preserve_edge_codes: true,
            single_output_guard: true,
            batch_output_multiplier: Some(4),
            native_prompt: None,
        };
        [
            profile(GENERIC_PROFILE, ReasoningOff::None),
            profile("generic-untested-template", ReasoningOff::Template),
            profile("generic-untested-budget", ReasoningOff::Budget),
        ]
    })
}

/// Recognize catalogue translation-only families served by an external host,
/// including IDs with a namespace, quantization suffix, or alternate separators.
pub(crate) fn endpoint_translation_only(model: &str) -> Result<bool> {
    let normalized = |value: &str| {
        value
            .bytes()
            .filter(u8::is_ascii_alphanumeric)
            .map(|byte| byte.to_ascii_lowercase() as char)
            .collect::<String>()
    };
    let name = normalized(model);
    Ok(catalogue()?.profiles.iter().any(|profile| {
        profile.translation_only
            && profile.endpoint_model_markers.iter().any(|marker| {
                let marker = normalized(marker);
                !marker.is_empty() && name.contains(&marker)
            })
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Recommended,
    TightGpu,
    WillBeSlow,
    WontFit,
}

impl std::fmt::Display for Fit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Recommended => "fits",
            Self::TightGpu => "uses most of GPU memory",
            Self::WillBeSlow => "will be slow",
            Self::WontFit => "won't fit",
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct HardwareMatch {
    pub fit: Fit,
    pub reason: String,
}

impl CatalogueEntry {
    pub fn match_hardware(&self, hardware: &Hardware, cpu_only: bool) -> HardwareMatch {
        let (fit, _, reason) = self.placement(hardware, cpu_only);
        HardwareMatch { fit, reason }
    }

    pub fn device_label(&self, hardware: &Hardware, cpu_only: bool) -> String {
        let (_, device, _) = self.placement(hardware, cpu_only);
        device.label(hardware)
    }

    pub(super) fn placement(
        &self,
        hardware: &Hardware,
        cpu_only: bool,
    ) -> (Fit, super::Device, String) {
        const GIB: u64 = 1 << 30;
        let device = hardware.select(cpu_only);
        let memory = |bytes| format!("{:.1} GiB", bytes as f64 / GIB as f64);
        if let Some(gpu) = device.gpu_index.map(|index| &hardware.gpus[index]) {
            let minimum = if self.minimum_vram_bytes == 0 {
                self.recommended_vram_bytes
            } else {
                self.minimum_vram_bytes
            };
            if let Some(bytes) = gpu.usable_vram().filter(|&bytes| bytes >= minimum) {
                let tight =
                    bytes < self.recommended_vram_bytes || bytes.saturating_sub(minimum) < 4 * GIB;
                let reason = if tight {
                    format!(
                        "Uses most of your GPU memory. {} has {}; this model needs about {}. Close other GPU-heavy apps while translating.",
                        gpu.name, memory(bytes), memory(minimum)
                    )
                } else {
                    format!("{} has enough GPU memory", gpu.name)
                };
                return (
                    if tight {
                        Fit::TightGpu
                    } else {
                        Fit::Recommended
                    },
                    device,
                    reason,
                );
            }
        }

        let mut cpu = hardware.select(true);
        cpu.cpu_reason = device.cpu_reason.or(Some(
            "the selected GPU did not meet the model's memory requirements",
        ));
        let gpu_reason = match device.gpu_index.map(|index| &hardware.gpus[index]) {
            Some(gpu) if gpu.usable_vram().is_none() => {
                format!("{} VRAM could not be verified", gpu.name)
            }
            Some(gpu) => format!("Insufficient GPU memory on {}", gpu.name),
            None => device.cpu_reason.unwrap_or("No GPU selected").to_owned(),
        };
        match hardware.ram_bytes {
            Some(ram) if ram < self.minimum_ram_bytes => (
                Fit::WontFit,
                cpu,
                format!(
                    "{gpu_reason}. Needs {} of RAM on CPU; this PC has {}.",
                    memory(self.minimum_ram_bytes),
                    memory(ram)
                ),
            ),
            None => (
                Fit::WillBeSlow,
                cpu,
                format!("{gpu_reason}. RAM could not be verified. Translation will run on CPU."),
            ),
            Some(_) => (
                Fit::WillBeSlow,
                cpu,
                format!("{gpu_reason}. Translation will run on CPU and take longer."),
            ),
        }
    }
}

/// Owns a verified catalogue model's supervisor and the settings used to run it.
fn server_slots(
    profile: &PromptProfile,
    hardware: &Hardware,
    device: &super::Device,
) -> (u16, Option<super::server::SlotSizing>) {
    // Fixed counts let developer builds measure candidates without adding an
    // unmeasured setting to the release catalogue.
    #[cfg(debug_assertions)]
    if let Some(width) = std::env::var("RPGMRT_BENCH_FIXED_SLOTS")
        .ok()
        .and_then(|width| width.parse::<u16>().ok())
        .filter(|width| (1..=64).contains(width))
    {
        return (width, None);
    }
    let measured = profile.concurrency.as_ref().map(|row| {
        (
            row.kv_mib_per_slot,
            row.host_ram_bytes_per_slot(),
            row.cuda_slots.clone(),
        )
    });
    #[cfg(debug_assertions)]
    let measured = std::env::var("RPGMRT_BENCH_PROBE_SLOTS")
        .ok()
        .and_then(|width| width.parse::<usize>().ok())
        .filter(|width| (2..=64).contains(width))
        .map(|width| (192, None, vec![1, width]))
        .or(measured);
    #[cfg(debug_assertions)]
    let simulated_vram = std::env::var("RPGMRT_BENCH_VRAM_MIB")
        .ok()
        .and_then(|mib| mib.parse::<u64>().ok())
        .and_then(|mib| mib.checked_mul(1 << 20));
    #[cfg(not(debug_assertions))]
    let simulated_vram = None;
    let Some((kv_mib, host_ram_bytes_per_slot, widths)) = measured else {
        return (1, None);
    };
    if device.backend != super::Backend::Cuda {
        return (1, None);
    }
    let total_vram = device
        .gpu_index
        .and_then(|index| hardware.gpus.get(index))
        .and_then(|gpu| gpu.vram_bytes);
    (
        1,
        Some(super::server::SlotSizing {
            ram_bytes: hardware.ram_bytes,
            kv_bytes: kv_mib << 20,
            host_ram_bytes_per_slot,
            widths,
            cuda_uuid: device.selector.clone(),
            vram_cap: simulated_vram
                .zip(total_vram)
                .map(|(cap, total)| total.saturating_sub(cap)),
        }),
    )
}

pub struct ManagedModel {
    entry: &'static CatalogueEntry,
    profile: &'static PromptProfile,
    server: Server,
    device: crate::activity::TranslatorDevice,
}

impl ManagedModel {
    pub(crate) fn capacity(&self) -> std::sync::Arc<super::ManagedCapacity> {
        self.server.capacity.clone()
    }

    pub fn start(
        app_dir: &Path,
        entry: &'static CatalogueEntry,
        hardware: &Hardware,
        cpu_only: bool,
        mut progress: impl FnMut(DownloadProgress) -> ControlFlow<()>,
    ) -> Result<Self> {
        ensure!(
            entry.user.is_some() || catalogue_models()?.any(|model| std::ptr::eq(model, entry)),
            "only release catalogue entries and added model files can start managed models"
        );
        let (fit, selected, reason) = entry.placement(hardware, cpu_only);
        let profile = prompt_profile(&entry.prompt_profile)?;
        let model = match &entry.user {
            Some(user) => {
                ensure!(
                    fit != Fit::WontFit,
                    "Can't run {} on this PC. {reason}",
                    entry.display_name
                );
                user.verify()?;
                None
            }
            None => Some(DownloadStore::new(app_dir).download_model(
                entry,
                hardware,
                cpu_only,
                &mut progress,
            )?),
        };
        let device = match selected.gpu_index {
            Some(index) => crate::activity::TranslatorDevice::Gpu {
                name: hardware.gpus[index].name.clone(),
                backend: selected.backend.to_string(),
                id: hardware.gpus[index].identity(),
            },
            None => crate::activity::TranslatorDevice::Cpu,
        };
        let (parallel, sizing) = server_slots(profile, hardware, &selected);
        let config = ServerConfig {
            context: profile.context_budget_tokens,
            no_context_shift: profile.no_context_shift,
            parallel,
            ..ServerConfig::default()
        };
        let server = match (model, &entry.user) {
            (Some(model), _) => {
                Server::start_sized(app_dir, model, selected, config, sizing, progress)?
            }
            (None, Some(user)) => {
                Server::start_user_sized(app_dir, &user.path, selected, config, sizing, progress)?
            }
            (None, None) => unreachable!("catalogue models are downloaded above"),
        };
        Ok(Self {
            entry,
            profile,
            server,
            device,
        })
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn start_fixture(
        home: &Path,
        entry: &'static CatalogueEntry,
        executable: &Path,
    ) -> Result<Self> {
        let profile = prompt_profile(&entry.prompt_profile)?;
        let model = home.join("synthetic.gguf");
        std::fs::write(&model, b"synthetic test model")?;
        let server = Server::start_fixture(
            home,
            executable.to_owned(),
            model,
            ServerConfig {
                context: profile.context_budget_tokens,
                no_context_shift: profile.no_context_shift,
                startup_timeout: Duration::from_secs(2),
                max_restarts: 0,
                ..ServerConfig::default()
            },
        )?;
        Ok(Self {
            entry,
            profile,
            server,
            device: crate::activity::TranslatorDevice::Cpu,
        })
    }

    pub fn model_name(&self) -> &str {
        // llama-server uses the model filename as its default API model ID.
        &self.entry.download.file_name
    }

    pub fn activity_identity(&self) -> (&str, &str, crate::activity::TranslatorDevice) {
        (
            &self.entry.display_name,
            self.model_name(),
            self.device.clone(),
        )
    }

    pub fn profile(&self) -> &'static PromptProfile {
        self.profile
    }

    pub(super) fn shutdown(&self) -> Result<()> {
        self.server.shutdown()
    }

    pub fn endpoint(&self, timeout: Duration) -> Result<String> {
        self.server.endpoint(timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped catalogue with the fixture entries first, as unit tests see it.
    fn with_fixtures(fixtures: &str, shipped: &str, key: &str) -> String {
        let mut merged: serde_json::Value = serde_json::from_str(shipped).unwrap();
        let mut rows: Vec<serde_json::Value> = serde_json::from_str::<serde_json::Value>(fixtures)
            .unwrap()[key]
            .as_array()
            .unwrap()
            .clone();
        rows.extend(merged[key].as_array().unwrap().iter().cloned());
        merged[key] = serde_json::Value::Array(rows);
        serde_json::to_string_pretty(&merged).unwrap()
    }

    pub(super) fn fixture_models() -> String {
        with_fixtures(FIXTURE_MODELS, MODELS, "models")
    }

    pub(super) fn fixture_profiles() -> String {
        with_fixtures(BENCH_PROFILES, PROFILES, "profiles")
    }

    #[test]
    fn shipped_catalogue_has_only_release_models_and_their_profiles() {
        let shipped = Catalogue::parse(MODELS, PROFILES).unwrap();
        assert!(shipped.models.iter().all(|entry| !entry.fixture));
        let used: HashSet<_> = shipped
            .models
            .iter()
            .map(|entry| entry.prompt_profile.as_str())
            .collect();
        let listed: HashSet<_> = shipped.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(used, listed);
        let bench = parse_prompt_profiles(BENCH_PROFILES).unwrap();
        assert!(bench.iter().all(|p| !listed.contains(p.id.as_str())));
    }
    use crate::runtime::{DeviceKind, Gpu};

    #[test]
    fn measured_concurrency_accepts_optional_host_ram_per_extra_slot() {
        let mut value = serde_json::json!({"kv_mib_per_slot": 192, "cuda_slots": [1, 2, 4]});
        let original: MeasuredConcurrency = serde_json::from_value(value.clone()).unwrap();
        assert!(original.valid());
        assert_eq!(original.host_ram_bytes_per_slot(), None);

        value["host_ram_mib_per_slot"] = serde_json::json!(108);
        let measured: MeasuredConcurrency = serde_json::from_value(value.clone()).unwrap();
        assert!(measured.valid());
        assert_eq!(measured.host_ram_bytes_per_slot(), Some(108 << 20));

        for invalid in [0, u64::MAX] {
            value["host_ram_mib_per_slot"] = serde_json::json!(invalid);
            let measured: MeasuredConcurrency = serde_json::from_value(value.clone()).unwrap();
            assert!(!measured.valid());
        }
    }

    #[test]
    fn embedded_data_is_valid_and_fixture_stays_out_of_release_picker() {
        let data = catalogue().unwrap();
        let fixtures: Vec<_> = data.models.iter().filter(|entry| entry.fixture).collect();
        assert_eq!(fixtures.len(), 1);
        let fixture = fixtures[0];
        assert_eq!(fixture.id, "fixture-model");
        assert!(catalogue_models().unwrap().all(|entry| !entry.fixture));
        assert_eq!(
            prompt_profile(&fixture.prompt_profile)
                .unwrap()
                .output_constraint,
            OutputConstraint::ExactArray
        );
        assert!(prompt_profile("nonexistent-profile").is_err());
    }

    #[test]
    fn catalogue_rejects_incomplete_pins_invalid_evidence_and_inconsistent_tiers() {
        for (from, to, reason) in [
            (
                "\"version\": 1",
                "\"version\": 2",
                "unsupported catalogue version",
            ),
            ("0123456789abcdef", "z123456789abcdef", "invalid download"),
            (
                "\"revision\": \"0123456789012345678901234567890123456789\"",
                "\"revision\": \"abcdef0\"",
                "invalid pinned revision",
            ),
            (
                "\"prompt_profile\": \"fixture-schema\"",
                "\"prompt_profile\": \"missing-profile\"",
                "unknown prompt profile",
            ),
            ("any-device", "high", "inconsistent tier"),
            (
                "\"format_pass_rate\": 1.0",
                "\"format_pass_rate\": 1.1",
                "invalid or duplicate benchmark evidence",
            ),
            (
                "\"context_length\": 4096",
                "\"context_length\": 2048",
                "exceeds the context length",
            ),
        ] {
            let models = fixture_models();
            let invalid = models.replacen(from, to, 1);
            assert_ne!(invalid, models);
            let result = Catalogue::parse(&invalid, &fixture_profiles());
            assert!(
                matches!(result, Err(error) if format!("{error:#}").contains(reason)),
                "{from}"
            );
        }
        let profiles = fixture_profiles().replace("\"batch_strings\": 2", "\"batch_strings\": 0");
        assert!(matches!(
            Catalogue::parse(&fixture_models(), &profiles),
            Err(error) if error.to_string().contains("invalid batch or context budget")
        ));
    }

    #[test]
    fn every_release_model_has_evidence_for_every_tested_direction() {
        let count = TESTED_LANGUAGES.len();
        for entry in catalogue_models().unwrap() {
            // Parsing already requires distinct, canonical, tested language pairs.
            assert_eq!(
                entry.pair_evidence.len(),
                count * (count - 1),
                "{}",
                entry.id
            );
        }
    }

    #[test]
    fn pair_evidence_rejects_duplicate_directions_and_inconsistent_counts() {
        let mut models: serde_json::Value = serde_json::from_str(&fixture_models()).unwrap();
        let row = serde_json::json!({
            "host": "Synthetic GPU",
            "source": "japanese",
            "target": "english",
            "synthetic": {
                "strings": 30,
                "accepted": 28,
                "complete": 26,
                "code_checks": 30,
                "code_failures": 2,
                "chrf": 40.5,
                "lines_per_minute": 60.0
            }
        });
        models["models"][0]["pair_evidence"] = serde_json::json!([row]);
        assert!(Catalogue::parse(&models.to_string(), &fixture_profiles()).is_ok());
        models["models"][0]["pair_evidence"][0]["synthetic"]["complete"] = 29.into();
        assert!(Catalogue::parse(&models.to_string(), &fixture_profiles()).is_err());
        models["models"][0]["pair_evidence"] = serde_json::json!([row, row]);
        assert!(matches!(
            Catalogue::parse(&models.to_string(), &fixture_profiles()),
            Err(error) if error.to_string().contains("duplicate language-pair evidence")
        ));
    }

    #[test]
    fn only_benchmark_profiles_may_disable_the_managed_constraint() {
        let models = fixture_models().replace("\"fixture\": true", "\"fixture\": false");
        let mut profiles: serde_json::Value = serde_json::from_str(&fixture_profiles()).unwrap();
        let fixture = profiles["profiles"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|profile| profile["id"] == "fixture-schema")
            .unwrap();
        fixture["output_constraint"] = serde_json::json!("none");
        let profiles = profiles.to_string();
        assert!(Catalogue::parse(&fixture_models(), &profiles).is_ok());
        assert!(matches!(
            Catalogue::parse(&models, &profiles),
            Err(error) if error.to_string().contains("requires an exact-array prompt profile")
        ));
    }

    #[test]
    fn hardware_match_accounts_for_selected_backend_and_unknown_memory() {
        let entry = catalogue()
            .unwrap()
            .models
            .iter()
            .find(|entry| entry.fixture)
            .unwrap();
        let gpu_name = String::from("Fixture GPU");
        let gpu = Gpu {
            vendor: "Fixture".into(),
            name: gpu_name.clone(),
            kind: DeviceKind::Integrated,
            vram_bytes: Some(entry.recommended_vram_bytes),
            shared_vram_bytes: None,
            pci_bus: None,
            pci_ids: None,
            vulkan_uuid: None,
            cuda_uuid: None,
            vulkan_index: Some(0),
        };
        let mut hardware = Hardware {
            ram_bytes: Some(entry.minimum_ram_bytes),
            gpus: vec![gpu],
            ..Hardware::default()
        };
        let recommended = entry.match_hardware(&hardware, false);
        assert_eq!(recommended.fit, Fit::TightGpu);
        assert!(recommended.reason.contains(&gpu_name));

        let cpu = entry.match_hardware(&hardware, true);
        assert_eq!(cpu.fit, Fit::WillBeSlow);
        assert!(cpu.reason.contains("cpu_only"));
        hardware.gpus[0].vram_bytes = Some(entry.recommended_vram_bytes - 1);
        assert_eq!(entry.match_hardware(&hardware, false).fit, Fit::WillBeSlow);
        hardware.gpus[0].vram_bytes = None;
        assert!(entry
            .match_hardware(&hardware, false)
            .reason
            .contains("VRAM could not be verified"));
        hardware.ram_bytes = None;
        assert!(entry
            .match_hardware(&hardware, false)
            .reason
            .contains("RAM could not be verified"));
        hardware.ram_bytes = Some(entry.minimum_ram_bytes - 1);
        assert_eq!(entry.match_hardware(&hardware, false).fit, Fit::WontFit);

        let high = CatalogueEntry {
            tier: Tier::High,
            minimum_vram_bytes: entry.recommended_vram_bytes,
            ..Catalogue::parse(&fixture_models(), &fixture_profiles())
                .unwrap()
                .models
                .remove(0)
        };
        hardware.ram_bytes = Some(high.minimum_ram_bytes);
        hardware.gpus[0].vram_bytes = Some(high.minimum_vram_bytes - 1);
        assert_eq!(high.match_hardware(&hardware, false).fit, Fit::WillBeSlow);
        assert_eq!(high.match_hardware(&hardware, true).fit, Fit::WillBeSlow);
        hardware.ram_bytes = Some(high.minimum_ram_bytes - 1);
        assert_eq!(high.match_hardware(&hardware, false).fit, Fit::WontFit);
        hardware.gpus[0].vram_bytes = Some(high.minimum_vram_bytes);
        assert_eq!(high.match_hardware(&hardware, false).fit, Fit::TightGpu);
    }

    #[test]
    fn qwen_profile_uses_the_measured_cap_and_cuda_width() {
        let profile = prompt_profile("qwen3-8-27b").unwrap();
        assert_eq!((profile.batch_strings, profile.batch_chars), (16, 3200));
        assert_eq!(profile.batch_output_multiplier, Some(4));
        let sizing = profile.concurrency.as_ref().unwrap();
        assert_eq!(sizing.cuda_slots, [1, 4]);
        assert_eq!(sizing.kv_mib_per_slot, 416);
        assert!(profile.no_context_shift);
    }
}
