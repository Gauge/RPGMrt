//! The system check: what RPGMrt needs from this PC, in plain words.
//!
//! `platform::requirements::gather` collects the facts (cheap lookups, run at
//! startup and on demand). `evaluate` turns them into checklist items, each
//! `ok`, `missing` or `unknown`, with what it affects and the install-guide
//! section that fixes it. The first-run popup shows the items that need
//! attention once per set (`popup_items`, `remember_dismissed`).

use crate::config::Settings;
use serde_json::Value;
use std::path::Path;

/// The install guide, shipped inside the binary so its links work offline.
pub const INSTALL_GUIDE: &str = include_str!("../docs/install-guide.md");

/// The plain reason a Windows build can't be played or diagnosed.
pub const NO_PROTON: &str = "Proton isn't installed. Install Steam with Proton, or GE-Proton, \
                             to play Windows games. Translate still works.";
pub const NO_GAMESCOPE: &str = "Gamescope isn't installed";
pub const GAMESCOPE_FALLBACK: &str = "Started without Gamescope. Gamescope is turned on in \
                                      Settings but isn't installed, so the game opened in a \
                                      normal window.";

/// The prompt when Self Host can't place the Visual C++ runtime beside
/// llama-server and Windows doesn't have it either (no internet, a failed
/// download or checksum). The same words head the System check item.
pub const VC_REDIST_NEEDED: &str =
    "The model server needs the Microsoft Visual C++ Redistributable (x64).";
/// How to install it without internet on this PC.
pub const VC_REDIST_OFFLINE: &str = "No internet on this PC? Download vc_redist.x64.exe on \
                                     another PC, copy it here and run it. Installing it needs \
                                     administrator approval.";
/// Microsoft's permalink for the latest supported x64 v14 redistributable,
/// as listed on learn.microsoft.com "Latest supported Visual C++
/// Redistributable downloads" (read 2026-11-26).
pub const VC_REDIST_URL: &str = "https://aka.ms/vc14/vc_redist.x64.exe";

