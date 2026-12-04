//! Telemetry: JSONL event logs under `~/.rpg-translator/telemetry/`.
//!
//! One schema (ts / type / session_id + per-type fields) for every log in the
//! directory, so a future `telemetry` report can read them all. Every event is
//! one JSON line, appended; writers never fail a pipeline (telemetry must not
//! be able to kill a translation). High-frequency cache events are sampled.

use serde_json::{json, Map, Value};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::app_dir;

pub fn telemetry_dir() -> PathBuf {
    app_dir().join("telemetry")
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// One session id per process, stamped into every event of this run.
pub fn new_session() -> String {
    static SESSION: OnceLock<String> = OnceLock::new();
    SESSION
        .get_or_init(|| {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            format!(
                "{}-{:x}",
                chrono::Utc::now().format("%Y%m%d-%H%M%S"),
                nanos & 0xffff_ffff
            )
        })
        .clone()
}

const TELEMETRY_VERSION: u64 = 1;

fn event_line(mut event: Value) -> String {
    event["v"] = TELEMETRY_VERSION.into();
    format!("{event}\n")
}

/// Decode one telemetry line, including unstamped v1 lines in existing logs.
pub fn parse_event(line: &[u8]) -> anyhow::Result<Value> {
    let (record, _) = crate::config::parse_json_record(line, "telemetry", TELEMETRY_VERSION)?;
    Ok(Value::Object(record))
}

fn append_jsonl(file: &str, event: Value) {
    let dir = telemetry_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let line = event_line(event);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(file))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Append a line to the optional human-readable debug log.
pub fn log_debug(msg: &str) {
    if std::env::var("RPGMRT_DEBUG").is_err() {
        return;
    }
    if let Err(e) = append_debug(&telemetry_dir(), msg) {
        eprintln!("could not append the RPGMrt debug log: {e}");
    }
}

fn append_debug(dir: &std::path::Path, msg: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("rpgmrt_debug.log"))?;
    writeln!(file, "[v1] [{}] {}", now_iso(), msg)
}

// ---------------------------------------------------------------------------
// Events (the one schema)
// ---------------------------------------------------------------------------

// Keep the public logger signature, which passes fields of an existing event schema.
#[allow(clippy::too_many_arguments)]
pub fn log_api_call(
    endpoint: &str,
    method: &str,
    status_code: Option<u16>,
    request_size: usize,
    response_size: usize,
    duration_seconds: f64,
    success: bool,
    error: Option<&str>,
    model: &str,
    usage: Option<&Value>,
    retry_count: u32,
    extra: Option<Map<String, Value>>,
) {
    let usage = usage.and_then(|u| u.as_object());
    let tok = |k: &str| usage.and_then(|u| u.get(k)).cloned();
    let mut ev = json!({
        "ts": now_iso(),
        "type": "api_call",
        "session_id": new_session(),
        "endpoint": endpoint,
        "method": method,
        "status_code": status_code,
        "request_size": request_size,
        "response_size": response_size,
        "duration_seconds": (duration_seconds * 1000.0).round() / 1000.0,
        "success": success,
        "error": error,
        "model": model,
        "prompt_tokens": tok("prompt_tokens"),
        "completion_tokens": tok("completion_tokens"),
        "total_tokens": tok("total_tokens"),
        "retry_count": retry_count,
    });
    if let Some(x) = extra {
        ev.as_object_mut()
            .unwrap()
            .insert("extra".into(), Value::Object(x));
    }
    metrics(|m| {
        m.api_calls += 1;
        if success {
            m.api_ok += 1;
        } else {
            m.api_failed += 1;
        }
        m.api_seconds += duration_seconds;
        m.api_retries += retry_count as u64;
        m.add_tokens(usage.and_then(|usage| usage.get("total_tokens")));
    });
    append_jsonl("api_calls.jsonl", ev);
}

// Keep the public logger signature, which passes fields of an existing event schema.
#[allow(clippy::too_many_arguments)]
pub fn log_pipeline_event(
    event: &str,
    game_path: Option<&str>,
    game_title: Option<&str>,
    engine: Option<&str>,
    details: Option<Value>,
    duration_seconds: Option<f64>,
    success: bool,
    error: Option<&str>,
) {
    let ev = json!({
        "ts": now_iso(),
        "type": "pipeline_event",
        "session_id": new_session(),
        "event": event,
        "game_path": game_path,
        "game_title": game_title,
        "engine": engine,
        "details": details,
        "duration_seconds": duration_seconds.map(|d| (d * 1000.0).round() / 1000.0),
        "success": success,
        "error": error,
    });
    append_jsonl("pipeline_events.jsonl", ev);
}

