//! End-to-end translation pipeline: scan -> (detect) -> translate -> cache.
//!
//! The rules that matter here, and why:
//! * Every string that ends up in `pending` produces a result: a real
//!   translation, an explicitly marked partial, or a named failure. Nothing is
//!   dropped silently.
//! * A cached answer is reused only when it is *usable*; a cached answer that
//!   still holds source-language letters is a half-done job, so it is retried
//!   and the cache overwrites it when the better answer arrives.
//! * Batches stay within scene boundaries. Speakers and pronouns are metadata
//!   and never become part of the strings written to the game.

pub(crate) mod editor_outcomes;
pub(crate) mod scan_memo;

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use crate::activity::{
    self, ActivityKind, AppEvent, GameRef, Location, Problem, RejectedLine, Severity, Translation,
    TranslationResult,
};
use crate::cache::{location_key, Entry, Override, Pass, Provenance, SceneEdit, TranslationCache};
use crate::characters;
use crate::codes::{codes_ok, looks_like_meta, mask_codes, BatchLiterals, PreparedLine};
use crate::config::{self, get_i64, get_str};
use crate::detect::Game;
use crate::engine::ScanCfg;
use crate::extract::{self, Extraction};
use crate::improve::scene::{self, Line, Scene};
use crate::llm::{self, Llm, ScenePrompt, ServiceRefusal};
use crate::runtime::{self, ManagedModel, PromptProfile};
use crate::scriptcheck::{
    can_keep_unchanged, completeness, leftover_count, translation_ok_with_names, without_kept_names,
};
use crate::telemetry::{self, log_error, log_pipeline_event};

/// Appended to the retry context when a translation came back with words of
/// the source language still in it: naming the failure is what makes a small
/// model fix it.
pub const NO_FOREIGN_NOTE: &str = "COMPLETE TRANSLATION REQUIRED: localize any words, \
    interjections and sound effects still in the source language. Keep proper names \
    unchanged when appropriate and preserve control codes.";

/// Chunk strings into batches bounded by count and total characters.
/// The progress line while Translate asks the lookahead pass's plugin
/// text: "Preparing plugin text 340 / 1,200".
pub(crate) const LOOKAHEAD_STAGE: &str = "Preparing plugin text";

pub fn make_batches(strings: &[String], max_n: usize, max_chars: usize) -> Vec<Vec<String>> {
    let mut batches: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut cur_c = 0usize;
    for s in strings {
        let c = s.chars().count();
        if !cur.is_empty() && (cur.len() >= max_n || cur_c + c > max_chars) {
            batches.push(std::mem::take(&mut cur));
            cur_c = 0;
        }
        cur_c += c;
        cur.push(s.clone());
    }
    if !cur.is_empty() {
        batches.push(cur);
    }
    batches
}

type FirstPositions = HashMap<String, (String, usize)>;

/// Ordered per-file string lists + first-position index from an extraction, so
/// batch context reflects real in-file adjacency rather than hash order.
pub fn file_positions(ex: &Extraction) -> (HashMap<String, Vec<String>>, FirstPositions) {
    let mut file_positions: HashMap<String, Vec<String>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for (relfile, _path, value) in &ex.locations {
        if ex.ordered_dialogue_files.contains(relfile) {
            continue;
        }
        let e = file_positions.entry(relfile.clone()).or_insert_with(|| {
            order.push(relfile.clone());
            Vec::new()
        });
        if e.last().map(|x| x.as_str()) != Some(value.as_str()) {
            e.push(value.clone());
        }
    }
    for file in &ex.ordered_dialogue_files {
        let mut entries: Vec<_> = ex
            .locations
            .iter()
            .filter(|(name, _, _)| name == file)
            .map(|(_, path, value)| (path, None, value))
            .chain(
                ex.script_lits
                    .iter()
                    .filter(|literal| &literal.relfile == file)
                    .map(|literal| (&literal.path, Some(literal.start), &literal.value)),
            )
            .collect();
        entries.sort_by(|a, b| a.0.cmp(b.0).then(a.1.cmp(&b.1)));
        let mut values: Vec<_> = entries
            .into_iter()
            .map(|(_, _, value)| value.clone())
            .collect();
        values.dedup();
        order.push(file.clone());
        file_positions.insert(file.clone(), values);
    }
    let mut value_pos: FirstPositions = HashMap::new();
    for fname in &order {
        if let Some(lst) = file_positions.get(fname) {
            for (i, s) in lst.iter().enumerate() {
                value_pos
                    .entry(s.clone())
                    .or_insert_with(|| (fname.clone(), i));
            }
        }
    }
    (file_positions, value_pos)
}