static VC_PROMPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ask the window to show the Visual C++ prompt (`take_vc_prompt`).
pub(crate) fn request_vc_prompt() {
    VC_PROMPT.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the Visual C++ prompt was requested since the last call.
pub fn take_vc_prompt() -> bool {
    VC_PROMPT.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Whether the popup may appear at all (Don't show again clears it).
pub const POPUP_KEY: &str = "system_check_popup";
/// The item set the user last dismissed, so the same set never repeats.
pub const SEEN_KEY: &str = "system_check_seen";

/// Below this the data folder gets a warning: one model download or one
/// working copy of a large game can need several GB.
pub const LOW_DISK_BYTES: u64 = 5 << 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe<T> {
    Found(T),
    Missing,
    Unknown(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    X11,
    Xwayland,
    WaylandOnly,
    None,
}

/// What the platform layer found. `None` means "not checked on this OS".
#[derive(Clone, Debug)]
pub struct Facts {
    pub protons: Option<Vec<String>>,
    pub gamescope: Option<bool>,
    pub bubblewrap: Option<Probe<(u64, u64)>>,
    pub display: Option<Display>,
    pub vc_runtime: Option<Probe<()>>,
    /// Detected GPUs and whether each has a usable CUDA or Vulkan driver,
    /// filled in once hardware detection finishes (Windows only).
    pub gpu_backends: Option<Vec<(String, Option<String>)>>,
    pub free_space: Result<u64, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Missing,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemId {
    Proton,
    Gamescope,
    Bubblewrap,
    Display,
    VcRuntime,
    GpuDriver,
    DiskSpace,
}

impl ItemId {
    pub fn key(self) -> &'static str {
        match self {
            Self::Proton => "proton",
            Self::Gamescope => "gamescope",
            Self::Bubblewrap => "bubblewrap",
            Self::Display => "display",
            Self::VcRuntime => "vc_runtime",
            Self::GpuDriver => "gpu_driver",
            Self::DiskSpace => "disk_space",
        }
    }

    /// The install-guide section (`## <heading>` slug) that fixes this item.
    pub fn guide(self) -> &'static str {
        match self {
            Self::Proton => "proton",
            Self::Gamescope => "gamescope",
            Self::Bubblewrap => "bubblewrap",
            Self::Display => "display",
            Self::VcRuntime => "visual-c-runtime",
            Self::GpuDriver => "gpu-drivers",
            Self::DiskSpace => "disk-space",
        }
    }

    /// The link text in the popup and checklist.
    pub fn guide_label(self) -> &'static str {
        match self {
            Self::Proton => "How to install Proton",
            Self::Gamescope => "How to install Gamescope",
            Self::Bubblewrap => "How to install Bubblewrap",
            Self::Display => "How to get a display for diagnostics",
            Self::VcRuntime => "How to install the Visual C++ runtime",
            Self::GpuDriver => "How to update GPU drivers",
            Self::DiskSpace => "How to free space",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: ItemId,
    pub status: Status,
    /// One short line: what was found ("Proton isn't installed", "Bubblewrap 0.11").
    pub title: String,
    /// One line on what this affects.
    pub affects: String,
    /// Whether this item, when not ok, is reason enough to show the popup.
    /// Optional items (gamescope, GPU driver) only ride along.
    pub blocking: bool,
}

impl Item {
    fn new(
        id: ItemId,
        status: Status,
        title: impl Into<String>,
        affects: impl Into<String>,
    ) -> Self {
        Self {
            id,
            status,
            title: title.into(),
            affects: affects.into(),
            blocking: true,
        }
    }

    fn optional(mut self) -> Self {
        self.blocking = false;
        self
    }

    pub fn needs_attention(&self) -> bool {
        self.status != Status::Ok
    }
}

/// Run the cheap system check for this PC. GPU driver status is reported
/// on Windows once `hardware` detection has finished.
pub fn check(data_dir: &Path, hardware: Option<&crate::runtime::Hardware>) -> Vec<Item> {
    let mut facts = crate::platform::requirements::gather(data_dir);
    if cfg!(target_os = "windows") {
        facts.gpu_backends = hardware.map(gpu_backends);
    }
    evaluate(&facts)
}

/// Each detected GPU with its CUDA or Vulkan backend, if a driver offers one.
pub fn gpu_backends(hardware: &crate::runtime::Hardware) -> Vec<(String, Option<String>)> {
    hardware
        .gpus
        .iter()
        .map(|gpu| {
            let backend = gpu
                .backends()
                .find(|backend| *backend != crate::runtime::Backend::Cpu);
            (gpu.name.clone(), backend.map(|backend| backend.to_string()))
        })
        .collect()
}

/// Where `rpgmrt system-check` points for the install guide: the copy the
/// release ZIP and tarball ship beside the program, or the repository's
/// `docs/install-guide.md` in a development build.
pub fn guide_location() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("install-guide.md")))
        .filter(|guide| guide.is_file())
        .map_or_else(
            || "docs/install-guide.md".to_owned(),
            |guide| crate::platform::shown_path(&guide),
        )
}

/// The checklist as text, for `rpgmrt system-check`. `guide` is the install
/// guide as the reader can open it (`guide_location`).
pub fn report(items: &[Item], guide: &str) -> String {
    let mut text = String::new();
    for item in items {
        let mark = match item.status {
            Status::Ok => "ok",
            Status::Missing => "missing",
            Status::Unknown => "unknown",
        };
        text.push_str(&format!("[{mark}] {}: {}\n", item.title, item.affects));
        if item.needs_attention() {
            text.push_str(&format!(
                "          Install guide: {guide}#{}\n",
                item.id.guide()
            ));
        }
    }
    text
}

/// Valve's own builds are named "Proton …"; GE-Proton and other custom
/// builds are not, and do not write into their install.
fn is_valve(name: &str) -> bool {
    name.starts_with("Proton")
}

pub fn evaluate(facts: &Facts) -> Vec<Item> {
    let mut items = Vec::new();
    if let Some(protons) = &facts.protons {
        items.push(match protons.first() {
            Some(newest) => Item::new(
                ItemId::Proton,
                Status::Ok,
                newest.clone(),
                "Plays Windows games.",
            ),
            None => Item::new(
                ItemId::Proton,
                Status::Missing,
                "Proton isn't installed",
                "Windows games can't be played or run through diagnostics. Translate still works.",
            ),
        });
    }
    if let Some(gamescope) = facts.gamescope {
        items.push(
            if gamescope {
                Item::new(
                    ItemId::Gamescope,
                    Status::Ok,
                    "Gamescope",
                    "Runs games inside Gamescope when it's on, and diagnostics without a window.",
                )
            } else {
                Item::new(
                    ItemId::Gamescope,
                    Status::Missing,
                    NO_GAMESCOPE,
                    "Optional. Needed only if you turn on Gamescope, and for diagnostics that \
                     run without a window.",
                )
            }
            .optional(),
        );
    }
    if let Some(bubblewrap) = &facts.bubblewrap {
        items.push(match bubblewrap {
            Probe::Found(version) if *version >= (0, 9) => Item::new(
                ItemId::Bubblewrap,
                Status::Ok,
                format!("Bubblewrap {}.{}", version.0, version.1),
                "Run Diagnostics protects your files from writes by the game.",
            ),
            Probe::Found(version) => {
                // Older Bubblewrap only fails with Valve's Proton, which
                // writes into its own install; GE-Proton still runs.
                let protons = facts.protons.as_deref().unwrap_or_default();
                let blocked = !protons.is_empty() && protons.iter().all(|name| is_valve(name));
                let item = Item::new(
                    ItemId::Bubblewrap,
                    Status::Missing,
                    format!("Bubblewrap {}.{} is older than 0.9", version.0, version.1),
                    "Diagnostics can't run Valve's Proton builds. GE-Proton still works.",
                );
                if blocked {
                    item
                } else {
                    item.optional()
                }
            }
            Probe::Missing => Item::new(
                ItemId::Bubblewrap,
                Status::Missing,
                "Bubblewrap isn't installed",
                "Run Diagnostics is unavailable: it needs Bubblewrap to protect your \
                 files from writes by the game. Playing and translating still work.",
            ),
            Probe::Unknown(why) => Item::new(
                ItemId::Bubblewrap,
                Status::Unknown,
                "Couldn't check Bubblewrap",
                format!("{why}. Run Diagnostics may not work."),
            ),
        });
    }
    if let Some(display) = facts.display {
        let name = match display {
            Display::X11 => "X11",
            Display::Xwayland => "Wayland with Xwayland",
            Display::WaylandOnly => "Wayland without Xwayland",
            Display::None => "no desktop display",
        };
        let has_x = matches!(display, Display::X11 | Display::Xwayland);
        items.push(if facts.gamescope == Some(true) {
            Item::new(
                ItemId::Display,
                Status::Ok,
                format!("Display: {name}"),
                "Not needed for diagnostics: Gamescope runs them without a window.",
            )
        } else if has_x {
            Item::new(
                ItemId::Display,
                Status::Ok,
                format!("Display: {name}"),
                "Diagnostics can open a game window when Gamescope is missing.",
            )
        } else {
            Item::new(
                ItemId::Display,
                Status::Missing,
                format!("No X11 display ({name})"),
                "Run Diagnostics needs Gamescope or an X11 display (Xwayland). Playing and \
                 translating still work.",
            )
        });
    }
    if let Some(vc_runtime) = &facts.vc_runtime {
        items.push(match vc_runtime {
            Probe::Found(()) => Item::new(
                ItemId::VcRuntime,
                Status::Ok,
                "Visual C++ runtime",
                "Self Host can start local models.",
            ),
            Probe::Missing => Item::new(
                ItemId::VcRuntime,
                Status::Missing,
                VC_REDIST_NEEDED.trim_end_matches('.'),
                "Self Host can't start local models. Local and External connections still work.",
            ),
            Probe::Unknown(why) => Item::new(
                ItemId::VcRuntime,
                Status::Unknown,
                "Couldn't check the Visual C++ runtime",
                format!("{why}. Self Host may not start local models."),
            ),
        });
    }
    if let Some(gpus) = &facts.gpu_backends {
        let ready = gpus
            .iter()
            .find_map(|(name, backend)| backend.as_ref().map(|backend| (name, backend)));
        items.push(
            match (ready, gpus.first()) {
                (Some((name, backend)), _) => Item::new(
                    ItemId::GpuDriver,
                    Status::Ok,
                    format!("GPU driver: {backend} on {name}"),
                    "Self Host translates on the GPU.",
                ),
                (None, Some((name, _))) => Item::new(
                    ItemId::GpuDriver,
                    Status::Missing,
                    format!("No GPU driver for local models found on {name}"),
                    "Self Host translates on the CPU, which is slower. Updating the graphics \
                     driver lets it use the GPU.",
                ),
                (None, None) => Item::new(
                    ItemId::GpuDriver,
                    Status::Unknown,
                    "No GPU found",
                    "Self Host translates on the CPU, which is slower.",
                ),
            }
            .optional(),
        );
    }
    items.push(match &facts.free_space {
        Ok(bytes) if *bytes >= LOW_DISK_BYTES => Item::new(
            ItemId::DiskSpace,
            Status::Ok,
            format!("Disk space: {} free", gigabytes(*bytes)),
            "In the RPGMrt data folder. A warning appears below 5 GB.",
        ),
        Ok(bytes) => Item::new(
            ItemId::DiskSpace,
            Status::Missing,
            format!("Low disk space: {} free", gigabytes(*bytes)),
            "Downloading a model or making a working copy may fail. Free some space on the \
             drive that holds the RPGMrt data folder.",
        ),
        Err(why) => Item::new(
            ItemId::DiskSpace,
            Status::Unknown,
            "Couldn't check free disk space",
            format!("{why}."),
        )
        .optional(),
    });
    items
}

fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// The blocking items that need attention, as stable keys. Their set decides
/// whether the popup appears.
/// The popup's line under its heading, worded by what is missing: the
/// Visual C++ runtime only affects Self Host, Proton only playing.
pub fn popup_summary(items: &[Item]) -> &'static str {
    let missing = || items.iter().filter(|item| item.needs_attention());
    let play = |id| {
        matches!(
            id,
            ItemId::Proton | ItemId::Gamescope | ItemId::Bubblewrap | ItemId::Display
        )
    };
    let self_host = |id| matches!(id, ItemId::VcRuntime | ItemId::GpuDriver);
    if missing().all(|item| play(item.id)) {
        "Translating works without it. Install it to play and check games on this PC."
    } else if missing().all(|item| self_host(item.id)) {
        "Self Host needs it to run models on this PC. Connections to other translators, and playing games, work without it."
    } else {
        "Each item below says what it affects."
    }
}