pub fn log_error(
    error_type: &str,
    message: &str,
    game_path: Option<&str>,
    game_title: Option<&str>,
    stage: &str,
    context: Option<Value>,
) {
    let ev = json!({
        "ts": now_iso(),
        "type": "error",
        "session_id": new_session(),
        "error_type": error_type,
        "message": message,
        "game_path": game_path,
        "game_title": game_title,
        "stage": stage,
        "traceback": Value::Null,
        "context": context,
    });
    metrics(|m| m.errors += 1);
    append_jsonl("errors.jsonl", ev);
}

pub fn log_cache_event(
    action: &str,
    source_lang: &str,
    target_lang: &str,
    key: Option<&str>,
    details: Option<Value>,
) {
    let ev = json!({
        "ts": now_iso(),
        "type": "cache_event",
        "session_id": new_session(),
        "action": action,
        "source_lang": source_lang,
        "target_lang": target_lang,
        "key": key,
        "details": details,
    });
    append_jsonl("cache_events.jsonl", ev);
}

/// Sampled cache hit/miss (1-in-16 keeps a 50k-string game loggable).
pub fn cache_hit(pair: &str) {
    metrics(|m| m.cache_hits += 1);
    if sample(16) {
        log_cache_event("hit", pair, "", None, None);
    }
}

pub fn cache_miss(pair: &str) {
    metrics(|m| m.cache_misses += 1);
    if sample(16) {
        log_cache_event("miss", pair, "", None, None);
    }
}

// Remainder retains the division-by-zero panic for an invalid sampling interval.
#[allow(clippy::manual_is_multiple_of)]
fn sample(one_in: u64) -> bool {
    static N: AtomicU64 = AtomicU64::new(0);
    N.fetch_add(1, Ordering::Relaxed) % one_in == 0
}

// ---------------------------------------------------------------------------
// In-process metrics for the end-of-run summary
// ---------------------------------------------------------------------------

/// One counter set per process: `metrics()` and `snapshot()` must see each
/// other, or the run summary reports zeroes while the logs fill up.
static METRICS: OnceLock<Mutex<Metrics>> = OnceLock::new();

#[derive(Clone, Default)]
pub struct Metrics {
    pub api_calls: u64,
    pub api_ok: u64,
    pub api_failed: u64,
    pub api_seconds: f64,
    pub api_retries: u64,
    pub tokens: u64,
    pub errors: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
}

impl Metrics {
    fn add_tokens(&mut self, total: Option<&Value>) {
        self.tokens = self
            .tokens
            .saturating_add(total.and_then(Value::as_u64).unwrap_or(0));
    }
}

fn metrics<F: FnOnce(&mut Metrics)>(f: F) {
    METRICS.get_or_init(|| Mutex::new(Metrics::default()));
    let m = METRICS.get().unwrap();
    if let Ok(mut m) = m.lock() {
        f(&mut m);
    }
}

pub fn snapshot() -> Metrics {
    METRICS.get_or_init(|| Mutex::new(Metrics::default()));
    let m = METRICS.get().unwrap();
    m.lock().map(|m| m.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_reported_tokens_saturate_the_process_total() {
        let mut m = Metrics::default();
        m.add_tokens(Some(&json!(u64::MAX)));
        m.add_tokens(Some(&json!(1)));
        assert_eq!(m.tokens, u64::MAX);
    }

    #[test]
    fn telemetry_records_support_legacy_and_current_but_refuse_future_versions() {
        let old = br#"{"type":"api_call","status_code":200}"#;
        let legacy = parse_event(old).unwrap();
        assert_eq!(legacy["status_code"], 200);
        let line = event_line(legacy.clone());
        assert!(line.ends_with('\n'));
        let mut current = parse_event(line.as_bytes()).unwrap();
        assert_eq!(
            current.as_object_mut().unwrap().shift_remove("v"),
            Some(json!(1))
        );
        assert_eq!(current, legacy);
        let error = parse_event(br#"{"v":2,"different_layout":[]}"#).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unsupported telemetry version 2"),
            "{error}"
        );
    }
    #[test]
    fn debug_log_appends_stamped_messages_after_legacy_text() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-debug-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rpgmrt_debug.log");
        std::fs::write(&file, "[timestamp] old debug message\n").unwrap();
        append_debug(&dir, "new debug message").unwrap();
        let log = std::fs::read_to_string(&file).unwrap();
        assert!(
            log.starts_with("[timestamp] old debug message\n[v1] ["),
            "{log}"
        );
        assert!(log.ends_with("] new debug message\n"), "{log}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