/// "before: … / … | after: … / …" around index `idx`.
pub fn adjacency_context(lst: &[String], idx: usize) -> String {
    let mask = |x: &str| -> String {
        let m = mask_codes(x).0;
        let mut s: String = m.chars().take(60).collect();
        s = s.replace('\n', " ");
        s
    };
    let lo = idx.saturating_sub(2);
    let before: Vec<String> = lst[lo..idx]
        .iter()
        .filter(|x| !x.trim().is_empty())
        .rev()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let hi = (idx + 3).min(lst.len());
    let after: Vec<String> = lst[idx + 1..hi]
        .iter()
        .filter(|x| !x.trim().is_empty())
        .take(2)
        .cloned()
        .collect();
    let mut parts: Vec<String> = Vec::new();
    if !before.is_empty() {
        parts.push(format!(
            "before: {}",
            before
                .iter()
                .map(|x| mask(x))
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    if !after.is_empty() {
        parts.push(format!(
            "after: {}",
            after
                .iter()
                .map(|x| mask(x))
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    parts.join(" | ")
}

/// Group pending strings by source file, preserving in-file order: batching
/// within one file keeps adjacent dialogue in one request.
pub fn group_pending(
    pending: &[String],
    value_pos: &HashMap<String, (String, usize)>,
) -> Vec<(String, Vec<String>)> {
    let mut groups: HashMap<String, Vec<String>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for s in pending {
        let fname = value_pos.get(s).map(|p| p.0.clone()).unwrap_or_default();
        let e = groups.entry(fname.clone()).or_insert_with(|| {
            order.push(fname.clone());
            Vec::new()
        });
        e.push(s.clone());
    }
    order
        .into_iter()
        .map(|f| {
            let g = groups.remove(&f).unwrap_or_default();
            (f, g)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Preflight: go / no-go before spending an hour on an endpoint
// ---------------------------------------------------------------------------

const PREFLIGHT_SAMPLES: [&str; 2] = [
    "Hello, adventurer!",
    r"Ask \N[1] for \I[2] before you leave.",
];

fn managed_preflight(llm: &Llm, target: &str) -> (bool, Vec<String>) {
    let masked: Vec<_> = PREFLIGHT_SAMPLES
        .iter()
        .map(|sample| mask_codes(sample).0)
        .collect();
    let (max_n, max_chars) = llm.batch_limits();
    let checked = (|| {
        let mut answers = Vec::new();
        for batch in make_batches(&masked, max_n, max_chars) {
            llm::note_next_call("preflight");
            answers.extend(llm.translate_batch(&batch, "English", target, None, &[], &[], 0)?);
        }
        anyhow::ensure!(
            answers.len() == PREFLIGHT_SAMPLES.len(),
            "wrong number of preflight translations"
        );
        anyhow::ensure!(
            !answers
                .iter()
                .any(|answer| crate::codes::is_request_wrapper(answer)),
            "model echoed the translation request wrapper"
        );
        anyhow::ensure!(
            PREFLIGHT_SAMPLES
                .iter()
                .zip(&answers)
                .all(|(source, answer)| codes_ok(source, answer)),
            "control codes not preserved in preflight output"
        );
        Ok::<(), anyhow::Error>(())
    })();
    match checked {
        Ok(()) => (true, vec!["managed translation check: OK".into()]),
        Err(error) => (
            false,
            vec![format!("managed mini-translation failed: {error}")],
        ),
    }
}

/// Probe + pick + 1-token ping + a real two-string translation test that
/// includes a placeholder. Returns (ok, report lines); never raises.
pub fn preflight(cfg: &Map<String, Value>, log: &mut dyn FnMut(&str)) -> (bool, Vec<String>) {
    let mut lines: Vec<String> = Vec::new();
    let mut plog = |m: &str| log(m);
    let prof = crate::provider::profile_for(cfg, true, &mut plog);
    let base = prof.base.clone();
    let key = get_str(cfg, "api_key", "").to_string();
    if base.is_empty() {
        return (false, vec![config::NO_ENDPOINT.into()]);
    }
    if !prof.probed_ok {
        return (false, vec![format!("endpoint unreachable: {base}")]);
    }
    lines.push(format!(
        "endpoint {base} - {} server {}, {} model(s)",
        prof.dialect,
        if prof.server_version.is_empty() {
            "?"
        } else {
            &prof.server_version
        },
        prof.model_names.len()
    ));
    let model = if prof.model.is_empty() {
        crate::provider::pick_model(&prof, get_str(cfg, "model", ""))
    } else {
        prof.model.clone()
    };
    if model.is_empty() {
        lines.push(format!("no models available at {base}"));
        return (false, lines);
    }
    lines.push(format!("model: {model}"));
    let style = if prof.auth == "x-api-key" {
        "x-api-key"
    } else {
        "bearer"
    };
    let hdrs = crate::provider::auth_headers(&key, style);
    let url = format!("{base}/v1/chat/completions");
    // How long preflight may wait for one call. It follows the configured
    // `timeout` rather than a number invented here, because a gateway that keeps
    // five aliases resident loads one on demand — measured 45 s, 105 s, 117 s and
    // 147 s for the first request to four aliases on one server, and 150 s past a
    // hard-coded 120 s ceiling reads to the user as "Preflight failed - not
    // starting translation" on an endpoint that would have translated the whole
    // game fine. If a run is allowed to wait for a call, preflight may too.
    let wait = get_i64(cfg, "timeout", 600).clamp(120, 900) as u64;
    let ping = json!({
        "model": model, "temperature": 0.0, "max_tokens": 8,
        "messages": [{"role": "user", "content": "Reply with exactly: OK"}],
    });
    let fail = |mut lines: Vec<String>, msg: String| -> (bool, Vec<String>) {
        lines.push(msg);
        (false, lines)
    };
    let mut request = |body: &Value, batch_size, label| {
        for attempt in 0..4 {
            let id = llm::activity_request(
                batch_size,
                body.to_string().len(),
                wait,
                attempt,
                Some(label),
            );
            let started = Instant::now();
            let response = crate::provider::request("POST", &url, &hdrs, Some(body), wait)
                .inspect_err(|_| {
                    llm::activity_response(id, None, started.elapsed().as_secs_f64(), None)
                })?;
            let data = serde_json::from_str(&response.body).ok();
            llm::activity_response(
                id,
                Some(response.status),
                started.elapsed().as_secs_f64(),
                data.as_ref(),
            );
            if response.status != 429 {
                return Ok(response);
            }
            let mut reason = String::from("http 429");
            if let Some(delay) =
                llm::retry_delay(&response, attempt, wait, &mut reason).filter(|_| attempt < 3)
            {
                log("Waiting for rate limit");
                llm::activity_recovery(id, &reason, "waiting for rate limit", true);
                llm::wait_for_rate_limit(delay)?;
            } else {
                llm::activity_recovery(id, &reason, "giving up", false);
                anyhow::bail!("{reason}");
            }
        }
        unreachable!("the last rate limit attempt returns")
    };
    match request(&ping, 0, "preflight transport") {
        Ok(r) if (200..300).contains(&r.status) => lines.push("transport: OK".into()),
        Ok(r) => return fail(lines, format!("request failed: http {}", r.status)),
        Err(e) => return fail(lines, format!("request failed: {e}")),
    }

    let tgt = get_str(cfg, "target_language", "English").to_string();
    let samples = PREFLIGHT_SAMPLES;
    let masked: Vec<String> = samples.iter().map(|s| mask_codes(s).0).collect();
    // A budget, not a limit: this probe has to leave room for a reasoning model's
    // thinking pass on top of two short strings, or it fails a capable endpoint
    // for the crime of deliberating. Translation requests themselves carry no
    // token limit at all.
    let body = json!({
        "model": model, "temperature": 0.2, "max_tokens": 2048,
        "messages": [
            {"role": "system", "content": format!(
                "Translate each JSON string into {tgt}. Return a JSON array of the same \
                 length. Copy every numbered marker such as §1§ exactly once.")},
            {"role": "user", "content": serde_json::to_string(&masked).unwrap()},
        ],
    });
    match request(&body, samples.len(), "preflight translation") {
        Ok(r) if (200..300).contains(&r.status) => {
            let data: Value = match serde_json::from_str(&r.body) {
                Ok(v) => v,
                Err(e) => return fail(lines, format!("bad probe reply: {e}")),
            };
            let content = data
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .to_string();
            if content.trim().is_empty() {
                // Nothing visible came back. The usual reason is not a broken
                // endpoint: it is a thinking pass that spent the whole reply, and
                // that is worth saying out loud because the fix is a different
                // model, not a retry.
                let why = data
                    .get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c| c.get("finish_reason"))
                    .and_then(|f| f.as_str())
                    .unwrap_or("no reason given");
                let tok = data
                    .get("usage")
                    .and_then(|u| u.get("completion_tokens"))
                    .and_then(|t| t.as_i64())
                    .unwrap_or(0);
                return fail(
                    lines,
                    format!(
                        "{model} generated {tok} tokens and no answer (finish_reason {why}) - it \
                         spent the probe on reasoning it cannot be asked to skip. Pick a model \
                         that answers directly: Settings -> model."
                    ),
                );
            }
            let arr = match llm::parse_json_array(&content) {
                Ok(a) => a,
                Err(e) => return fail(lines, format!("mini-translation unparsable: {e}")),
            };
            if arr.len() != samples.len() {
                return fail(
                    lines,
                    format!(
                        "mini-translation returned {} of {} strings",
                        arr.len(),
                        samples.len()
                    ),
                );
            }
            for (orig, tr) in samples.iter().zip(arr.iter()) {
                if !codes_ok(orig, tr) {
                    return fail(
                        lines,
                        "control codes not preserved in preflight output".into(),
                    );
                }
            }
            lines.push("translation check: OK".into());
            (true, lines)
        }
        Ok(r) => fail(lines, format!("mini-translation failed: http {}", r.status)),
        Err(e) => fail(lines, format!("mini-translation failed: {e}")),
    }
}

// ---------------------------------------------------------------------------
// Glossary: proper names from the game's own database
// ---------------------------------------------------------------------------

/// Canonical proper-name terms for this game (actors, classes, enemies,
/// skills, items, weapons, armors). Consistent renderings of these are what
/// makes thousands of separately translated lines read as one game.
pub fn extract_glossary(g: &Game) -> Vec<String> {
    g.engine().glossary(g)
}

// ---------------------------------------------------------------------------
// The pipeline
// ---------------------------------------------------------------------------

/// How a caller watches and stops a long-running job.
///
/// The CLI passes [`Ctl::silent`] and behaves exactly as it always did; the GUI
/// passes one wired to its event loop, which polls [`Progress::snapshot`] while
/// a worker thread runs the job and flips [`Ctl::cancel`] when the user clicks
/// Stop. Cancellation is checked between batches — never inside one, because a
/// half-written batch would leave strings the model already answered uncached.
#[derive(Clone, Default)]
pub struct Ctl {
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: std::sync::Arc<ProgressInner>,
    pub(crate) live_copy: Option<std::path::PathBuf>,
    /// Lines Auto fix wants first. A running Translate moves their
    /// batches forward between rounds, the way it does for the game's events.
    promote: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// A model switch asked for while the job runs (see [`Ctl::request_switch`]).
    switch: std::sync::Arc<std::sync::Mutex<Switch>>,
    /// The lines a run resumed after a model switch may ask; `None` is all.
    resume: std::sync::Arc<std::sync::Mutex<Option<HashSet<String>>>>,
    /// A play session's scan, reused by each Auto fix batch.
    pub(crate) scan: Option<std::sync::Arc<scan_memo::ScanMemo>>,
}

/// Where a model switch is. The batches in flight always finish first.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Switch {
    #[default]
    None,
    /// The user chose another model: these are its settings and its name.
    Requested(Box<Map<String, Value>>, String),
    /// The old model is stopped and the new one is starting.
    Switching(String),
    /// The new model could not start. Translate waits for another choice.
    Paused(String),
}

#[derive(Default)]
pub struct ProgressInner {
    stage: std::sync::Mutex<String>,
    pub done: std::sync::atomic::AtomicUsize,
    pub total: std::sync::atomic::AtomicUsize,
    pub translated: std::sync::atomic::AtomicUsize,
    pub failed: std::sync::atomic::AtomicUsize,
    waiting: AtomicUsize,
    parallelism: AtomicUsize,
    processed: AtomicUsize,
    pending: AtomicUsize,
    /// The game title's answer once it is cached, so the GUI can show it
    /// while the rest of the run is still going.
    title: std::sync::Mutex<Option<String>>,
}

impl ProgressInner {
    fn set_stage(&self, s: &str) {
        if let Ok(mut g) = self.stage.lock() {
            *g = s.to_string();
        }
    }
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub stage: String,
    pub done: usize,
    pub total: usize,
    pub translated: usize,
    pub failed: usize,
    pub parallelism: usize,
    pub processed: usize,
    pub pending: usize,
    pub title: Option<String>,
}

pub(crate) struct RateLimitWait<'a>(&'a AtomicUsize);

impl Drop for RateLimitWait<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Relaxed);
    }
}

impl Ctl {
    pub fn silent() -> Self {
        Self::default()
    }

    /// A closure the GUI can keep and call from the UI thread to stop the job.
    pub fn cancel_trigger(&self) -> Box<dyn Fn() + Send + Sync> {
        let c = self.cancel.clone();
        Box::new(move || c.store(true, std::sync::atomic::Ordering::Relaxed))
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Ask a running Translate to move these lines' batches forward.
    pub(crate) fn promote(&self, lines: impl IntoIterator<Item = String>) {
        self.promote
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .extend(lines);
    }

    /// Switch the running job to the model `cfg` selects. The request or
    /// batch in flight finishes on the old model; the remaining lines go to the
    /// new one. A later request replaces an earlier one.
    pub(crate) fn request_switch(&self, cfg: Map<String, Value>, name: String) {
        *self.switch_state() = Switch::Requested(Box::new(cfg), name);
    }

    fn switch_state(&self) -> std::sync::MutexGuard<'_, Switch> {
        self.switch
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn switch(&self) -> Switch {
        self.switch_state().clone()
    }

    pub(crate) fn set_switch(&self, state: Switch) {
        *self.switch_state() = state;
    }

    /// Whether a requested model differs from the one `cfg` translates with.
    /// A request for the model already in use is dropped.
    pub(crate) fn switch_wanted(&self, cfg: &Map<String, Value>) -> bool {
        let mut state = self.switch_state();
        match &*state {
            Switch::Requested(chosen, _) => {
                let wanted =
                    config::translator_identity(chosen) != config::translator_identity(cfg);
                if !wanted {
                    *state = Switch::None;
                }
                wanted
            }
            _ => false,
        }
    }

    /// The model switch is done once the new model is connected.
    fn switched(&self) {
        let mut state = self.switch_state();
        if matches!(*state, Switch::Switching(_)) {
            *state = Switch::None;
        }
    }

    pub(crate) fn set_resume(&self, lines: Option<HashSet<String>>) {
        *self
            .resume
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = lines;
    }

    fn resume(&self) -> Option<HashSet<String>> {
        self.resume
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn take_promoted(&self) -> Vec<String> {
        std::mem::take(
            &mut *self
                .promote
                .lock()
                .unwrap_or_else(|error| error.into_inner()),
        )
    }

    /// Name the phase the job is in, in the words a person reading the bar
    /// would use. Public because a scan or an inject is not this module's work
    /// but has to report into the same bar ([`crate::flow`]).
    pub fn stage(&self, s: &str) {
        self.progress.set_stage(s);
    }

    pub(crate) fn rate_limit_wait(&self) -> RateLimitWait<'_> {
        self.progress.waiting.fetch_add(1, Relaxed);
        RateLimitWait(&self.progress.waiting)
    }

    /// Drive the bar from outside the batch loop — the scan and the inject walk
    /// files, not batches, and their progress is counted by [`crate::extract`]
    /// and `workdir::apply_with_progress` rather than by [`Ctl::bump`].
    ///
    /// `total` is clamped up to `done` because a caller counts its total from a
    /// list it builds itself and its steps from the walk that follows: when the
    /// walk finds a file the list did not contain, a bar that reads 12/9 is worse
    /// than one that simply fills up.
    pub fn set_progress(&self, done: usize, total: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.progress.done.store(done, Relaxed);
        self.progress.total.store(total.max(done), Relaxed);
    }

    /// Publish the translated game title the moment it is in the cache.
    pub(crate) fn set_title(&self, title: &str) {
        if let Ok(mut slot) = self.progress.title.lock() {
            *slot = Some(title.to_owned());
        }
    }

    pub(crate) fn bump(&self, done: usize, translated: usize, failed: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.progress.done.store(done, Relaxed);
        self.progress.translated.store(translated, Relaxed);
        self.progress.failed.store(failed, Relaxed);
    }

    pub fn snapshot(&self) -> Snapshot {
        use std::sync::atomic::Ordering::Relaxed;
        let p = &self.progress;
        let switch = match self.switch() {
            Switch::Requested(_, name) | Switch::Switching(name) => {
                Some(format!("Switching to {name}…"))
            }
            Switch::Paused(message) => Some(message),
            Switch::None => None,
        };
        Snapshot {
            stage: if let Some(switch) = switch {
                switch
            } else if p.waiting.load(Relaxed) > 0 {
                "Waiting for rate limit".into()
            } else {
                p.stage.lock().map(|g| g.clone()).unwrap_or_default()
            },
            done: p.done.load(Relaxed),
            total: p.total.load(Relaxed),
            translated: p.translated.load(Relaxed),
            failed: p.failed.load(Relaxed),
            parallelism: p.parallelism.load(Relaxed),
            processed: p.processed.load(Relaxed),
            pending: p.pending.load(Relaxed),
            title: p.title.lock().map(|g| g.clone()).unwrap_or_default(),
        }
    }
}

#[derive(Default)]
pub struct Stats {
    pub positions: usize,
    pub unique: usize,
    pub cached_before: usize,
    pub pending: usize,
    pub translated: usize,
    pub passthrough: usize,
    pub failed: Vec<String>,
    pub refused: Vec<String>,
    pub partial: Vec<String>,
    pub source_lang: String,
    pub target_lang: String,
    pub summary: Option<TranslationSummary>,
    /// The lines a model switch stopped the run before asking, for the next
    /// model. `None` when the run was not switched.
    pub remaining: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TranslationSummary {
    pub lines: usize,
    pub failed: usize,
    pub refused: usize,
    pub partial: usize,
    pub seconds: f64,
    pub scan_seconds: f64,
    pub connect_seconds: f64,
    pub preflight_seconds: f64,
    pub injection_seconds: Option<f64>,
    pub calls: usize,
    pub preflight_calls: usize,
    pub prompt_tokens: u64,
    pub cached_prompt_tokens: u64,
    pub completion_tokens: u64,
    pub prompt_seconds: f64,
    pub completion_seconds: f64,
    pub http_retries: usize,
    pub numbered_retries: usize,
    pub tail_retries: usize,
    pub splits: usize,
    pub single_requests: usize,
    pub loop_guard_retries: usize,
    #[serde(default)]
    pub batch_cap_hits: usize,
    pub tokenizer_requests: usize,
    pub tokenizer_seconds: f64,
    #[serde(default = "one")]
    pub parallelism: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_memory_limit: Option<String>,
    #[serde(default)]
    pub first_reply_code_lines: usize,
    #[serde(default)]
    pub first_reply_code_ok: usize,
}

fn one() -> usize {
    1
}

impl std::fmt::Display for TranslationSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let lines_per_minute = self.lines as f64 * 60.0 / self.seconds.max(f64::EPSILON);
        let calls_per_line = self.calls as f64 / self.lines.max(1) as f64;
        let elapsed = if self.seconds >= 60.0 {
            let seconds = self.seconds.round() as u64;
            format!("{}m {}s", seconds / 60, seconds % 60)
        } else {
            format!("{:.1}s", self.seconds)
        };
        write!(
            f,
            "{} lines in {elapsed} · {lines_per_minute:.0} lines/min · peak {} at a time · {calls_per_line:.2} calls/line · {} failed · {} partial",
            activity::format_count(self.lines), self.parallelism, self.failed, self.partial
        )?;
        if let Some(limit) = &self.slot_memory_limit {
            write!(f, " · {limit}")?;
        }
        if self.refused > 0 {
            write!(f, " · {} refused", self.refused)?;
        }
        write!(
            f,
            " · scan {:.1}s · connect {:.1}s · preflight {:.1}s ({} measured calls) · {} prompt tokens ({} cached, {:.1}s processing) · {} completion tokens",
            self.scan_seconds, self.connect_seconds, self.preflight_seconds, self.preflight_calls,
            self.prompt_tokens, self.cached_prompt_tokens, self.prompt_seconds, self.completion_tokens
        )?;
        if self.completion_seconds > 0.0 {
            write!(
                f,
                " ({:.0} tokens/s)",
                self.completion_tokens as f64 / self.completion_seconds
            )?;
        }
        if let Some(seconds) = self.injection_seconds {
            write!(f, " · injection {seconds:.1}s")?;
        }
        write!(
            f,
            " · {} HTTP retries · recovery {} numbered, {} tails, {} splits, {} single requests",
            self.http_retries,
            self.numbered_retries,
            self.tail_retries,
            self.splits,
            self.single_requests
        )?;
        if self.loop_guard_retries > 0 {
            write!(f, " · {} repetition retries", self.loop_guard_retries)?;
        }
        match self.batch_cap_hits {
            0 => (),
            1 => write!(f, " · 1 batch cap hit")?,
            hits => write!(f, " · {hits} batch cap hits")?,
        }
        if self.tokenizer_requests > 0 {
            write!(
                f,
                " · {} local tokenizations in {:.1}s",
                self.tokenizer_requests, self.tokenizer_seconds
            )?;
        }
        Ok(())
    }
}

impl TranslationSummary {
    pub(crate) fn publish(&self, g: &Game, log: &mut dyn FnMut(&str)) {
        log(&self.to_string());
        log_pipeline_event(
            "translation_summary",
            Some(&g.path.display().to_string()),
            Some(&g.title),
            Some(&g.engine),
            Some(json!(self)),
            Some(self.seconds),
            true,
            None,
        );
        activity::emit(Some(&GameRef::from(g)), || {
            ActivityKind::App(AppEvent::TranslationDone(self.clone()))
        });
    }
}

impl Stats {
    pub fn already_in_language(&self) -> bool {
        crate::flow::same_language(&self.source_lang, &self.target_lang)
    }
}

/// Whether a cache entry is usable and whether a person signed it off.
pub(crate) fn assess(entry: Option<(&str, &Map<String, Value>)>, s: &str) -> (bool, bool) {
    assess_with(
        entry,
        s,
        &crate::codes::EscapeBoundaries::default(),
        ("", ""),
        &[],
    )
}

fn assess_with(
    entry: Option<(&str, &Map<String, Value>)>,
    s: &str,
    boundaries: &crate::codes::EscapeBoundaries,
    pair: (&str, &str),
    terms: &[&str],
) -> (bool, bool) {
    let Some((v, meta)) = entry else {
        return (false, false);
    };
    let reviewed = meta
        .get("reviewed")
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
        || crate::cache::explicit_keep(meta);
    let partial = meta
        .get("partial")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let kept = meta.get("kept").and_then(|x| x.as_bool()).unwrap_or(false);
    let usable = !partial
        && boundaries.safe(s, v)
        && (reviewed
            || if kept {
                s == v && can_keep_unchanged(s, pair.0, pair.1, terms)
            } else {
                !is_echo(s, v)
            });
    (usable, reviewed)
}

/// Cache status per unique source whose game has overrides. When a source
/// occurs more than once, every occurrence must have a usable (or reviewed)
/// answer before the corresponding flag can be true.
pub(crate) fn assess_game_locations<'a>(
    game: &Game,
    cache: &TranslationCache,
    ex: &'a Extraction<'_>,
) -> anyhow::Result<HashMap<&'a str, (bool, bool)>> {
    let file = characters::keep_resources(game, (&cache.source_lang, &cache.target_lang))?;
    Ok(assess_locations(cache, ex, &characters::kept_names(&file)))
}

pub(crate) fn assess_locations<'a>(
    cache: &TranslationCache,
    ex: &'a Extraction<'_>,
    terms: &[&str],
) -> HashMap<&'a str, (bool, bool)> {
    let sources: HashSet<&str> = ex.unique.iter().map(String::as_str).collect();
    let assess_entry = |entry: Option<(&str, &Map<String, Value>)>, source: &str| {
        let (mut usable, reviewed) = assess_with(
            entry,
            source,
            ex.escape_scopes.for_source(source),
            (&cache.source_lang, &cache.target_lang),
            terms,
        );
        if !reviewed
            && entry.is_some_and(|(answer, meta)| {
                let answer = answer.trim();
                meta.get("batch_checked") != Some(&Value::Bool(true))
                    && source.trim() != answer
                    && sources.contains(answer)
            })
        {
            usable = false;
        }
        (usable, reviewed)
    };
    let mut location_flags = HashMap::<&str, (bool, bool)>::new();
    for source in &ex.unique {
        let entry = cache.get_with_meta(source);
        if entry.is_some() {
            location_flags.insert(source, assess_entry(entry, source));
        }
    }
    if cache.has_overrides() {
        let assess_at = |file: &str, path: &[extract::Seg], offset, source: &str| {
            assess_entry(
                cache
                    .override_at(&location_key(file, path, offset), source)
                    .or_else(|| cache.get_with_meta(source)),
                source,
            )
        };
        let mut overrides = HashMap::new();
        for (file, path, source) in &ex.locations {
            let flags = overrides.entry(source.as_str()).or_insert((true, true));
            let (usable, reviewed) = assess_at(file, path, None, source);
            *flags = (flags.0 && usable, flags.1 && reviewed);
        }
        for lit in &ex.script_lits {
            let flags = overrides.entry(lit.value.as_str()).or_insert((true, true));
            let (usable, reviewed) =
                assess_at(&lit.relfile, &lit.path, Some(lit.start), &lit.value);
            *flags = (flags.0 && usable, flags.1 && reviewed);
        }
        location_flags.extend(overrides);
    }
    location_flags
}

fn is_echo(source: &str, answer: &str) -> bool {
    source == answer && crate::rpgmaker::has_letter(&crate::codes::display_text(source))
}

/// The same checked result is used by the game pipeline and benchmark.
pub enum CheckedAnswer {
    Translated(String),
    Kept(String),
    Partial(String),
    Failed(String),
    Refused,
}