pub fn popup_set(items: &[Item]) -> Vec<&'static str> {
    let mut keys: Vec<_> = items
        .iter()
        .filter(|item| item.blocking && item.needs_attention())
        .map(|item| item.id.key())
        .collect();
    keys.sort_unstable();
    keys
}

fn seen(cfg: &Settings) -> Vec<&str> {
    let mut keys: Vec<_> = cfg
        .diagnostics
        .system_check_seen
        .as_ref()
        .map(|keys| keys.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    keys
}

/// The items the popup lists now, or None when it should stay closed: the
/// user turned it off, nothing blocking needs attention, or this exact set
/// was already dismissed. It lists every item that needs attention, optional
/// ones included, once a blocking one opens it.
pub fn popup_items(cfg: &Settings, items: &[Item]) -> Option<Vec<Item>> {
    if !cfg.diagnostics.system_check_popup.unwrap_or(true) {
        return None;
    }
    let set = popup_set(items);
    if set.is_empty() || set == seen(cfg) {
        return None;
    }
    Some(
        items
            .iter()
            .filter(|item| item.needs_attention())
            .cloned()
            .collect(),
    )
}

/// The `SEEN_KEY` value to save, when it changes: the set just dismissed, or
/// an empty list once everything is fixed, so the same problem coming back
/// later is shown again.
pub fn remember(cfg: &Settings, items: &[Item], dismissed: bool) -> Option<Value> {
    let set = popup_set(items);
    let stored = seen(cfg);
    let next = if dismissed {
        set
    } else if set.is_empty() {
        Vec::new()
    } else {
        return None;
    };
    (next != stored).then(|| next.into_iter().map(Value::from).collect())
}

/// The GitHub-style anchor of a heading: lowercase, punctuation dropped,
/// spaces to hyphens.
fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The `## ` section of the install guide that holds `anchor`, either as its
/// own heading or as one of its `### ` subsections, heading included.
pub fn guide_section(anchor: &str) -> Option<&'static str> {
    let mut sections = Vec::new();
    let mut offset = 0;
    for line in INSTALL_GUIDE.split_inclusive('\n') {
        if line.starts_with("## ") {
            sections.push(offset);
        }
        offset += line.len();
    }
    sections.push(INSTALL_GUIDE.len());
    sections.windows(2).find_map(|bounds| {
        let section = &INSTALL_GUIDE[bounds[0]..bounds[1]];
        section
            .lines()
            .filter_map(|line| {
                line.strip_prefix("## ")
                    .or_else(|| line.strip_prefix("### "))
            })
            .any(|heading| slug(heading) == anchor)
            .then(|| section.trim_end())
    })
}