pub fn check_batch_answer(
    llm: &Llm,
    line: &PreparedLine<'_>,
    reply: Option<&str>,
    other_sources: Option<(&BatchLiterals<'_>, usize)>,
    src: &str,
    tgt: &str,
    context: &str,
) -> (CheckedAnswer, bool) {
    let (answer, retried, _) = check_answer(
        llm,
        line,
        reply,
        other_sources,
        src,
        tgt,
        context,
        (None, &[], &[]),
        |_, _| (),
    );
    (answer, retried)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn check_answer(
    llm: &Llm,
    line: &PreparedLine<'_>,
    reply: Option<&str>,
    other_sources: Option<(&BatchLiterals<'_>, usize)>,
    src: &str,
    tgt: &str,
    context: &str,
    metadata: (Option<&str>, &[String], &[&str]),
    rejected: impl FnOnce(&str, Option<&str>),
) -> (CheckedAnswer, bool, usize) {
    // An answer with invalid markers must never reach the cache, even if
    // stripping the markers would leave text that passed the language check.
    let source = line.source();
    let boundaries = &line.boundaries;
    let language_evidence = |answer: &str| {
        without_kept_names(source, &boundaries.separated(source, answer), metadata.2)
    };
    let translation_ok = |answer: &str| {
        boundaries.safe(source, answer)
            && translation_ok_with_names(
                source,
                &boundaries.separated(source, answer),
                src,
                tgt,
                metadata.2,
            )
    };
    let leaks_metadata = |answer: &str| llm::echoes_speaker(source, answer, metadata.0, metadata.1);
    let leaked_metadata = reply.is_some_and(leaks_metadata);
    let wrapped = reply.is_some_and(crate::codes::is_request_wrapper);
    let copied_other_source = other_sources.is_some_and(|(literals, index)| {
        reply.is_some_and(|answer| literals.leaks(index, source, answer))
    });
    let garbage = reply.is_some_and(|answer| crate::codes::has_structural_garbage(source, answer));
    let result = reply
        .filter(|_| !wrapped && !copied_other_source && !leaked_metadata && !garbage)
        .and_then(|reply| line.restore_recorded(reply));
    let text = result.as_deref().unwrap_or_default();
    let echo = is_echo(source, text);
    let may_keep = || can_keep_unchanged(source, src, tgt, metadata.2);
    if source == text && boundaries.safe(source, text) && may_keep() {
        let answer = result.expect("accepted unchanged answer");
        return (CheckedAnswer::Kept(answer.text), false, answer.spaces);
    }
    if !echo && translation_ok(text) {
        let result = result.expect("accepted answer has text");
        return (CheckedAnswer::Translated(result.text), false, result.spaces);
    }

    // Re-ask one string with its context and name any remaining source text.
    let verdict = completeness(&language_evidence(text), src, tgt);
    let reason = || {
        if wrapped {
            "model echoed the translation request wrapper".to_string()
        } else if leaked_metadata {
            "model copied speaker or character metadata".to_string()
        } else if copied_other_source {
            "model copied text from another item in the batch".to_string()
        } else if garbage {
            "structural garbage".into()
        } else if reply.is_none() {
            "model returned no answer".to_string()
        } else if reply.is_some_and(|reply| crate::codes::display_text(reply).trim().is_empty()) {
            "model returned a blank answer".to_string()
        } else if result.is_none() {
            "numbered placeholders not preserved".to_string()
        } else if text.trim().is_empty() {
            "model returned a blank answer".to_string()
        } else if !boundaries.raw_ok(source, text) {
            "control codes not preserved after restoration".to_string()
        } else if looks_like_meta(source, text) {
            "model answered the request instead of translating".to_string()
        } else if verdict == "untranslated" {
            format!("source-language text remained (source: {src})")
        } else {
            "answer failed validation".to_string()
        }
    };
    if activity::session().is_some() {
        let initial_reason = if garbage {
            reason()
        } else if echo {
            "model returned the source unchanged".into()
        } else if verdict == "partial" {
            "some source-language text remained".into()
        } else if let Some(reply) = reply {
            let missing: Vec<_> = line
                .tokens
                .iter()
                .enumerate()
                .filter(|(index, _)| !reply.contains(&format!("§{}§", index + 1)))
                .map(|(_, code)| code.as_str())
                .collect();
            if !wrapped
                && !copied_other_source
                && !leaked_metadata
                && result.is_none()
                && !missing.is_empty()
            {
                format!("missing placeholder(s): {}", missing.join(", "))
            } else {
                reason()
            }
        } else {
            "model returned no answer".into()
        };
        rejected(&initial_reason, result.as_deref().or(reply));
    }
    let mut context = if wrapped || copied_other_source {
        String::new()
    } else {
        llm.retry_context(context).to_string()
    };
    if echo || matches!(verdict, "untranslated" | "partial") {
        if !context.is_empty() {
            context.push_str("  ");
        }
        context.push_str(NO_FOREIGN_NOTE);
    }
    if !leaked_metadata {
        if let Some(speaker) = metadata.0 {
            context.push_str(&format!("\nSpeaker (context only): {speaker}"));
        }
        if !metadata.1.is_empty() {
            context.push_str(&format!(
                "\nCharacters (context only): {}",
                metadata.1.join(", ")
            ));
        }
    }
    let ctx_arg = (!context.is_empty()).then_some(context.as_str());
    let mut rechecked_echo = echo;
    let retry_failure = |error| {
        let answer = match error {
            llm::SingleFailure::Refused => CheckedAnswer::Refused,
            llm::SingleFailure::Repeated => CheckedAnswer::Failed("model repeated itself".into()),
            llm::SingleFailure::StructuralGarbage => {
                CheckedAnswer::Failed("structural garbage".into())
            }
        };
        (answer, true, 0)
    };
    llm.take_rejected_numbered();
    let attempt = if echo {
        llm.recheck_echo(line.core(), src, tgt, ctx_arg, boundaries)
    } else {
        llm.translate_single_with_boundaries(
            line.core(),
            src,
            tgt,
            ctx_arg,
            reply.is_none(),
            boundaries,
        )
    };
    let answer = match attempt {
        Ok(answer) => answer,
        Err(error) => return retry_failure(error),
    };
    let rejected_numbered = llm.take_rejected_numbered();
    let mut retried = answer.and_then(|answer| line.restore_result(answer));
    // Every ladder attempt lost or broke a code: the only failure the
    // recovery steps below may handle.
    let codes_lost = retried.is_none();
    if !echo
        && retried
            .as_deref()
            .is_some_and(|answer| is_echo(source, answer))
    {
        rechecked_echo = true;
        let note = format!("{context}  {NO_FOREIGN_NOTE}");
        let answer = match llm.recheck_echo(line.core(), src, tgt, Some(&note), boundaries) {
            Ok(answer) => answer,
            Err(error) => return retry_failure(error),
        };
        retried = answer.and_then(|answer| line.restore_result(answer));
    }
    let retried = retried.filter(|answer| {
        !leaks_metadata(answer)
            && !other_sources
                .is_some_and(|(literals, index)| literals.leaks_source(index, source, answer))
    });
    if let Some(answer) = &retried {
        if rechecked_echo && answer.text == source && boundaries.safe(source, answer) && may_keep()
        {
            llm.note_accepted_single_length();
            return (
                CheckedAnswer::Kept(answer.text.clone()),
                true,
                answer.spaces,
            );
        }
        if !is_echo(source, answer) && translation_ok(answer) {
            llm.note_accepted_single_length();
            return (
                CheckedAnswer::Translated(answer.text.clone()),
                true,
                answer.spaces,
            );
        }
    }
    // Of the safe partials, keep the one with the least source-script text.
    if let Some(best) = [result.as_ref(), retried.as_ref()]
        .into_iter()
        .flatten()
        .filter(|answer| answer.text != source && boundaries.safe(source, answer))
        .filter(|answer| completeness(&language_evidence(answer), src, tgt) == "partial")
        .min_by_key(|answer| leftover_count(&language_evidence(answer), src, tgt))
    {
        return (CheckedAnswer::Partial(best.text.clone()), true, best.spaces);
    }
    if codes_lost {
        let acceptable = |answer: &crate::codes::Restored| {
            !crate::codes::is_request_wrapper(answer)
                && !leaks_metadata(answer)
                && !other_sources
                    .is_some_and(|(literals, index)| literals.leaks_source(index, source, answer))
                && !is_echo(source, answer)
                && translation_ok(answer)
        };
        // 1. Strict repair of one malformed marker in a reply already given.
        let batch_reply = reply.filter(|_| !wrapped && !copied_other_source && !leaked_metadata);
        let repaired = batch_reply
            .into_iter()
            .chain(rejected_numbered.iter().map(String::as_str))
            .filter_map(|text| crate::codes::repair_one_marker(text, line.tokens.len()))
            .filter_map(|text| line.restore_recorded(&text))
            .find(|answer| acceptable(answer));
        // 2. One more request with adjacent wait codes behind one marker.
        // 3. Then one with non-movable edge codes kept out of the request.
        let ask = |line: &crate::codes::PreparedLine<'_>, require_groups| {
            llm.translate_single_recovery(
                line.core(),
                src,
                tgt,
                ctx_arg,
                reply.is_none(),
                boundaries,
                require_groups,
            )
            .and_then(|answer| line.restore_result(answer))
            .filter(|answer| acceptable(answer))
        };
        let recovered = repaired
            .or_else(|| ask(line, true))
            .or_else(|| ask(&line.with_extended_edges()?, false));
        if let Some(answer) = recovered {
            llm.note_accepted_single_length();
            return (CheckedAnswer::Translated(answer.text), true, answer.spaces);
        }
    }
    let final_reason = if retried.as_deref().is_some_and(|answer| {
        crate::codes::has_structural_garbage(source, &boundaries.separated(source, answer))
    }) {
        "structural garbage".into()
    } else if echo
        || retried
            .as_deref()
            .is_some_and(|answer| is_echo(source, answer))
    {
        "model returned translatable source unchanged".into()
    } else {
        reason()
    };
    (CheckedAnswer::Failed(final_reason), true, 0)
}

fn activity_locations<'a>(ex: &'a Extraction<'_>) -> HashMap<&'a str, Vec<Location>> {
    let location = |file: &str, path: String, script_offset| Location {
        file: file.into(),
        path,
        script_offset,
    };
    let mut locations: HashMap<&str, Vec<Location>> = HashMap::new();
    for (file, path, text) in &ex.locations {
        locations.entry(text).or_default().push(location(
            file,
            extract::format_location(path, None),
            None,
        ));
    }
    for literal in &ex.script_lits {
        locations.entry(&literal.value).or_default().push(location(
            &literal.relfile,
            literal.location(),
            literal.command.is_none().then_some(literal.start),
        ));
    }
    locations
}

fn emit_translation(
    game: Option<&GameRef>,
    locations: &[Location],
    source: &str,
    translation: Option<&str>,
    result: TranslationResult,
) {
    for location in locations {
        activity::emit(game, || {
            ActivityKind::Translation(Translation {
                location: location.clone(),
                source: source.into(),
                translation: translation.map(str::to_owned),
                result: result.clone(),
            })
        });
    }
}

/// Which strings a run asks the endpoint about, by index into the game's unique
/// string list.
///
/// `again == false` is the gap-filling run it has always been: everything the
/// cache cannot answer. `again == true` is the mirror, and the point is the
/// already-answered half — a game whose first pass ran on a small model reads
/// differently in the next chapter, and the only way to lift it is to ask again.
/// The gaps ride along: an improvement pass over a game nobody would call
/// finished would leave whole maps in the source language while it polished the
/// lines that were already fine. A reviewed entry stays out of the
/// run so a rewrite cannot silently replace work a person signed off on.
fn select_pending(usable: &[bool], reviewed: &[bool], again: bool) -> Vec<usize> {
    usable
        .iter()
        .zip(reviewed.iter())
        .enumerate()
        .filter(|(_, (u, r))| !**r && (again || !**u))
        .map(|(i, _)| i)
        .collect()
}

/// The name `cache::note_game` records a game under: its folder name, which is
/// what `rpgmrt library` lists and what a person types into `rpgmrt inject`.
/// Both ends have to build the same string or the "already translated" badge in
/// the library list never lights up.
fn needs_character_refresh(
    cache: &TranslationCache,
    line: &Line<'_>,
    changed: Option<chrono::DateTime<chrono::FixedOffset>>,
    different_speaker: bool,
    terms: &[&str],
) -> bool {
    let local = cache
        .has_overrides()
        .then(|| cache.override_at(&line.key, line.source))
        .flatten();
    let pair = (cache.source_lang.as_str(), cache.target_lang.as_str());
    let invalid_local_keep = local.is_some_and(|(answer, meta)| {
        meta.get("kept").and_then(Value::as_bool) == Some(true)
            && (answer != line.source || !can_keep_unchanged(line.source, pair.0, pair.1, terms))
    });
    if !invalid_local_keep && changed.is_none() && !different_speaker {
        return false;
    }
    let protected = |(_, meta): (&str, &Map<String, Value>)| {
        meta.get("reviewed").and_then(Value::as_bool) == Some(true)
            || meta.get("manual").and_then(Value::as_bool) == Some(true)
            || meta.get("pass").and_then(Value::as_str) == Some("manual")
    };
    if local.is_some_and(protected) || cache.get_with_meta(line.source).is_some_and(protected) {
        return false;
    }
    invalid_local_keep
        || !local.is_some_and(|(answer, meta)| {
            assess_with(
                Some((answer, meta)),
                line.source,
                &crate::codes::EscapeBoundaries::default(),
                pair,
                terms,
            )
            .0 && changed.is_none_or(|changed| {
                meta.get("time")
                    .and_then(Value::as_str)
                    .and_then(|time| chrono::DateTime::parse_from_rfc3339(time).ok())
                    .is_some_and(|time| time >= changed)
            })
        })
}

struct SceneBatch<'a> {
    texts: Vec<String>,
    lines: Vec<Option<&'a Line<'a>>>,
    local: Vec<bool>,
    contexts: Vec<String>,
    priority: bool,
    /// Every line of the scene is a name field.
    names: bool,
    /// The kind of scene the lines come from ("Conversation",
    /// "Items · description"); `None` for runtime and plugin text.
    group: Option<&'a str>,
    /// Each line's file, for the play-order rank; `None` for runtime text.
    files: Vec<Option<&'a str>>,
    /// Each line's scene index, for promotion while the game is played.
    scenes: Vec<Option<usize>>,
}

impl SceneBatch<'_> {
    /// The first line's file: the batch's place in play order.
    fn file(&self) -> Option<&str> {
        self.files.first().copied().flatten()
    }

    /// The maps the batch's lines come from, in order, without repeats.
    fn maps(&self) -> Vec<usize> {
        let mut maps = Vec::new();
        for map in self
            .files
            .iter()
            .flatten()
            .filter_map(|file| crate::engine::mvmz::play_events::map_of(file))
        {
            if !maps.contains(&map) {
                maps.push(map);
            }
        }
        maps
    }

    /// Split off the first `count` lines as their own batch.
    fn split_front(&mut self, count: usize) -> Self {
        let mut rest = self.split_off(count);
        std::mem::swap(self, &mut rest);
        rest
    }

    fn split_off(&mut self, at: usize) -> Self {
        Self {
            texts: self.texts.split_off(at),
            lines: self.lines.split_off(at),
            local: self.local.split_off(at),
            contexts: if self.contexts.is_empty() {
                Vec::new()
            } else {
                self.contexts.split_off(at)
            },
            priority: self.priority,
            names: self.names,
            group: self.group,
            files: self.files.split_off(at),
            scenes: self.scenes.split_off(at),
        }
    }

    fn append(&mut self, other: Self) {
        self.texts.extend(other.texts);
        self.lines.extend(other.lines);
        self.local.extend(other.local);
        self.contexts.extend(other.contexts);
        self.files.extend(other.files);
        self.scenes.extend(other.scenes);
    }
}

/// The largest batch that shares a request with its neighbours. A
/// conversation of four or more lines topped up with unrelated lines scored
/// about one MetricX point worse in the reference check; one- to
/// three-line scenes and scene tails packed together stayed within noise.
const JOIN_MAX_LINES: usize = 3;