/// Every `](#anchor)` link in the guide, to test that each one resolves.
#[cfg(test)]
fn guide_links() -> Vec<&'static str> {
    INSTALL_GUIDE
        .split("](#")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_popup_summary_names_what_the_missing_items_affect() {
        let item = |id, status| Item::new(id, status, "title", "affects");
        let proton = item(ItemId::Proton, Status::Missing);
        let vc = item(ItemId::VcRuntime, Status::Missing);
        let gpu = item(ItemId::GpuDriver, Status::Unknown);
        let disk = item(ItemId::DiskSpace, Status::Ok);
        assert!(popup_summary(&[proton.clone(), disk.clone()]).contains("to play"));
        let self_host = popup_summary(&[vc.clone(), gpu, disk.clone()]);
        assert!(self_host.starts_with("Self Host needs it"), "{self_host}");
        assert!(!self_host.contains("Install it to play"));
        assert_eq!(
            popup_summary(&[proton, vc]),
            "Each item below says what it affects."
        );
    }

    fn linux(
        protons: &[&str],
        gamescope: bool,
        bwrap: Probe<(u64, u64)>,
        display: Display,
    ) -> Facts {
        Facts {
            protons: Some(protons.iter().map(|name| (*name).to_owned()).collect()),
            gamescope: Some(gamescope),
            bubblewrap: Some(bwrap),
            display: Some(display),
            vc_runtime: None,
            gpu_backends: None,
            free_space: Ok(200 << 30),
        }
    }

    fn windows(
        vc: Probe<()>,
        gpus: Option<Vec<(String, Option<String>)>>,
        free: Result<u64, String>,
    ) -> Facts {
        Facts {
            protons: None,
            gamescope: None,
            bubblewrap: None,
            display: None,
            vc_runtime: Some(vc),
            gpu_backends: gpus,
            free_space: free,
        }
    }

    fn status(items: &[Item], id: ItemId) -> Option<(Status, bool)> {
        items
            .iter()
            .find(|item| item.id == id)
            .map(|item| (item.status, item.blocking))
    }

    #[test]
    fn a_complete_linux_system_needs_nothing() {
        let items = evaluate(&linux(
            &["Proton 10.0"],
            true,
            Probe::Found((0, 11)),
            Display::Xwayland,
        ));
        assert!(
            items.iter().all(|item| item.status == Status::Ok),
            "{items:#?}"
        );
        assert!(popup_set(&items).is_empty());
    }

    #[test]
    fn the_report_links_the_guide_where_it_is() {
        let items = evaluate(&linux(&[], true, Probe::Found((0, 11)), Display::X11));
        let text = report(&items, r"C:\RPGMrt\install-guide.md");
        assert!(
            text.contains(r"Install guide: C:\RPGMrt\install-guide.md#proton"),
            "{text}"
        );
        // The test binary has no guide beside it, as in a development build.
        assert_eq!(guide_location(), "docs/install-guide.md");
    }

    #[test]
    fn missing_proton_blocks_and_says_translate_still_works() {
        let items = evaluate(&linux(&[], true, Probe::Found((0, 11)), Display::X11));
        let proton = items.iter().find(|item| item.id == ItemId::Proton).unwrap();
        assert_eq!(proton.status, Status::Missing);
        assert!(proton.blocking);
        assert!(proton.affects.contains("Translate still works"));
        assert_eq!(popup_set(&items), ["proton"]);
    }

    #[test]
    fn missing_gamescope_is_optional_but_needs_a_display_instead() {
        let with_x = evaluate(&linux(
            &["GE-Proton10-1"],
            false,
            Probe::Found((0, 11)),
            Display::X11,
        ));
        assert_eq!(
            status(&with_x, ItemId::Gamescope),
            Some((Status::Missing, false))
        );
        assert_eq!(status(&with_x, ItemId::Display), Some((Status::Ok, true)));
        assert!(popup_set(&with_x).is_empty());

        let wayland = evaluate(&linux(
            &["GE-Proton10-1"],
            false,
            Probe::Found((0, 11)),
            Display::WaylandOnly,
        ));
        assert_eq!(
            status(&wayland, ItemId::Display),
            Some((Status::Missing, true))
        );
        // Gamescope makes the display irrelevant for diagnostics.
        let scoped = evaluate(&linux(
            &["GE-Proton10-1"],
            true,
            Probe::Found((0, 11)),
            Display::None,
        ));
        assert_eq!(status(&scoped, ItemId::Display), Some((Status::Ok, true)));
    }

    #[test]
    fn bubblewrap_explains_write_protection() {
        for probe in [Probe::Found((0, 11)), Probe::Missing] {
            let items = evaluate(&linux(&["Proton 10.0"], true, probe, Display::X11));
            let item = items
                .iter()
                .find(|item| item.id == ItemId::Bubblewrap)
                .unwrap();
            assert!(
                item.affects.contains("from writes by the game"),
                "{}",
                item.affects
            );
        }
    }

    #[test]
    fn bubblewrap_missing_old_and_unreadable() {
        let missing = evaluate(&linux(&["Proton 10.0"], true, Probe::Missing, Display::X11));
        assert_eq!(
            status(&missing, ItemId::Bubblewrap),
            Some((Status::Missing, true))
        );

        // 0.8 only blocks when every installed Proton is Valve's.
        let valve = evaluate(&linux(
            &["Proton 10.0"],
            true,
            Probe::Found((0, 8)),
            Display::X11,
        ));
        assert_eq!(
            status(&valve, ItemId::Bubblewrap),
            Some((Status::Missing, true))
        );
        let ge = evaluate(&linux(
            &["Proton 10.0", "GE-Proton10-1"],
            true,
            Probe::Found((0, 8)),
            Display::X11,
        ));
        assert_eq!(
            status(&ge, ItemId::Bubblewrap),
            Some((Status::Missing, false))
        );

        let unknown = evaluate(&linux(
            &["Proton 10.0"],
            true,
            Probe::Unknown("no version".into()),
            Display::X11,
        ));
        assert_eq!(
            status(&unknown, ItemId::Bubblewrap),
            Some((Status::Unknown, true))
        );
        assert_eq!(popup_set(&unknown), ["bubblewrap"]);
    }

    #[test]
    fn windows_runtime_gpu_and_disk() {
        let items = windows(
            Probe::Missing,
            Some(vec![("RTX 5080".into(), None)]),
            Ok(3 << 30),
        );
        let items = evaluate(&items);
        assert_eq!(
            status(&items, ItemId::VcRuntime),
            Some((Status::Missing, true))
        );
        assert_eq!(
            status(&items, ItemId::GpuDriver),
            Some((Status::Missing, false))
        );
        assert_eq!(
            status(&items, ItemId::DiskSpace),
            Some((Status::Missing, true))
        );
        assert_eq!(status(&items, ItemId::Proton), None);
        assert_eq!(popup_set(&items), ["disk_space", "vc_runtime"]);

        let fine = evaluate(&windows(
            Probe::Found(()),
            Some(vec![("RTX 5080".into(), Some("CUDA".into()))]),
            Err("no drive".into()),
        ));
        assert_eq!(status(&fine, ItemId::GpuDriver), Some((Status::Ok, false)));
        assert_eq!(
            status(&fine, ItemId::DiskSpace),
            Some((Status::Unknown, false))
        );
        assert!(popup_set(&fine).is_empty());
        // GPU status waits for hardware detection; it is absent until then.
        let early = evaluate(&windows(
            Probe::Unknown("SystemRoot is not set".into()),
            None,
            Ok(9 << 30),
        ));
        assert_eq!(status(&early, ItemId::GpuDriver), None);
        assert_eq!(
            status(&early, ItemId::VcRuntime),
            Some((Status::Unknown, true))
        );
    }

    #[test]
    fn popup_shows_once_per_missing_set() {
        let mut cfg = Settings::default();
        let no_proton = evaluate(&linux(&[], false, Probe::Found((0, 11)), Display::X11));
        let shown = popup_items(&cfg, &no_proton).expect("first start shows the popup");
        // Optional items ride along once a blocking one opens the popup.
        let ids: Vec<_> = shown.iter().map(|item| item.id).collect();
        assert_eq!(ids, [ItemId::Proton, ItemId::Gamescope]);

        let seen = remember(&cfg, &no_proton, true).expect("dismissing stores the set");
        cfg.insert(SEEN_KEY.into(), seen);
        assert!(
            popup_items(&cfg, &no_proton).is_none(),
            "same set never repeats"
        );

        // A new problem is a new set.
        let worse = evaluate(&linux(&[], false, Probe::Missing, Display::X11));
        assert!(popup_items(&cfg, &worse).is_some());

        // Fixing everything clears the memory, so a recurrence shows again.
        let fixed = evaluate(&linux(
            &["Proton 10.0"],
            false,
            Probe::Found((0, 11)),
            Display::X11,
        ));
        assert!(popup_items(&cfg, &fixed).is_none());
        let cleared = remember(&cfg, &fixed, false).expect("cleared when fixed");
        cfg.insert(SEEN_KEY.into(), cleared);
        assert_eq!(remember(&cfg, &fixed, false), None);
        assert!(popup_items(&cfg, &no_proton).is_some());
        // Still missing and not dismissed: nothing to store.
        assert_eq!(remember(&cfg, &no_proton, false), None);

        cfg.insert(POPUP_KEY.into(), false.into());
        assert!(popup_items(&cfg, &no_proton).is_none(), "Don't show again");
    }

    #[test]
    fn every_item_links_to_a_guide_section() {
        for id in [
            ItemId::Proton,
            ItemId::Gamescope,
            ItemId::Bubblewrap,
            ItemId::Display,
            ItemId::VcRuntime,
            ItemId::GpuDriver,
            ItemId::DiskSpace,
        ] {
            let section = guide_section(id.guide())
                .unwrap_or_else(|| panic!("no install-guide section {}", id.guide()));
            assert!(section.starts_with("## "), "{section}");
            assert!(!section[3..].contains("\n## "));
        }
        assert_eq!(slug("Visual C++ runtime"), "visual-c-runtime");
        assert_eq!(slug("GE-Proton (ProtonUp-Qt)"), "ge-proton-protonup-qt");
        let links = guide_links();
        assert!(links.contains(&"install-proton-in-steam"));
        for link in links {
            assert!(guide_section(link).is_some(), "broken guide link #{link}");
        }
        assert!(guide_section("install-proton-in-steam")
            .unwrap()
            .starts_with("## Proton"));
        assert!(guide_section("no-such-section").is_none());
    }
}