/// Pack consecutive small batches of the same kind into full requests.
///
/// Scenes are batched one at a time, so a game with many one-line events,
/// small database rows or scenes a few lines past the limit sent most
/// requests with only a line or two. Here a batch of at most
/// [`JOIN_MAX_LINES`] lines moves its leading lines into the free room of
/// the request before it when that request was also opened by a small batch,
/// both are the same kind
/// (`kind`), both carry adjacency context or neither does, and the line
/// reads no name or term that request writes: its prompt must still see
/// those answers (`reads`). Lines keep their order, so the dispatch order and
/// the play order stay as they were.
fn fill_batches<'a, K: PartialEq>(
    batches: Vec<SceneBatch<'a>>,
    limits: (usize, usize),
    kind: impl Fn(&SceneBatch<'a>) -> K,
    reads: impl Fn(&SceneBatch<'a>, usize) -> HashSet<String>,
) -> Vec<SceneBatch<'a>> {
    struct Open<'a, K> {
        batch: SceneBatch<'a>,
        kind: K,
        writes: HashSet<String>,
        chars: usize,
        /// Opened by a small piece, so other small pieces may join it.
        small: bool,
    }
    let mut packed: Vec<Open<'a, K>> = Vec::new();
    for batch in batches {
        let key = kind(&batch);
        let small = batch.texts.len() <= JOIN_MAX_LINES;
        let rows: Vec<_> = (0..batch.texts.len())
            .map(|idx| {
                let write = (!batch.local[idx]).then(|| batch.texts[idx].clone());
                (batch.texts[idx].chars().count(), write, reads(&batch, idx))
            })
            .collect();
        // How many leading lines fit the open request.
        let mut take = 0;
        if let Some(open) = packed.last().filter(|open| {
            small
                && open.small
                && open.kind == key
                && open.batch.contexts.is_empty() == batch.contexts.is_empty()
        }) {
            let mut chars = open.chars;
            let mut writes = open.writes.clone();
            for (count, write, reads) in &rows {
                if open.batch.texts.len() + take >= limits.0
                    || chars + count > limits.1
                    || !reads.is_disjoint(&writes)
                {
                    break;
                }
                chars += count;
                writes.extend(write.clone());
                take += 1;
            }
        }
        let mut rest = batch;
        let mut rows = rows.into_iter();
        if take > 0 {
            let head = rest.split_front(take);
            let open = packed.last_mut().expect("open request");
            for (count, write, _) in rows.by_ref().take(take) {
                open.chars += count;
                open.writes.extend(write);
            }
            open.batch.append(head);
        }
        if !rest.texts.is_empty() {
            let mut writes = HashSet::new();
            let mut chars = 0;
            for (count, write, _) in rows {
                chars += count;
                writes.extend(write);
            }
            packed.push(Open {
                batch: rest,
                kind: key,
                writes,
                chars,
                small,
            });
        }
    }
    packed.into_iter().map(|open| open.batch).collect()
}

/// The scene kinds whose lines may share a request. Dialogue joins dialogue;
/// a database field or menu term joins only its own field: item
/// descriptions asked beside dialogue scored worse in the reference check.
fn join_group(kind: &str) -> &str {
    match kind {
        "Conversation" | "Common event" | "Plugin dialogue" => "dialogue",
        other => other,
    }
}

fn scene_batches<'a>(
    scenes: &'a [Scene<'a>],
    pending: &[String],
    stale: &HashSet<&str>,
    ordinary: &HashSet<&str>,
    priority: &HashSet<&str>,
    limits: (usize, usize),
    with_adjacency: bool,
) -> Vec<SceneBatch<'a>> {
    let mut batches = Vec::new();
    let eligible: HashSet<_> = pending.iter().map(String::as_str).collect();
    let mut shared: HashSet<_> = eligible.intersection(ordinary).copied().collect();
    // Cache names before dialogue wherever the scanner offers a name field.
    // Keep the engine order within both sets and within every scene.
    let mut ordered: Vec<_> = scenes.iter().enumerate().collect();
    ordered.sort_by_key(|(_, scene)| !scene.lines.iter().all(|line| line.name));
    let mut local_sources = HashSet::new();
    for (scene_index, scene) in ordered {
        let names = scene.lines.iter().all(|line| line.name);
        let file = scene.lines.first().map(|line| line.file);
        let rows: Vec<_> = scene
            .lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let local = stale.contains(line.key.as_str()) && eligible.contains(line.source);
                if local {
                    local_sources.insert(line.source);
                }
                (local || shared.remove(line.source)).then_some((index, line, local))
            })
            .collect();
        let adjacent: Vec<_> = if with_adjacency && !rows.is_empty() {
            scene
                .lines
                .iter()
                .map(|line| line.source.to_owned())
                .collect()
        } else {
            Vec::new()
        };
        let (first, rest): (Vec<_>, Vec<_>) = rows
            .into_iter()
            .partition(|(_, line, _)| priority.contains(line.source));
        for (rows, priority) in [(first, true), (rest, false)] {
            let text: Vec<_> = rows
                .iter()
                .map(|(_, line, _)| line.source.to_owned())
                .collect();
            let mut offset = 0;
            for texts in make_batches(&text, limits.0, limits.1) {
                let rows = &rows[offset..offset + texts.len()];
                offset += texts.len();
                batches.push(SceneBatch {
                    texts,
                    lines: rows.iter().map(|(_, line, _)| Some(*line)).collect(),
                    local: rows.iter().map(|(_, _, local)| *local).collect(),
                    contexts: if adjacent.is_empty() {
                        Vec::new()
                    } else {
                        rows.iter()
                            .map(|(index, _, _)| adjacency_context(&adjacent, *index))
                            .collect()
                    },
                    priority,
                    names,
                    group: Some(scene.kind.as_str()),
                    files: vec![file; rows.len()],
                    scenes: vec![Some(scene_index); rows.len()],
                });
            }
        }
    }
    // Runtime discoveries have no proven scene, so they get singleton requests.
    batches.extend(
        pending
            .iter()
            .filter(|text| shared.contains(text.as_str()) && !local_sources.contains(text.as_str()))
            .map(|text| SceneBatch {
                lines: vec![None],
                local: vec![false],
                contexts: Vec::new(),
                priority: priority.contains(text.as_str()),
                names: false,
                group: None,
                files: vec![None],
                scenes: vec![None],
                texts: vec![text.clone()],
            }),
    );
    batches.sort_by_key(|batch| !batch.priority);
    batches
}

struct BatchDependencies<'a> {
    writes: HashSet<&'a str>,
    reads: HashSet<&'a str>,
    terms: Vec<&'a str>,
}

impl<'a> BatchDependencies<'a> {
    fn new(
        batch: &'a SceneBatch<'_>,
        characters: &'a characters::Index,
        glossary: &'a [String],
    ) -> Self {
        let terms: Vec<_> = glossary
            .iter()
            .filter(|term| {
                batch
                    .texts
                    .iter()
                    .any(|source| source != *term && source.contains(term.as_str()))
            })
            .map(String::as_str)
            .collect();
        let mut reads: HashSet<_> = terms.iter().copied().collect();
        for idx in 0..batch.texts.len() {
            reads.extend(Self::line_names(batch, idx, characters));
        }
        Self {
            reads,
            terms,
            writes: batch
                .texts
                .iter()
                .zip(&batch.local)
                .filter_map(|(source, local)| (!local).then_some(source.as_str()))
                .collect(),
        }
    }

    /// The names and terms one line's prompt reads.
    fn line_reads(
        batch: &'a SceneBatch<'_>,
        idx: usize,
        characters: &'a characters::Index,
        glossary: &'a [String],
    ) -> HashSet<&'a str> {
        let source = &batch.texts[idx];
        glossary
            .iter()
            .filter(|term| source != *term && source.contains(term.as_str()))
            .map(String::as_str)
            .chain(Self::line_names(batch, idx, characters))
            .collect()
    }

    fn line_names(
        batch: &'a SceneBatch<'_>,
        idx: usize,
        characters: &'a characters::Index,
    ) -> impl Iterator<Item = &'a str> {
        let line = batch.lines[idx];
        let names = line
            .into_iter()
            .flat_map(|line| characters.names(&line.key))
            .map(String::as_str);
        let speaker = line
            .filter(|line| !line.name)
            .and_then(|line| line.speaker.as_ref())
            .and_then(|speaker| speaker.name.as_deref());
        names.chain(speaker)
    }
}

fn dependency_window<'a, 'b: 'a>(
    batches: impl IntoIterator<Item = &'a BatchDependencies<'b>>,
    width: usize,
) -> usize {
    let mut writes = HashSet::new();
    batches
        .into_iter()
        .take(width)
        .take_while(|batch| {
            if !batch.reads.is_disjoint(&writes) {
                return false;
            }
            writes.extend(batch.writes.iter().copied());
            true
        })
        .count()
}

struct BatchPrompt {
    speakers: Vec<Option<String>>,
    header: Vec<String>,
    row_headers: Vec<Vec<String>>,
    glossary: Vec<(String, String)>,
}

impl BatchPrompt {
    fn new(
        scene_batch: &SceneBatch<'_>,
        characters: &characters::Index,
        cache: &TranslationCache,
        terms: &[&str],
    ) -> Self {
        let speakers: Vec<_> = scene_batch
            .lines
            .iter()
            .map(|line| {
                let line = line.filter(|line| !line.name)?;
                let name = line.speaker.as_ref()?.name.as_deref()?;
                Some(characters.target_name(name, cache).to_owned())
            })
            .collect();
        let header = characters.header(
            scene_batch
                .lines
                .iter()
                .flatten()
                .map(|line| line.key.as_str()),
            cache,
        );
        let glossary: Vec<_> = terms
            .iter()
            .map(|&source| {
                let target = characters
                    .explicit_name(source, cache)
                    .or_else(|| cache.get(source))
                    .unwrap_or_default();
                (source.to_owned(), target.to_owned())
            })
            .collect();

        let row_headers = scene_batch
            .lines
            .iter()
            .map(|line| characters.header(line.map(|line| line.key.as_str()), cache))
            .collect();
        Self {
            speakers,
            header,
            row_headers,
            glossary,
        }
    }
}

enum BatchLocation<'a> {
    Borrowed(&'a [Location]),
    Scene(Location),
}

impl BatchLocation<'_> {
    fn as_slice(&self) -> &[Location] {
        match self {
            Self::Scene(location) => std::slice::from_ref(location),
            Self::Borrowed(locations) => locations,
        }
    }
}

struct BatchContext<'a> {
    escape_scopes: &'a extract::EscapeScopes,
    src: &'a str,
    tgt: &'a str,
    kept_names: &'a [&'a str],
    locations: Option<&'a HashMap<&'a str, Vec<Location>>>,
    runtime_location: &'a Location,
    /// The game title when it is asked without an extracted location
    /// (a `package.json` title), so Activity does not call it runtime text.
    title: Option<(&'a str, &'a Location)>,
    /// Lines with no file location; answers must suit a drawn line.
    runtime: &'a BTreeSet<String>,
    /// The lookahead pass's lines, reported as plugin text.
    lookahead: &'a BTreeSet<String>,
    lookahead_location: &'a Location,
    game: Option<&'a GameRef>,
}

struct BatchResult {
    answers: Vec<(CheckedAnswer, bool, usize)>,
    first_reply_code_lines: usize,
    first_reply_code_ok: usize,
}

impl BatchContext<'_> {
    fn location(&self, batch: &SceneBatch<'_>, idx: usize) -> Option<BatchLocation<'_>> {
        let locations = self.locations?;
        if batch.local[idx] {
            return Some(BatchLocation::Scene(
                batch.lines[idx].expect("scene line").location(),
            ));
        }
        let text = batch.texts[idx].as_str();
        Some(BatchLocation::Borrowed(locations.get(text).map_or_else(
            || match self.title {
                Some((title, location)) if title == text => std::slice::from_ref(location),
                _ if self.lookahead.contains(text) => std::slice::from_ref(self.lookahead_location),
                _ => std::slice::from_ref(self.runtime_location),
            },
            Vec::as_slice,
        )))
    }

    fn translate(
        &self,
        scene_batch: &SceneBatch<'_>,
        llm: &Llm,
        prompt: BatchPrompt,
        ctl: &Ctl,
    ) -> BatchResult {
        use crate::engine::mvmz::textfit;
        let batch = &scene_batch.texts;
        let BatchPrompt {
            speakers,
            header,
            row_headers,
            glossary,
        } = prompt;
        let items: Vec<_> = batch
            .iter()
            .map(|s| llm.prepare_line_with_boundaries(s, self.escape_scopes.for_source(s).clone()))
            .collect();
        let masked_list: Vec<_> = items.iter().map(|line| line.masked.clone()).collect();
        llm.record_lab_batch(batch, &scene_batch.contexts);

        let first_request = llm.translate_scene(
            &masked_list,
            self.src,
            self.tgt,
            Some(&scene_batch.contexts),
            &glossary,
            &[],
            ScenePrompt {
                speakers: &speakers,
                characters: &header,
            },
            0,
        );
        let first = llm.take_first_batch_reply();
        let mut first_reply_code_lines = 0;
        let mut first_reply_code_ok = 0;
        for (idx, line) in items
            .iter()
            .enumerate()
            .filter(|(_, line)| !crate::codes::code_tokens(line.source()).is_empty())
        {
            first_reply_code_lines += 1;
            if first
                .as_ref()
                .and_then(|first| first.answers.get(idx))
                .and_then(|reply| line.restore(reply))
                .is_some()
            {
                first_reply_code_ok += 1;
            }
        }
        let results: Vec<anyhow::Result<Option<String>>> = match first_request {
            Ok(results) => results,
            Err(error) if error.is::<ServiceRefusal>() && batch.len() > 1 => {
                llm::wire("The service refused the batch. Checking each line separately.");
                masked_list
                    .iter()
                    .enumerate()
                    .map(|(idx, masked)| {
                        if ctl.cancelled() {
                            anyhow::bail!("translation cancelled");
                        }
                        let header = &row_headers[idx];
                        let answers = llm.translate_scene(
                            std::slice::from_ref(masked),
                            self.src,
                            self.tgt,
                            scene_batch.contexts.get(idx).map(std::slice::from_ref),
                            &glossary,
                            &[],
                            ScenePrompt {
                                speakers: &speakers[idx..=idx],
                                characters: header,
                            },
                            0,
                        )?;
                        answers.into_iter().next().unwrap_or(Ok(None))
                    })
                    .collect::<Vec<_>>()
            }
            Err(error) => {
                let refused = error.is::<ServiceRefusal>();
                let reason = error.to_string();
                if !refused && self.locations.is_some() {
                    activity::problem(
                        self.game,
                        Severity::Error,
                        &reason,
                        "leaving this batch for the next Translate",
                    );
                }
                (0..batch.len())
                    .map(|_| {
                        if refused {
                            Err(ServiceRefusal.into())
                        } else {
                            Err(anyhow::anyhow!("{reason}"))
                        }
                    })
                    .collect()
            }
        };
        let other_sources = BatchLiterals::new(batch).with_answers(
            results
                .iter()
                .map(|reply| reply.as_ref().ok().and_then(|answer| answer.as_deref())),
        );

        let answers = items
            .iter()
            .enumerate()
            .map(|(idx, line)| {
                let s = &batch[idx];
                let location = self.location(scene_batch, idx);
                let (answer, retried, spaces) = match results.get(idx) {
                    Some(Err(error)) if error.is::<ServiceRefusal>() => {
                        (CheckedAnswer::Refused, false, 0)
                    }
                    Some(Err(error)) => (CheckedAnswer::Failed(error.to_string()), false, 0),
                    reply => check_answer(
                        llm,
                        line,
                        reply
                            .and_then(|reply| reply.as_ref().ok())
                            .and_then(|reply| reply.as_deref()),
                        Some((&other_sources, idx)),
                        self.src,
                        self.tgt,
                        scene_batch.contexts.get(idx).map_or("", String::as_str),
                        (speakers[idx].as_deref(), &header, self.kept_names),
                        |reason, answer| {
                            if let Some(location) = &location {
                                for location in location.as_slice() {
                                    activity::emit(self.game, || {
                                        ActivityKind::Problem(Problem {
                                            severity: Severity::Warning,
                                            detail: reason.into(),
                                            next: "re-asking the line alone".into(),
                                            line: Some(RejectedLine {
                                                source: s.clone(),
                                                answer: answer.map(str::to_owned),
                                                location: location.clone(),
                                            }),
                                        })
                                    });
                                }
                            }
                        },
                    ),
                };
                let answer = if self.runtime.contains(s) {
                    match answer {
                        CheckedAnswer::Translated(ref text) | CheckedAnswer::Partial(ref text)
                            if !textfit::runtime_answer(s, text) =>
                        {
                            CheckedAnswer::Failed(
                                "answer changed the display format or live values".into(),
                            )
                        }
                        // The monitor already identified this text as source language.
                        CheckedAnswer::Kept(_) => {
                            CheckedAnswer::Failed("model kept the observed source text".into())
                        }
                        answer => answer,
                    }
                } else {
                    answer
                };

                (answer, retried, spaces)
            })
            .collect();
        BatchResult {
            answers,
            first_reply_code_lines,
            first_reply_code_ok,
        }
    }
}

pub fn folder_name(g: &Game) -> String {
    g.path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| g.path.display().to_string())
}

/// Note that this language pair now covers `g`, without letting the bookkeeping
/// fail the job it describes: the list answers "does this game have translated
/// content?", and a lost line in it is worth far less than a run whose answers
/// are already on disk.
///
/// `cache::note_game` wants the folder name — the same string the library lists
/// and the CLI takes as its path argument, so both ends build it from
/// [`folder_name`] and cannot drift apart.
pub fn note_game(src: &str, tgt: &str, g: &Game, log: &mut dyn FnMut(&str)) {
    if let Err(e) = crate::cache::note_game(src, tgt, &folder_name(g)) {
        log(&format!(
            "  (could not record this game in the pair's game list: {e})"
        ));
    }
}

/// Translate was pressed on `g` for this pair: the game belongs
/// under Translated from now on, even if the run stops before its first
/// answer. The mark lives in the pair's game list, so Clear translations
/// removes it with the cache. The start time only orders the list.
pub(crate) fn mark_started(src: &str, tgt: &str, g: &Game, log: &mut dyn FnMut(&str)) {
    note_game(src, tgt, g, log);
    let summaries = crate::library::scan_summary::directory();
    if let Err(e) = crate::library::scan_summary::note_started(&summaries, &g.path) {
        log(&format!(
            "  (could not record when this game was started: {e:#})"
        ));
    }
}

/// The game title as the Library shows it, if it is worth asking for: empty
/// titles, titles made only of codes, and the folder name detection falls
/// back to when a game names no title are skipped.
fn askable_title(g: &Game) -> Option<&str> {
    let title = g.title.trim();
    (!title.is_empty()
        && g.title != folder_name(g)
        && crate::rpgmaker::has_letter(&crate::codes::display_text(title)))
    .then_some(g.title.as_str())
}

pub fn translate_game(
    g: &Game,
    cfg: &mut Map<String, Value>,
    scancfg: &dyn ScanCfg,
    limit: Option<usize>,
    again: bool,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<Stats> {
    translate_game_ctl(g, cfg, scancfg, limit, again, log, &Ctl::silent())
}

/// Translate the game, or re-translate it.
///
/// `again` selects the strings that already have a usable answer instead of
/// the ones that have none (see [`select_pending`]); everything after the
/// selection is the same run, including the flush on cancel.
pub fn translate_game_ctl(
    g: &Game,
    cfg: &mut Map<String, Value>,
    scancfg: &dyn ScanCfg,
    limit: Option<usize>,
    again: bool,
    log: &mut dyn FnMut(&str),
    ctl: &Ctl,
) -> anyhow::Result<Stats> {
    translate_game_with(g, cfg, scancfg, limit, again, log, ctl, None, None)
}

/// Use the managed translation pipeline and recovery ladder against a
/// benchmark's verified local server.
pub struct LabExecution {
    pub slots: usize,
    pub fixed_seed: Option<u32>,
}

/// A managed replay's outcome and every scene batch it sent, in order.
pub struct LabOutcome {
    pub stats: Stats,
    pub batches: Vec<crate::llm::LabBatch>,
}

pub fn translate_game_with_lab_profile(
    g: &Game,
    cfg: &mut Map<String, Value>,
    endpoint: &str,
    model: &str,
    profile: &'static PromptProfile,
    execution: &LabExecution,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<LabOutcome> {
    anyhow::ensure!(
        (1..=64).contains(&execution.slots),
        "invalid lab slot count"
    );
    anyhow::ensure!(
        execution.fixed_seed.is_none() || execution.slots == 1,
        "fixed managed replays require one slot"
    );
    let scancfg = crate::flow::scan_cfg(cfg, g)?;
    let batches = crate::llm::LabBatchLog::default();
    let mut connect = |cfg: &Map<String, Value>, log: &mut dyn FnMut(&str)| {
        let mut llm = Llm::with_prompt_profile(cfg, endpoint, model, profile, log)?;
        llm.set_lab_dispatch(execution.slots, execution.fixed_seed);
        llm.set_lab_batch_log(batches.clone());
        Ok(llm)
    };
    let stats = translate_game_managed_lazy(
        g,
        cfg,
        scancfg.as_ref(),
        None,
        false,
        log,
        &Ctl::silent(),
        profile,
        &mut connect,
        None,
    )?;
    let batches = std::mem::take(
        &mut *batches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    Ok(LabOutcome { stats, batches })
}

type ManagedConnect<'a> =
    dyn FnMut(&Map<String, Value>, &mut dyn FnMut(&str)) -> anyhow::Result<Llm> + 'a;

pub(crate) fn connect_managed(
    cfg: &Map<String, Value>,
    model: &ManagedModel,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<Llm> {
    let llm = Llm::new_managed(cfg, model, log)?;
    let (name, _, device) = model.activity_identity();
    log(&format!("Using {name} on {device}"));
    llm.emit_translator_identity(Some(model));
    Ok(llm)
}

pub(crate) type CharacterJudge<'a> =
    dyn FnMut(&mut dyn FnMut(&str)) -> anyhow::Result<Option<Llm>> + 'a;

struct ManagedTranslation<'a> {
    profile: &'static PromptProfile,
    connect: &'a mut ManagedConnect<'a>,
    judge: Option<&'a mut CharacterJudge<'a>>,
}

/// Defer loading weights until the scan actually needs a model.
#[allow(clippy::too_many_arguments)]
pub(crate) fn translate_game_managed_lazy<'a>(
    g: &Game,
    cfg: &mut Map<String, Value>,
    scancfg: &dyn ScanCfg,
    limit: Option<usize>,
    again: bool,
    log: &mut dyn FnMut(&str),
    ctl: &Ctl,
    profile: &'static PromptProfile,
    connect: &'a mut ManagedConnect<'a>,
    judge: Option<&'a mut CharacterJudge<'a>>,
) -> anyhow::Result<Stats> {
    translate_game_with(
        g,
        cfg,
        scancfg,
        limit,
        again,
        log,
        ctl,
        Some(ManagedTranslation {
            profile,
            connect,
            judge,
        }),
        None,
    )
}

/// Translate only `only`, through the same scan, checks and recovery ladder as
/// a normal run. Auto fix uses it with the selected model for the lines the
/// player saw untranslated. A line in `only` that has gained a usable answer
/// in the meantime is not asked again, so an existing translation is never
/// replaced here.
pub(crate) fn translate_only<'a>(
    g: &Game,
    cfg: &mut Map<String, Value>,
    scancfg: &dyn ScanCfg,
    only: &HashSet<String>,
    log: &mut dyn FnMut(&str),
    ctl: &Ctl,
    managed: Option<(&'static PromptProfile, &'a mut ManagedConnect<'a>)>,
) -> anyhow::Result<Stats> {
    translate_game_with(
        g,
        cfg,
        scancfg,
        None,
        false,
        log,
        ctl,
        managed.map(|(profile, connect)| ManagedTranslation {
            profile,
            connect,
            judge: None,
        }),
        Some(only),
    )
}

#[allow(clippy::too_many_arguments)]
fn translate_game_with(
    g: &Game,
    cfg: &mut Map<String, Value>,
    scancfg: &dyn ScanCfg,
    limit: Option<usize>,
    again: bool,
    log: &mut dyn FnMut(&str),
    ctl: &Ctl,
    managed: Option<ManagedTranslation<'_>>,
    only: Option<&HashSet<String>>,
) -> anyhow::Result<Stats> {
    let game = activity::session().map(|_| GameRef::from(g));
    activity::for_game(game.as_ref(), || {
        let result = translate_game_inner(
            g,
            cfg,
            scancfg,
            limit,
            again,
            log,
            ctl,
            managed,
            game.as_ref(),
            only,
        );
        if let (Some(game), Err(err)) = (&game, &result) {
            activity::problem(
                Some(game),
                Severity::Error,
                &format!("{err:#}"),
                "ending the translation run",
            );
        }
        result
    })
}

/// Read the original game, with the scan's telemetry.
fn extract_logged<'a>(
    g: &Game,
    scancfg: &dyn ScanCfg,
    assets: &'a dyn crate::engine::AssetIndex,
    ctl: &Ctl,
) -> anyhow::Result<Extraction<'a>> {
    let t0 = Instant::now();
    let gpath = g.path.display().to_string();
    match extract::extract_with_progress(
        g,
        scancfg,
        assets,
        Some(&mut |st| {
            // The bar means "data files read" while the game is being scanned and
            // "batches asked" from the moment there are batches; the stage line is
            // what tells the two apart, and both ride the same done/total.
            ctl.set_progress(st.done, st.total);
        }),
    ) {
        Ok(ex) => {
            log_pipeline_event(
                "game_extract",
                Some(&gpath),
                Some(&g.title),
                Some(&g.engine),
                Some(json!({"total_count": ex.total(), "unique_count": ex.unique.len()})),
                Some(t0.elapsed().as_secs_f64()),
                true,
                None,
            );
            Ok(ex)
        }
        Err(e) => {
            log_pipeline_event(
                "game_extract",
                Some(&gpath),
                Some(&g.title),
                Some(&g.engine),
                None,
                Some(t0.elapsed().as_secs_f64()),
                false,
                Some(&e.to_string()),
            );
            log_error(
                "ExtractionError",
                &e.to_string(),
                Some(&gpath),
                Some(&g.title),
                "extract",
                None,
            );
            Err(e)
        }
    }
}

/// The play session's scan, read once and reused by each Auto fix batch.
pub(crate) fn session_scan(
    g: &Game,
    cfg: &Map<String, Value>,
    ctl: &Ctl,
    memo: &scan_memo::ScanMemo,
) -> anyhow::Result<(std::sync::Arc<scan_memo::Scan>, bool)> {
    memo.get_or_scan(g, cfg, || {
        // The scan settings load the game's plugins; only a new scan needs them.
        let scancfg = crate::flow::scan_cfg(cfg, g)?;
        let assets = g.assets();
        extract_logged(g, scancfg.as_ref(), assets.as_ref(), ctl).map(|ex| ex.detached())
    })
}

/// The lookahead candidates of a session's scan that are not extracted
/// lines, computed once. Empty where the backstop does not run.
pub(crate) fn session_lookahead<'a>(
    g: &Game,
    cfg: &Map<String, Value>,
    scan: &'a scan_memo::Scan,
    (src, tgt): (&str, &str),
) -> &'a [crate::engine::mvmz::lookahead::Candidate] {
    if !crate::engine::mvmz::textfit::backstop_enabled(cfg)
        || src.is_empty()
        || !matches!(g.engine.as_str(), "MV" | "MZ")
    {
        return &[];
    }
    scan.lookahead(|| {
        let mut ex = scan.ex.detached();
        crate::engine::mvmz::boot_guard::add_diagnostic_candidates(g, tgt, &mut ex);
        let extracted: HashSet<_> = ex.unique.iter().map(String::as_str).collect();
        let assets = g.assets();
        crate::engine::mvmz::lookahead::candidates(
            g,
            (src, tgt),
            &|text| extracted.contains(text),
            assets.as_ref(),
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn translate_game_inner(
    g: &Game,
    cfg: &mut Map<String, Value>,
    scancfg: &dyn ScanCfg,
    limit: Option<usize>,
    again: bool,
    log: &mut dyn FnMut(&str),
    ctl: &Ctl,
    managed: Option<ManagedTranslation<'_>>,
    game: Option<&GameRef>,
    only: Option<&HashSet<String>>,
) -> anyhow::Result<Stats> {
    let _rate_limit_progress = llm::RateLimitProgress::install(ctl);
    let (managed_profile, mut managed_connect, judge) = match managed {
        Some(managed) => (Some(managed.profile), Some(managed.connect), managed.judge),
        None => (None, None, None),
    };
    let connect_seconds = std::cell::Cell::new(0.0);
    let mut connect = |log: &mut dyn FnMut(&str)| {
        let start = Instant::now();
        let result = if let Some(connect) = managed_connect.as_mut() {
            connect(cfg, log)
        } else {
            Llm::new(cfg, log).inspect(|llm| llm.emit_translator_identity(None))
        };
        if result.is_ok() {
            ctl.switched();
        }
        connect_seconds.set(connect_seconds.get() + start.elapsed().as_secs_f64());
        result
    };
    let session = telemetry::new_session();
    let _ = session;
    let gpath = g.path.display().to_string();
    if only.is_none() {
        // A stop during the scan must still leave the game started. Without a
        // known source yet, the pair is unknown until detection below.
        if let Ok(Some(src)) = crate::flow::game_source_language(cfg, None, &g.path) {
            let tgt = get_str(cfg, "target_language", "English")
                .trim()
                .to_string();
            if !crate::flow::same_language(&src, &tgt) {
                mark_started(&src, &tgt, g, log);
            }
        }
    }
    ctl.stage("scanning");
    log(&format!(
        "Scanning game: {}",
        crate::platform::shown_path(&g.path)
    ));
    let t0 = Instant::now();
    let assets = g.assets();
    // Auto fix reuses the play session's scan: the original game does not
    // change while it is played.
    let mut memo_scan = None;
    let mut ex = match ctl.scan.as_ref().filter(|_| only.is_some()) {
        Some(memo) => {
            // The batch checked the session's scan against the files just now.
            let (scan, reused) = match memo.current() {
                Some(scan) => (scan, true),
                None => session_scan(g, cfg, ctl, memo)?,
            };
            if reused {
                log("Scan reused from this play session");
            }
            let ex = scan.ex.detached();
            memo_scan = Some(scan);
            ex
        }
        None => extract_logged(g, scancfg, assets.as_ref(), ctl)?,
    };
    log(&format!(
        "Scan complete: {} strings in {} locations, {} unique",
        ex.total(),
        ex.stats.len(),
        ex.unique.len()
    ));
    let scan_seconds = t0.elapsed().as_secs_f64();
    let positions = ex.total();
    let scanned = |unique, already_translated, pending| {
        activity::emit(game, || {
            ActivityKind::App(AppEvent::ScanDone {
                positions,
                unique,
                already_translated: Some(already_translated),
                pending: Some(pending),
                seconds: scan_seconds,
            })
        })
    };
    // Honor an explicit or previously detected source before using any model.
    let mut src = crate::flow::game_source_language(cfg, None, &g.path)?.unwrap_or_default();
    let tgt = get_str(cfg, "target_language", "English")
        .trim()
        .to_string();
    let mut llm = None;
    if crate::flow::source_language(cfg, None).is_empty() && !ex.unique.is_empty() {
        ctl.stage("detecting source language");
        log("Detecting source language...");
        let sample = crate::scriptcheck::source_sample(&ex.unique);
        if let Some(source) = crate::scriptcheck::identify_source(&sample) {
            if source != src {
                crate::flow::save_detected_source(&g.path, &source)?;
                src = source;
            }
            log(&format!("Source: {src} (detected locally)"));
        } else if crate::scriptcheck::lang_scripts(&src).is_none() {
            use crate::flow::PICK_SOURCE;
            let translation_only = if let Some(profile) = managed_profile {
                profile.translation_only
            } else {
                config::get_bool(cfg, "endpoint_translation_only", false)
                    || runtime::endpoint_translation_only(get_str(cfg, "model", ""))?
            };
            anyhow::ensure!(!translation_only, "{PICK_SOURCE}");
            let created =
                connect(log).map_err(|error| anyhow::anyhow!("{PICK_SOURCE} {error:#}"))?;
            anyhow::ensure!(
                !runtime::endpoint_translation_only(&created.model)?,
                "{PICK_SOURCE}"
            );
            src = created
                .detect_language(&sample)
                .map_err(|error| anyhow::anyhow!("{PICK_SOURCE} {error:#}"))?;
            anyhow::ensure!(
                crate::scriptcheck::lang_scripts(&src).is_some(),
                "{PICK_SOURCE}"
            );
            crate::flow::save_detected_source(&g.path, &src)?;
            log(&format!("Source: {src} (detected by the chat model)"));
            llm = Some(created);
        }
    }
    if crate::flow::same_language(&src, &tgt) {
        scanned(ex.unique.len(), 0, 0);
        log(&crate::flow::already_in_language(&tgt));
        return Ok(Stats {
            positions: ex.total(),
            unique: ex.unique.len(),
            source_lang: src,
            target_lang: tgt,
            ..Stats::default()
        });
    }
    if only.is_none() && !src.is_empty() {
        mark_started(&src, &tgt, g, log);
    }
    use crate::{engine::mvmz::textfit, observe};
    crate::engine::mvmz::boot_guard::add_diagnostic_candidates(g, &tgt, &mut ex);
    let backstop_enabled = textfit::backstop_enabled(cfg);
    let queued = observe::queued(&g.path, &src, &tgt)?;
    let mut draws = BTreeSet::new();
    let mut replayed_draws = false;
    if backstop_enabled && !src.is_empty() {
        match observe::drawn_sightings(g, &src, &tgt) {
            Ok(sightings) => {
                draws = sightings;
                replayed_draws = true;
            }
            Err(error) => log(&format!(
                "Screen monitor history could not be read: {error:#}"
            )),
        }
    }
    let extracted: HashSet<_> = ex.unique.iter().map(String::as_str).collect();
    let runtime: BTreeSet<_> = draws
        .iter()
        .filter(|text| {
            !extracted.contains(text.as_str())
                && observe::runtime_display(text)
                && observe::runtime_source_language(text, &src, &tgt)
        })
        .cloned()
        .collect();
    if !runtime.is_empty() {
        log(&format!(
            "Screen monitor: {} runtime-only source strings",
            runtime.len()
        ));
    }
    // The lookahead pass: source-language text in the game's own
    // code, asked after the data and answered as backstop rows. The code
    // is never edited.
    let mut lookahead_files: HashMap<String, String> = HashMap::new();
    let lookahead: Vec<String> =
        if backstop_enabled && !src.is_empty() && matches!(g.engine.as_str(), "MV" | "MZ") {
            let found: Vec<_> = match &memo_scan {
                // The session's candidates exclude extracted lines only;
                // this run's runtime-only lines leave them here.
                Some(scan) => session_lookahead(g, cfg, scan, (&src, &tgt))
                    .iter()
                    .filter(|candidate| !runtime.contains(&candidate.text))
                    .cloned()
                    .collect(),
                None => crate::engine::mvmz::lookahead::candidates(
                    g,
                    (&src, &tgt),
                    &|text| extracted.contains(text) || runtime.contains(text),
                    assets.as_ref(),
                ),
            };
            let patterns = found.iter().filter(|c| c.pattern).count();
            if !found.is_empty() {
                log(&format!(
                    "Plugin text: {} lookahead candidates ({patterns} patterns)",
                    found.len()
                ));
            }
            found
                .into_iter()
                .map(|c| {
                    if let Some(file) = c.file {
                        lookahead_files.insert(c.text.clone(), file);
                    }
                    c.text
                })
                .collect()
        } else {
            Vec::new()
        };
    let lookahead_set: BTreeSet<String> = lookahead.iter().cloned().collect();
    // Auto fix asks for runtime-only lines the monitor saw in this
    // play session, which may not be in the saved history yet.
    let mut runtime = runtime;
    if let Some(only) = only.filter(|_| backstop_enabled) {
        runtime.extend(
            only.iter()
                .filter(|text| {
                    !extracted.contains(text.as_str())
                        && !lookahead_set.contains(text.as_str())
                        && observe::runtime_display(text)
                        && observe::runtime_source_language(text, &src, &tgt)
                })
                .cloned(),
        );
    }
    let unique: Vec<_> = ex.unique.iter().chain(&runtime).chain(&lookahead).collect();
    // Lines with no file to write: their answers must suit a drawn line.
    // Names a script compares are drawn only through the backstop.
    let display_only: BTreeSet<String> = runtime
        .union(&lookahead_set)
        .cloned()
        .chain(ex.backstop_names.iter().cloned())
        .collect();
    if unique.is_empty() {
        scanned(ex.unique.len(), 0, 0);
        return Ok(Stats::default());
    }

    let trace_api = config::get_bool(cfg, "trace_api", false);

    let mut cache = TranslationCache::for_game(&g.path, &src, &tgt)?;
    telemetry::log_cache_event(
        "load",
        &src,
        &tgt,
        None,
        Some(json!({"entries": cache.len(), "path": cache.path.display().to_string()})),
    );
    let scenes = match &memo_scan {
        Some(scan) => scene::assemble_from(&ex, scan.groups(g)?),
        None => scene::assemble(g, &ex)?,
    };
    let started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true);
    let mut characters = characters::Index::new(g, (&src, &tgt), &scenes, &ex.name_box_names)?;
    let initial_keep_terms = characters.kept_names();
    let mut first_speakers = HashMap::new();
    let stale: HashSet<_> = scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .filter(|line| {
            let speaker = line
                .speaker
                .as_ref()
                .and_then(|speaker| speaker.name.as_deref());
            let different_speaker = !line.name
                && speaker
                    .is_some_and(|name| *first_speakers.entry(line.source).or_insert(name) != name);
            needs_character_refresh(
                &cache,
                line,
                characters.changed(&line.key),
                different_speaker,
                &initial_keep_terms,
            )
        })
        .map(|line| line.key.as_str())
        .collect();
    let stale_sources: HashSet<_> = scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .filter(|line| stale.contains(line.key.as_str()))
        .map(|line| line.source)
        .collect();

    let pair = cache.pair_label();
    let location_flags = assess_locations(&cache, &ex, &initial_keep_terms);
    let assess_source =
        |cache: &TranslationCache, locations: &HashMap<&str, (bool, bool)>, text: &str| {
            let entry = cache.get_with_meta(text);
            if display_only.contains(text) {
                textfit::assess_runtime(entry, text)
            } else {
                locations
                    .get(text)
                    .copied()
                    .unwrap_or_else(|| assess(entry, text))
            }
        };
    let flags: Vec<(bool, bool)> = unique
        .iter()
        .map(|s| {
            let flags = if ex.name_box_names.contains(s.as_str())
                && characters
                    .explicit_name(s, &cache)
                    .is_some_and(crate::engine::mvmz::text_codes::is_name_box_label)
            {
                (true, true)
            } else {
                assess_source(&cache, &location_flags, s)
            };
            if cache.get_with_meta(s).is_some() || flags.0 {
                telemetry::cache_hit(&pair);
            } else {
                telemetry::cache_miss(&pair);
            }
            flags
        })
        .collect();
    let usable_flags: Vec<bool> = flags.iter().map(|f| f.0).collect();
    let reviewed_flags: Vec<bool> = flags.iter().map(|f| f.1).collect();
    let cached_before = usable_flags.iter().filter(|u| **u).count();
    scanned(unique.len(), cached_before, unique.len() - cached_before);
    let mut resolved = if replayed_draws {
        queued.clone()
    } else {
        BTreeSet::new()
    };
    let mut runtime_pending = BTreeSet::new();
    let mut priority = HashSet::new();
    for (text, &(usable, reviewed)) in unique.iter().zip(&flags) {
        let runtime_only = runtime.contains(text.as_str());
        if !runtime_only && queued.is_empty() {
            continue;
        }
        let key = crate::rpgmaker::text_key(text);
        if usable || reviewed {
            if queued.contains(&key) {
                resolved.insert(key);
            }
        } else if queued.contains(&key) || runtime_only {
            resolved.remove(&key);
            priority.insert(text.as_str());
            if runtime_only {
                runtime_pending.insert(key);
            }
        }
    }
    observe::clear_resolved(&g.path, &src, &tgt, &resolved)?;
    observe::enqueue_runtime(&g.path, &src, &tgt, &runtime_pending)?;
    // A run limited to a few lines (Auto fix) follows a session
    // that already published these rows; repeating them only grows the table.
    if let Some(copy) = ctl.live_copy.as_ref().filter(|_| only.is_none()) {
        // A prior answer may already be cached. A game that starts before
        // injection still needs the draw rows while its original data is live.
        textfit::retain_backstop_sources(&mut draws, &cache);
        // Plugin text answered by an earlier run is live from the start too.
        let rows = draws
            .iter()
            .chain(lookahead.iter().filter(|text| !draws.contains(*text)))
            .chain(
                ex.backstop_names
                    .iter()
                    .filter(|text| !draws.contains(*text) && !lookahead_set.contains(*text)),
            )
            .filter_map(|text| {
                let entry = cache.get_with_meta(text);
                entry
                    .filter(|_| assess(entry, text).0)
                    .map(|(answer, _)| (text, answer))
            })
            .flat_map(|(text, answer)| textfit::live_rows(text, answer))
            .collect::<Vec<_>>();
        // The translation file already holds the data answers of an
        // earlier run; only the drawn rows are new here.
        crate::engine::mvmz::translation_file::publish_live(
            g,
            cfg,
            copy,
            &ex,
            &cache,
            &Default::default(),
            &rows,
            log,
        )?;
    }
    let mut chosen = select_pending(&usable_flags, &reviewed_flags, again);
    let ordinary: HashSet<_> = chosen.iter().map(|i| unique[*i].as_str()).collect();
    chosen.extend(unique.iter().enumerate().filter_map(|(i, text)| {
        (stale_sources.contains(text.as_str()) && !reviewed_flags[i]).then_some(i)
    }));
    chosen.sort_unstable();
    chosen.dedup();
    if let Some(only) = only {
        // Auto fix asks only lines that still have no usable answer. Stale
        // character lines and the screen queue wait for the next normal run.
        chosen.retain(|i| {
            !usable_flags[*i] && !reviewed_flags[*i] && only.contains(unique[*i].as_str())
        });
    }
    // After a model switch the new model asks only what the old one had not
    // reached, so no finished line is asked twice.
    let resume = ctl.resume();
    if let Some(resume) = &resume {
        chosen.retain(|i| resume.contains(unique[*i].as_str()));
    }
    let mut pending: Vec<String> = chosen.iter().map(|i| unique[*i].clone()).collect();
    pending.sort_by_key(|text| !priority.contains(text.as_str()));
    // The game title is the first request of a run, so the
    // Library can show it while the rest is translated. It goes through the
    // same checks and is cached like any line. A title that is not extracted
    // (a `package.json` title) is asked only while it has no usable answer.
    let mut title = askable_title(g).and_then(|title| {
        if let Some(at) = pending.iter().position(|text| text == title) {
            let text = pending.remove(at);
            pending.insert(0, text);
            return Some(title.to_owned());
        }
        let extra = !again
            && only.is_none()
            && resume.as_ref().is_none_or(|resume| resume.contains(title))
            && !unique.iter().any(|text| text.as_str() == title)
            && !assess(cache.get_with_meta(title), title).0;
        extra.then(|| {
            pending.insert(0, title.to_owned());
            title.to_owned()
        })
    });
    let finish_queue = |cache: &TranslationCache, terms: &[&str]| -> anyhow::Result<()> {
        if priority.is_empty() {
            return Ok(());
        }
        let location_flags = assess_locations(cache, &ex, terms);
        let resolved = priority
            .iter()
            .filter(|text| {
                let (usable, reviewed) = assess_source(cache, &location_flags, text);
                usable || reviewed
            })
            .map(|text| crate::rpgmaker::text_key(text))
            .collect();
        observe::clear_resolved(&g.path, &src, &tgt, &resolved)
    };
    // The again numbers are read off the flags, before `limit` trims the run:
    // they describe what the cache holds, and a trial run must not look like a
    // cache that is nearly empty.
    let re_ask = chosen
        .iter()
        .filter(|i| usable_flags[**i] && !reviewed_flags[**i])
        .count();
    let no_answer = unique.len() - cached_before;
    let left_alone = usable_flags
        .iter()
        .zip(reviewed_flags.iter())
        .filter(|(_, r)| **r)
        .count();
    if let Some(n) = limit {
        pending.truncate(n);
    }
    if pending.first() != title.as_ref() {
        title = None;
    }
    if again {
        log(&format!(
            "Translating again: {} already-translated lines ({} had no answer, \
             {} left alone as reviewed)",
            re_ask, no_answer, left_alone
        ));
    } else {
        log(&format!(
            "Cache: {} cached, {} pending",
            cached_before,
            pending.len()
        ));
    }
    let mut stats = Stats {
        positions: ex.total(),
        unique: unique.len(),
        cached_before,
        pending: pending.len(),
        source_lang: src.clone(),
        target_lang: tgt.clone(),
        ..Default::default()
    };
    if pending.is_empty() {
        return Ok(stats);
    }

    if managed_profile.is_none() {
        let price = config::active_connection(cfg)?.and_then(|profile| profile.price_per_million);
        let address = get_str(cfg, "api_url", "");
        if price.is_some()
            || (!address.is_empty()
                && crate::connections::Privacy::for_address(address)
                    == crate::connections::Privacy::Internet)
        {
            let estimate = crate::connections::TokenEstimate::for_lines(
                pending.iter().map(String::as_str),
                cfg,
            );
            log(&estimate.label(price));
        }
    }

    if let Some(judge) = judge.filter(|_| characters.needs_inference() && !ctl.cancelled()) {
        // A managed session hosts one model. Complete the small character pass
        // before preparing the translator, then the same session swaps weights.
        drop(llm.take());
        ctl.stage("preparing characters");
        match judge(log) {
            Ok(Some(client)) => characters.prepare(Some(&client), || ctl.cancelled(), log)?,
            Ok(None) => log("Character inference needs an installed general-purpose model."),
            Err(error) => log(&format!("Character judge unavailable: {error:#}")),
        }
    }

    // -- preflight: never start an hour of work on an endpoint that cannot do
    // the job -------------------------------------------------------------
    if ctl.cancelled() {
        anyhow::bail!("cancelled before translation started");
    }
    ctl.stage("checking the endpoint");
    let mut preflight_calls = 0;
    let mut preflight_batch_cap_hits = 0;
    let mut preflight_start = Instant::now();
    let (ok, report) = if managed_profile.is_some() {
        // The supervisor already verified transport health. Check translation
        // using the same profile and demotion state as the rest of this job.
        let client = match llm.as_ref() {
            Some(client) => client,
            None => llm.insert(connect(log)?),
        };
        preflight_start = Instant::now();
        client.start_measurement();
        let verdict = managed_preflight(client, &tgt);
        if let Some(metrics) = client.take_measurement() {
            preflight_calls = metrics.http_attempts;
            preflight_batch_cap_hits = metrics.batch_cap_hits;
        }
        verdict
    } else {
        preflight(cfg, log)
    };
    let preflight_seconds = preflight_start.elapsed().as_secs_f64();
    for ln in &report {
        log(&format!("  preflight: {ln}"));
    }
    if !ok {
        let why = report.last().cloned().unwrap_or_else(|| "unknown".into());
        log_pipeline_event(
            "preflight",
            Some(&gpath),
            Some(&g.title),
            Some(&g.engine),
            Some(json!({"report": report})),
            Some(preflight_seconds),
            false,
            Some(&why),
        );
        anyhow::bail!("Preflight failed - not starting translation: {why}");
    }
    let llm = match llm {
        Some(l) => l,
        None => connect(log)?,
    };
    llm.start_measurement();
    let mut glossary_terms = extract_glossary(g);
    for term in ex.actor_names.iter().chain(&ex.name_box_names) {
        if !glossary_terms.contains(term) && !ex.script_literals.contains(term) {
            glossary_terms.push(term.clone());
        }
    }
    if !glossary_terms.is_empty() {
        log(&format!(
            "Glossary: {} proper-name terms",
            glossary_terms.len()
        ));
    }
    ctl.stage("preparing characters");
    let judge = (!llm.translation_only()?).then_some(&llm);
    characters.prepare(judge, || ctl.cancelled(), log)?;

    let kept_names = characters.kept_names();
    let locations = game.map(|_| activity_locations(&ex));
    // Text proven only by an on-screen draw can be translated, but it has
    // no writable file location. Activity must report its runtime provenance.
    let runtime_location = Location {
        file: String::new(),
        path: "On screen (runtime backstop)".into(),
        script_offset: None,
    };
    let lookahead_location = Location {
        file: String::new(),
        path: "Plugin text (lookahead backstop)".into(),
        script_offset: None,
    };
    let title_location = Location {
        file: String::new(),
        path: "Game title".into(),
        script_offset: None,
    };
    // Plugin text has no scene: it is asked in plain batches after the
    // data, unless the screen queue already asked for a line.
    let is_lookahead = |text: &str| lookahead_set.contains(text) && !priority.contains(text);
    let (lookahead_pending, scene_pending): (Vec<String>, Vec<String>) = pending
        [usize::from(title.is_some())..]
        .iter()
        .cloned()
        .partition(|text| is_lookahead(text));
    let mut batches = scene_batches(
        &scenes,
        &scene_pending,
        &stale,
        &ordinary,
        &priority,
        llm.batch_limits(),
        !llm.retry_context("A").is_empty(),
    );
    let lookahead_total = lookahead_pending.len();
    let limits = llm.batch_limits();
    // One run of batches per file the code ties its text to, so play order
    // and map entry can move them like data batches.
    let mut groups: Vec<(Option<&str>, Vec<String>)> = Vec::new();
    for text in lookahead_pending {
        let file = lookahead_files.get(&text).map(String::as_str);
        match groups.iter_mut().find(|(known, _)| *known == file) {
            Some((_, texts)) => texts.push(text),
            None => groups.push((file, vec![text])),
        }
    }
    for (file, texts) in groups {
        batches.extend(
            make_batches(&texts, limits.0, limits.1)
                .into_iter()
                .map(|texts| SceneBatch {
                    lines: vec![None; texts.len()],
                    local: vec![false; texts.len()],
                    contexts: Vec::new(),
                    priority: false,
                    names: false,
                    group: None,
                    files: vec![file; texts.len()],
                    scenes: vec![None; texts.len()],
                    texts,
                }),
        );
    }
    let lookahead_batch =
        |batch: &SceneBatch<'_>| batch.texts.iter().all(|text| is_lookahead(text));
    // Offer standalone labels before dialogue whose prompt can use them, then
    // queued and name batches as before; rough play order breaks the ties so a
    // player can start early. Only the order changes, never a batch's content.
    let play_order = crate::engine::mvmz::play_order::PlayOrder::load(g);
    let labels = |batch: &SceneBatch<'_>| {
        batch
            .texts
            .iter()
            .any(|text| ex.name_box_names.contains(text))
    };
    batches.sort_by_key(|batch| {
        (
            !labels(batch),
            !batch.priority,
            !batch.names,
            lookahead_batch(batch),
            play_order
                .as_ref()
                .map(|order| batch.file().map_or((u8::MAX, 0), |file| order.rank(file))),
        )
    });
    let pieces = batches.len();
    let mut batches = fill_batches(
        batches,
        limits,
        |batch| {
            (
                labels(batch),
                batch.priority,
                batch.names,
                lookahead_batch(batch),
                batch.group.map(join_group),
                // A batch of only control codes is answered without a call;
                // joined to text it would be sent.
                batch
                    .texts
                    .iter()
                    .all(|text| crate::codes::display_text(text).trim().is_empty()),
            )
        },
        |batch, idx| {
            BatchDependencies::line_reads(batch, idx, &characters, &glossary_terms)
                .into_iter()
                .map(str::to_owned)
                .collect()
        },
    );
    if batches.len() < pieces {
        log(&format!(
            "Batches: joined {} scene batches into {} full requests",
            crate::activity::format_count(pieces),
            crate::activity::format_count(batches.len())
        ));
    }
    if let Some(title) = &title {
        let line = scenes
            .iter()
            .enumerate()
            .flat_map(|(index, scene)| scene.lines.iter().map(move |line| (index, line)))
            .find(|(_, line)| line.source == title.as_str() && !line.name);
        batches.insert(
            0,
            SceneBatch {
                texts: vec![title.clone()],
                lines: vec![line.map(|(_, line)| line)],
                local: vec![false],
                contexts: Vec::new(),
                priority: true,
                names: false,
                group: None,
                files: vec![line.map(|(_, line)| line.file)],
                scenes: vec![line.map(|(index, _)| index)],
            },
        );
    }
    // A previous run's measured throughput makes the estimate honest.
    let est: Option<i64> = llm
        .profile
        .borrow()
        .measured
        .get("last_call")
        .and_then(|lc| {
            let n = lc.get("n").and_then(|v| v.as_i64()).unwrap_or(0);
            let secs = lc.get("seconds").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if n > 0 && secs > 0.0 {
                Some(((secs / n as f64) * pending.len() as f64 / 60.0) as i64)
            } else {
                None
            }
        });
    log(&format!(
        "Translating {} strings in {} batches{}",
        pending.len(),
        batches.len(),
        est.map(|m| format!(", ~{m} min based on last run"))
            .unwrap_or_default()
    ));

    // The bar changes what it counts here: files read becomes batches asked, so
    // both halves are set together — a game with 312 data files and 40 batches
    // would otherwise read a progress of 312/40 until the first batch finished.
    ctl.progress.done.store(0, Relaxed);
    ctl.progress.total.store(batches.len(), Relaxed);
    let mut translated = 0usize;
    // Strings whose batch answer failed and had to be re-asked alone. Worth a
    // number in the log: each one is 1-6 extra API calls, and a run that reports
    // only its failures hides the calls it made to try to fix them.
    let mut re_asked = 0usize;
    let mut stopped = false;
    let mut switching = false;
    let mut processed = 0;
    let mut editor_outcomes = editor_outcomes::Run::default();

    let cooldown = llm.endpoint_cooldown();
    let mut dispatch = llm.dispatch_width();
    let context = BatchContext {
        escape_scopes: &ex.escape_scopes,
        src: &src,
        tgt: &tgt,
        kept_names: &kept_names,
        locations: locations.as_ref(),
        runtime_location: &runtime_location,
        title: title.as_deref().map(|title| (title, &title_location)),
        runtime: &display_only,
        lookahead: &lookahead_set,
        lookahead_location: &lookahead_location,
        game,
    };
    let dependencies: Vec<_> = batches
        .iter()
        .map(|batch| BatchDependencies::new(batch, &characters, &glossary_terms))
        .collect();
    ctl.progress.processed.store(0, Relaxed);
    ctl.progress
        .pending
        .store(batches.iter().map(|batch| batch.texts.len()).sum(), Relaxed);
    // While the game is played, its events move batches forward between
    // rounds. `order` is the dispatch sequence over `batches`; promotion only
    // permutes it, keeping every batch after the batches its prompt reads.
    let mut order: Vec<usize> = (0..batches.len()).collect();
    let mut play = ctl.live_copy.as_deref().map(|copy| {
        (
            crate::engine::mvmz::play_events::Feed::new(copy),
            None::<crate::engine::mvmz::play_events::Priority<'_>>,
        )
    });
    let mut done = 0;
    let mut lookahead_done = 0usize;
    let mut peak_width = 1;
    let mut first_reply_code_lines = 0;
    let mut first_reply_code_ok = 0;
    let translating_since = Instant::now();
    while done < batches.len() {
        if ctl.cancelled() {
            stopped = true;
            log("  stopped by user - strings translated so far are already cached");
            break;
        }
        // The model-switch check: between rounds, so the batches in flight
        // finished on the old model and every answer is cached.
        if ctl.switch_wanted(cfg) {
            switching = true;
            log("  model switch requested - the batches in flight finished on this model");
            break;
        }
        if let Err(error) = llm.check_managed_memory() {
            cache.flush()?;
            editor_outcomes.publish(&g.path, &src, &tgt)?;
            return Err(error);
        }
        if let Some((feed, priority)) = &mut play {
            use crate::engine::mvmz::{play_events, play_order};
            let mut events = feed.read();
            events.extend(
                ctl.take_promoted()
                    .into_iter()
                    .map(play_events::Event::Line),
            );
            if !events.is_empty() {
                let priority = priority.get_or_insert_with(|| {
                    play_events::Priority::new(
                        batches
                            .iter()
                            .zip(&dependencies)
                            .map(|(batch, needs)| play_events::Batch {
                                fixed: labels(batch) || batch.priority || batch.names,
                                maps: batch.maps(),
                                scenes: batch.scenes.clone(),
                                texts: &batch.texts,
                                reads: needs.reads.iter().copied().collect(),
                                writes: needs.writes.iter().copied().collect(),
                            })
                            .collect(),
                    )
                });
                let mut neighbours = |id| play_order::neighbours(g, id);
                if let Some(moved) = priority.absorb(events, &mut order[done..], &mut neighbours) {
                    let mut why = Vec::new();
                    if let Some(map) = moved.map {
                        why.push(format!("entered map {map}"));
                    }
                    if moved.lines > 0 {
                        let plural = if moved.lines == 1 { "" } else { "s" };
                        why.push(format!(
                            "{} untranslated line{plural} on screen",
                            moved.lines
                        ));
                    }
                    log(&format!(
                        "  Playing: {}; {} batches moved forward",
                        why.join(", "),
                        moved.moved
                    ));
                }
            }
        }
        let slot_limit = llm.managed_slot_limit().unwrap_or(usize::MAX);
        let width = dispatch.width().min(slot_limit);
        // The title is asked alone, before anything else is sent.
        let title_round = title.is_some() && done == 0;
        let count = if title_round {
            1
        } else {
            dependency_window(order[done..].iter().map(|&i| &dependencies[i]), width)
        };
        peak_width = peak_width.max(count);
        ctl.progress.parallelism.store(count, Relaxed);
        if order[done..done + count]
            .iter()
            .any(|&index| lookahead_batch(&batches[index]))
        {
            ctl.stage(&format!(
                "{LOOKAHEAD_STAGE} {} / {}",
                crate::activity::format_count(lookahead_done),
                crate::activity::format_count(lookahead_total)
            ));
        } else {
            ctl.stage(&format!("batch {}/{}", done + 1, batches.len()));
        }
        let started = Instant::now();
        let batch_range = done..done + count;
        let mut pressure = false;
        let mut request_seconds = 0.0;
        let previous_failures = stats.failed.len() + stats.refused.len() + stats.partial.len();
        let previous_processed = processed;
        std::thread::scope(|scope| -> anyhow::Result<()> {
            let mut workers = Vec::with_capacity(count);
            for (scene_batch, needs) in order[batch_range]
                .iter()
                .map(|&index| (&batches[index], &dependencies[index]))
            {
                let worker = llm.batch_worker(cooldown.clone());
                let prompt = BatchPrompt::new(scene_batch, &characters, &cache, &needs.terms);
                let context = &context;
                let run = llm::inherit_wire(move || {
                    activity::for_game(game, || {
                        let _rate_limit_progress = llm::RateLimitProgress::install(ctl);
                        let started = Instant::now();
                        let answers = context.translate(scene_batch, &worker, prompt, ctl);
                        (
                            scene_batch,
                            worker,
                            answers,
                            started.elapsed().as_secs_f64(),
                        )
                    })
                });
                #[cfg(test)]
                let run = activity::inherit_test_session(run);
                workers.push(scope.spawn(run));
            }
            // Publish finished batches in input order while the remaining workers
            // are still generating. A slow later reply cannot delay an earlier one.
            for worker in workers {
                let (scene_batch, worker, result, seconds) =
                    worker.join().expect("translation batch panicked");
                pressure |= llm.absorb_worker(&worker);
                request_seconds += seconds;
                first_reply_code_lines += result.first_reply_code_lines;
                first_reply_code_ok += result.first_reply_code_ok;
                let batch = &scene_batch.texts;
                processed += batch.len();
                if lookahead_batch(scene_batch) {
                    lookahead_done += batch.len();
                }
                let mut live_answers = Vec::new();
                let mut local_edits = BTreeMap::new();
                for (idx, (answer, retried, spaces)) in result.answers.into_iter().enumerate() {
                    let s = &batch[idx];
                    let local =
                        scene_batch.local[idx].then(|| scene_batch.lines[idx].expect("scene line"));
                    if let Some(locations) = context.location(scene_batch, idx) {
                        let (translation, result) = match &answer {
                            CheckedAnswer::Translated(text) if text == s => (
                                Some(text.as_str()),
                                TranslationResult::KeptUnchanged {
                                    reason: "no translatable letters".into(),
                                },
                            ),
                            CheckedAnswer::Translated(text) if retried => {
                                (Some(text.as_str()), TranslationResult::FixedOnRetry)
                            }
                            CheckedAnswer::Translated(text) => {
                                (Some(text.as_str()), TranslationResult::Accepted)
                            }
                            CheckedAnswer::Kept(text) => (
                                Some(text.as_str()),
                                TranslationResult::KeptUnchanged {
                                    reason: "the model confirmed the original after a recheck"
                                        .into(),
                                },
                            ),
                            CheckedAnswer::Partial(text) => {
                                (Some(text.as_str()), TranslationResult::Partial)
                            }
                            CheckedAnswer::Refused => (None, TranslationResult::Refused),
                            CheckedAnswer::Failed(reason) => (
                                None,
                                TranslationResult::Failed {
                                    reason: reason.clone(),
                                },
                            ),
                        };
                        emit_translation(game, locations.as_slice(), s, translation, result);
                    }
                    editor_outcomes.record(s, &answer, retried);
                    re_asked += usize::from(retried);
                    let mut provenance = Provenance::new(Pass::Fast, Some(&llm.model), false);
                    provenance.escape_spaces = spaces;
                    match answer {
                        CheckedAnswer::Translated(text) => {
                            if let Some(local) = local {
                                // A scene-specific replacement must not change other
                                // occurrences or other games' shared translations.
                                provenance.pass = Pass::Improved;
                                provenance.time = Some(started_at.clone());
                                local_edits.insert(
                                    local.key.clone(),
                                    SceneEdit {
                                        expected: cache.location_entry(&local.key, s),
                                        value: Override {
                                            source: crate::rpgmaker::text_key(s),
                                            entry: Entry::new(&text, provenance),
                                        },
                                    },
                                );
                                continue;
                            }
                            let mut meta = Map::from_iter([
                                ("model".into(), json!(llm.model)),
                                ("batch_checked".into(), Value::Bool(true)),
                            ]);
                            if spaces > 0 {
                                meta.insert("escape_spaces".into(), json!(spaces));
                            }
                            cache.put_with_meta(s, &text, meta);
                            translated += 1;
                            if !retried && text == *s {
                                stats.passthrough += 1;
                            }
                            if ctl.live_copy.is_some() && text != *s {
                                live_answers.push((s, text));
                            }
                        }
                        CheckedAnswer::Kept(text) => {
                            if local.is_some() {
                                stats.failed.push(s.clone());
                                continue;
                            }
                            // Auto fix never swaps a partial best attempt for
                            // the untranslated original.
                            let finishing_partial =
                                only.is_some() && cache.get_with_meta(s).is_some();
                            if !finishing_partial
                                && !cache.get_with_meta(s).is_some_and(|(old, _)| {
                                    old != s
                                        && location_flags
                                            .get(s.as_str())
                                            .is_some_and(|flags| flags.0)
                                })
                            {
                                provenance.kept = true;
                                cache.put_entry(s, Entry::new(&text, provenance));
                            }
                            stats.passthrough += 1;
                            translated += 1;
                        }
                        CheckedAnswer::Partial(text) => {
                            // Auto fix applies only answers that pass every
                            // check. A partial best attempt is left out.
                            if only.is_none()
                                && local.is_none()
                                && !cache
                                    .get_with_meta(s)
                                    .is_some_and(|entry| assess(Some(entry), s).0)
                            {
                                provenance.partial = true;
                                cache.put_entry(s, Entry::new(&text, provenance));
                            }
                            stats.partial.push(s.clone());
                            log(&format!(
                                "  PARTIAL (source-language text left): {:?}",
                                s.chars().take(110).collect::<String>()
                            ));
                        }
                        CheckedAnswer::Refused => {
                            stats.refused.push(s.clone());
                            log(&format!(
                                "  REFUSED ({ServiceRefusal}, retry pending): {:?}",
                                s.chars().take(120).collect::<String>()
                            ));
                        }
                        CheckedAnswer::Failed(reason) => {
                            stats.failed.push(s.clone());
                            log(&format!(
                                "  FAILED ({reason}): {:?}",
                                s.chars().take(120).collect::<String>()
                            ));
                        }
                    }
                }
                if !local_edits.is_empty() {
                    let expected = local_edits.len();
                    let accepted = cache.publish_scene(&g.path, local_edits)?;
                    translated += accepted.len();
                    if expected != accepted.len() {
                        log("Some character lines changed while Translate was running. Reopen the editor to see the saved answers.");
                    }
                }
                if title_round
                    || !live_answers.is_empty()
                    || (done + 1) % 3 == 0
                    || done + 1 == batches.len()
                {
                    cache.flush()?;
                }
                if let Some(title) = title.as_deref().filter(|_| title_round) {
                    // Only an answer that passed the checks and survived the
                    // flush is shown; a failed title keeps the original.
                    if let Some(entry) = cache.get_with_meta(title) {
                        if entry.0 != title && assess(Some(entry), title).0 {
                            ctl.set_title(entry.0);
                        }
                    }
                }
                if let Some(copy) = &ctl.live_copy {
                    use crate::engine::mvmz::textfit;
                    // Flush merges concurrent cache updates. Only show answers that
                    // survived that merge, keeping reviewed entries authoritative.
                    let kept: Vec<_> = live_answers
                        .iter()
                        .filter(|(source, answer)| {
                            cache
                                .get_with_meta(source)
                                .is_some_and(|(saved, _)| saved == answer)
                        })
                        .collect();
                    let live_rows: Vec<_> = kept
                        .iter()
                        .flat_map(|(source, answer)| textfit::live_rows(source, answer))
                        .collect();
                    let answered = kept.iter().map(|(source, _)| source.as_str()).collect();
                    crate::engine::mvmz::translation_file::publish_live(
                        g, cfg, copy, &ex, &cache, &answered, &live_rows, log,
                    )?;
                }
                done += 1;
                ctl.progress.processed.fetch_add(batch.len(), Relaxed);
                ctl.bump(done, translated, stats.failed.len());
                log(&format!("  {done}/{} batches", batches.len()));
            }
            Ok(())
        })?;

        let failures =
            stats.failed.len() + stats.refused.len() + stats.partial.len() - previous_failures;
        dispatch.observe(crate::harness::DispatchSample {
            width: count,
            rows: processed - previous_processed,
            failures,
            elapsed: started.elapsed().as_secs_f64(),
            request_seconds,
            pressure: pressure || dispatch.width() > slot_limit,
        });
    }
    llm.note_throughput(processed, translating_since.elapsed().as_secs_f64());
    if re_asked > 0 {
        log(&format!(
            "  {re_asked} string(s) had to be re-asked one at a time after their batch answer \
             failed validation"
        ));
    }
    let summarize = |stats: &Stats| {
        let metrics = llm.take_measurement().unwrap_or_default();
        TranslationSummary {
            lines: processed,
            parallelism: peak_width,
            slot_memory_limit: llm.managed_slot_memory_limit(),
            first_reply_code_lines,
            first_reply_code_ok,
            failed: stats.failed.len(),
            refused: stats.refused.len(),
            partial: stats.partial.len(),
            seconds: t0.elapsed().as_secs_f64(),
            scan_seconds,
            connect_seconds: connect_seconds.get(),
            preflight_seconds,
            injection_seconds: None,
            calls: metrics.http_attempts + preflight_calls,
            preflight_calls,
            prompt_tokens: metrics.prompt_tokens,
            cached_prompt_tokens: metrics.cached_prompt_tokens,
            completion_tokens: metrics.completion_tokens,
            prompt_seconds: metrics.prompt_seconds,
            completion_seconds: metrics.completion_seconds,
            http_retries: metrics.http_retries,
            numbered_retries: metrics.numbered_retries,
            tail_retries: metrics.tail_retries,
            splits: metrics.splits,
            single_requests: metrics.single_requests,
            loop_guard_retries: metrics.loop_guard_retries,
            batch_cap_hits: metrics.batch_cap_hits + preflight_batch_cap_hits,
            tokenizer_requests: metrics.tokenizer_requests,
            tokenizer_seconds: metrics.tokenizer_seconds,
        }
    };
    if switching {
        stats.remaining = Some(
            order[done..]
                .iter()
                .flat_map(|&index| batches[index].texts.iter().cloned())
                .collect(),
        );
    }
    if stopped || switching {
        // Stop must never lose an answer: flush before returning, whatever the
        // periodic schedule had planned.
        cache.flush()?;
        editor_outcomes.publish(&g.path, &src, &tgt)?;
        finish_queue(&cache, &kept_names)?;
        llm.save_profile();
        telemetry::log_cache_event(
            "flush",
            &src,
            &tgt,
            None,
            Some(json!({"entries": cache.len(), "reason": "stopped"})),
        );
        // The game was marked started before the first request, so a
        // stop keeps it under Translated whether or not anything was answered.
        stats.translated = translated;
        stats.summary = Some(summarize(&stats));
        return Ok(stats);
    }

    if stats.passthrough > 0 {
        log(&format!(
            "  {} string(s) deliberately kept as-is",
            stats.passthrough
        ));
    }
    if !stats.partial.is_empty() {
        log(&format!(
            "  {} string(s) still hold source-language words: kept the best attempt",
            stats.partial.len()
        ));
        let mut details = json!({"count": stats.partial.len(),
                                "source_language": src, "target_language": tgt});
        if trace_api {
            details["examples"] = json!(stats.partial.iter().take(20).collect::<Vec<_>>());
        }
        log_pipeline_event(
            "partial_translation",
            Some(&gpath),
            Some(&g.title),
            Some(&g.engine),
            Some(details),
            None,
            true,
            None,
        );
        log_error(
            "PartialTranslation",
            &format!(
                "{} string(s) still contain source-language text",
                stats.partial.len()
            ),
            Some(&gpath),
            Some(&g.title),
            "translate",
            None,
        );
    }
    cache.flush()?;
    editor_outcomes.publish(&g.path, &src, &tgt)?;
    finish_queue(&cache, &kept_names)?;
    // The throughput the next run's estimate is built from, written once instead
    // of once per batch.
    llm.save_profile();
    telemetry::log_cache_event(
        "flush",
        &src,
        &tgt,
        None,
        Some(json!({"entries": cache.len()})),
    );
    // Both modes get here, and both earn the note: after a gap-filling run the
    // pair answers for this game's strings, and after a Translate again run it answers
    // for them better. Recorded after the flush, so the list can never name a
    // game whose answers are still only in memory.
    note_game(&src, &tgt, g, log);
    stats.translated = translated;
    stats.summary = Some(summarize(&stats));
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::unmask;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn batches_respect_both_limits() {
        let strs = s(&["a", "b", "c", "d"]);
        assert_eq!(make_batches(&strs, 2, 1000).len(), 2);
        let long = s(&["xxxxxxxxxx", "yyyyyyyyyy", "z"]);
        let bs = make_batches(&long, 10, 15);
        assert_eq!(bs.len(), 2);
        // The second batch starts a fresh character budget, so "z" rides along
        // with the string that opened it.
        assert_eq!(bs[1], s(&["yyyyyyyyyy", "z"]));
    }

    fn piece(file: &'static str, scene: usize, texts: &[&str], names: bool) -> SceneBatch<'static> {
        SceneBatch {
            texts: s(texts),
            lines: vec![None; texts.len()],
            local: vec![false; texts.len()],
            contexts: Vec::new(),
            priority: false,
            names,
            group: Some("Conversation"),
            files: vec![Some(file); texts.len()],
            scenes: vec![Some(scene); texts.len()],
        }
    }

    fn fill(pieces: Vec<SceneBatch<'static>>, reads: &[(&str, &str)]) -> Vec<SceneBatch<'static>> {
        fill_batches(
            pieces,
            (4, 30),
            |batch| batch.names,
            |batch, idx| {
                reads
                    .iter()
                    .filter(|(line, _)| *line == batch.texts[idx])
                    .map(|(_, name)| (*name).to_owned())
                    .collect()
            },
        )
    }

    #[test]
    fn small_scenes_and_scene_tails_fill_each_request_in_order() {
        // One-line events, a five-line scene split 4 + 1 and a two-line
        // scene: before, five requests with 1, 1, 4, 1 and 2 lines.
        let pieces = vec![
            piece("Map001.json", 0, &["a"], false),
            piece("Map001.json", 1, &["b"], false),
            piece("Map002.json", 2, &["c1", "c2", "c3", "c4"], false),
            piece("Map002.json", 2, &["c5"], false),
            piece("Map003.json", 3, &["d1", "d2"], false),
            piece("Map003.json", 4, &["e1", "e2", "e3"], false),
        ];
        let packed = fill(pieces, &[]);
        let texts: Vec<_> = packed.iter().map(|batch| batch.texts.clone()).collect();
        // The four-line conversation keeps its request to itself; small
        // pieces fill each other's room, in order, splitting where needed.
        assert_eq!(
            texts,
            [
                s(&["a", "b"]),
                s(&["c1", "c2", "c3", "c4"]),
                s(&["c5", "d1", "d2", "e1"]),
                s(&["e2", "e3"])
            ]
        );
        // Each line keeps its own file and scene for promotion.
        assert_eq!(packed[0].scenes, [Some(0), Some(1)]);
        assert_eq!(packed[2].maps(), [2, 3]);
        assert_eq!(packed[2].file(), Some("Map002.json"));
    }

    #[test]
    fn dialogue_scenes_share_requests_but_fields_keep_to_themselves() {
        assert_eq!(join_group("Conversation"), join_group("Common event"));
        assert_eq!(join_group("Plugin dialogue"), "dialogue");
        assert_ne!(
            join_group("Items · description"),
            join_group("Conversation")
        );
        assert_ne!(
            join_group("Items · description"),
            join_group("Skills · description")
        );
        assert_ne!(join_group("Choice branch"), join_group("Conversation"));
    }

    #[test]
    fn filling_stops_at_a_kind_change_the_character_limit_and_a_name_it_needs() {
        let pieces = vec![
            piece("Actors.json", 0, &["Mara"], true),
            // Dialogue never joins a name request.
            piece("Map001.json", 1, &["hello"], false),
            // This line's prompt reads the name the previous request writes.
            piece("Map001.json", 2, &["x"], false),
            piece("Map001.json", 3, &["y"], false),
            piece("Map001.json", 4, &["Mara, wait"], false),
            // Thirty characters is the limit.
            piece("Map002.json", 5, &["zzzzzzzzzzzzzzzzzzzzzzzzz"], false),
        ];
        let packed = fill(pieces, &[("x", "hello")]);
        let texts: Vec<_> = packed.iter().map(|batch| batch.texts.clone()).collect();
        assert_eq!(
            texts,
            [
                s(&["Mara"]),
                s(&["hello"]),
                s(&["x", "y", "Mara, wait"]),
                s(&["zzzzzzzzzzzzzzzzzzzzzzzzz"]),
            ]
        );
    }

    #[test]
    fn a_batch_waits_for_earlier_name_writes_but_independent_batches_can_overlap() {
        let batch =
            |reads: &'static [&'static str], writes: &'static [&'static str]| BatchDependencies {
                reads: reads.iter().copied().collect(),
                writes: writes.iter().copied().collect(),
                terms: Vec::new(),
            };
        let requests = [
            batch(&[], &["Mara"]),
            batch(&["Inez"], &["Ready?"]),
            batch(&["Mara"], &["Lead the way."]),
            batch(&[], &["Keep watch."]),
        ];
        assert_eq!(dependency_window(&requests, 4), 2);
        assert_eq!(dependency_window(&requests[2..], 4), 2);
    }

    #[test]
    fn adjacency_reads_both_ways() {
        let lst = s(&["one", "two", "three", "four", "five"]);
        let ctx = adjacency_context(&lst, 2);
        assert!(ctx.starts_with("before: one / two"), "{ctx}");
        assert!(ctx.contains("after: four / five"));
        // edges do not panic
        assert!(adjacency_context(&lst, 0).starts_with("after:"));
        assert!(adjacency_context(&lst, 4).starts_with("before:"));
    }

    #[test]
    fn masking_round_trips_through_the_batch_path() {
        let original = "\\C[3]\\N[1]\\V[2]";
        let (masked, tokens) = mask_codes(original);
        assert_eq!(masked, "§1§§2§§3§");
        let back = unmask(&masked, &tokens).unwrap();
        assert_eq!(back, original);
        assert!(codes_ok(original, &back));
    }

    #[test]
    fn groups_keep_file_order() {
        let mut pos = HashMap::new();
        pos.insert("a1".to_string(), ("A.json".to_string(), 0usize));
        pos.insert("a2".to_string(), ("A.json".to_string(), 1usize));
        pos.insert("b1".to_string(), ("B.json".to_string(), 0usize));
        let pending = s(&["a1", "b1", "a2"]);
        let groups = group_pending(&pending, &pos);
        assert_eq!(groups[0].0, "A.json");
        assert_eq!(groups[0].1, s(&["a1", "a2"]));
        assert_eq!(groups[1].0, "B.json");
    }

    /// The gap-filling run is byte-for-byte the run that existed before the
    /// again mode did — the mirror only ever adds the already-answered half,
    /// and never a string a person signed off.
    #[test]
    fn again_selects_the_mirror_and_leaves_reviewed_text_alone() {
        //              answered, needs work / answered + reviewed / gap /
        //              answered, not reviewed / gap that a reviewer never saw
        let usable = [true, true, false, true, false];
        let reviewed = [false, true, true, false, false];
        assert_eq!(select_pending(&usable, &reviewed, false), vec![4]);
        assert_eq!(select_pending(&usable, &reviewed, true), vec![0, 3, 4]);
        // Nothing usable and nothing reviewed: the two modes agree, so an
        // "again" tick on an untouched game cannot do something surprising.
        let empty = [false, false];
        let none = [false, false];
        assert_eq!(
            select_pending(&empty, &none, true),
            select_pending(&empty, &none, false)
        );
    }

    /// One lookup answers both halves of the question, including the two cases
    /// that are easy to get wrong: a person's `reviewed` mark rescues an entry
    /// that still holds source-language letters, and an empty stored answer is
    /// no answer at all even when it is marked.
    #[test]
    fn one_lookup_says_whether_an_entry_is_usable_and_reviewed() {
        let mut c = TranslationCache::at(
            std::env::temp_dir().join(format!("rpgmrt-assess-{}.json", std::process::id())),
            "Japanese",
            "English",
        )
        .unwrap();
        c.put("こんにちは", "Hello");
        let mut kept = Map::new();
        kept.insert("reviewed".into(), json!(true));
        kept.insert("confidence".into(), json!(0.2));
        c.put_with_meta("さようなら", "さようなら", kept);
        c.put_with_meta("おはよう", "", Map::new());

        assert_eq!(
            assess(c.get_with_meta("こんにちは"), "こんにちは"),
            (true, false)
        );
        assert_eq!(
            assess(c.get_with_meta("さようなら"), "さようなら"),
            (true, true)
        );
        assert_eq!(
            assess(c.get_with_meta("おはよう"), "おはよう"),
            (false, false)
        );
        assert_eq!(assess(c.get_with_meta("未登録"), "未登録"), (false, false));
        // Review still permits a deliberate unchanged answer.
        assert_eq!(
            assess(c.get_with_meta("さようなら"), "さようなら"),
            (true, true)
        );
    }
    #[test]
    fn legacy_non_echoes_stay_cached_and_reviewed_entries_are_never_pending() {
        let original = "The guard is still asleep.";
        let older = "The night watch has not woken up.";
        assert!(!crate::scriptcheck::translation_ok(
            original, older, "English", "Spanish"
        ));
        assert_eq!(assess(Some((older, &Map::new())), original), (true, false));

        let metadata = json!({"reviewed": true, "partial": true});
        let reviewed = assess(Some(("Ir", metadata.as_object().unwrap())), "Go %1");
        assert_eq!(reviewed, (false, true));
        assert!(select_pending(&[reviewed.0], &[reviewed.1], false).is_empty());
        assert!(select_pending(&[reviewed.0], &[reviewed.1], true).is_empty());
    }

    #[test]
    fn cache_retries_same_script_echoes_and_marked_partials() {
        let mut cache = TranslationCache::at(
            std::env::temp_dir().join(format!("rpgmrt-assess-es-{}.json", std::process::id())),
            "English",
            "Spanish",
        )
        .unwrap();
        let original = "Wait inside until the storm has passed.";
        cache.put(original, original);
        assert_eq!(
            assess(cache.get_with_meta(original), original),
            (false, false)
        );
        let translated = "Espera dentro hasta que pase la tormenta.";
        cache.put_with_meta(
            original,
            translated,
            json!({"partial": true, "confidence": 1.0})
                .as_object()
                .unwrap()
                .clone(),
        );
        assert_eq!(
            assess(cache.get_with_meta(original), original),
            (false, false)
        );
        cache.put(original, translated);
        assert_eq!(
            assess(cache.get_with_meta(original), original),
            (true, false)
        );
    }
}
