//! LLM endpoint profile: provider (llama.cpp / Ollama / OpenAI-compatible),
//! model list and capabilities.
//!
//! One store file (`~/.rpg-translator/providers.json`): capabilities are
//! *measured*, never
//! guessed; profiles are cached per (base, model) and persisted.

use anyhow::Context;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use crate::config::{app_dir, get_bool, get_i64, get_str};
use crate::connections::Service;
use crate::telemetry;

thread_local! {
    static HTTP: RefCell<std::collections::HashMap<(u64, bool), ureq::Agent>> =
        RefCell::new(std::collections::HashMap::new());
}

fn agent_for(timeout_s: u64, local: bool) -> ureq::Agent {
    HTTP.with(|m| {
        let mut m = m.borrow_mut();
        m.entry((timeout_s, local))
            .or_insert_with(|| {
                let builder = ureq::Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(timeout_s)))
                    .http_status_as_error(false)
                    .max_redirects(0);
                // Managed translation traffic must stay on loopback even if
                // the machine has a proxy or a test server returns a redirect.
                let builder = if local { builder.proxy(None) } else { builder };
                builder.build().new_agent()
            })
            .clone()
    })
}

#[derive(Clone)]
pub struct HttpResult {
    pub status: u16,
    pub body: String,
    pub retry_after: Option<Duration>,
}

fn retry_after(value: &str) -> Option<Duration> {
    let value = value.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let date = chrono::NaiveDateTime::parse_from_str(value, "%a, %d %b %Y %H:%M:%S GMT").ok()?;
    Some(
        (date.and_utc() - chrono::Utc::now())
            .to_std()
            .unwrap_or_default(),
    )
}

/// One HTTP call. Connection/timeout errors become Err; any HTTP status
/// (including 4xx/5xx) is returned so callers can *read* the error body.
pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, String)],
    body: Option<&Value>,
    timeout_s: u64,
) -> anyhow::Result<HttpResult> {
    request_with_agent(method, url, headers, body, timeout_s, false)
}

pub(crate) fn request_managed(
    url: &str,
    body: &Value,
    timeout_s: u64,
) -> anyhow::Result<HttpResult> {
    request_with_agent("POST", url, &[], Some(body), timeout_s, true)
}

fn request_with_agent(
    method: &str,
    url: &str,
    headers: &[(&str, String)],
    body: Option<&Value>,
    timeout_s: u64,
    local: bool,
) -> anyhow::Result<HttpResult> {
    let json_bytes = match body {
        Some(b) => serde_json::to_vec(b)?,
        None => Vec::new(),
    };
    let t0 = Instant::now();
    let agent = agent_for(timeout_s, local);
    let out = if method == "GET" {
        let mut rb = agent.get(url);
        for (k, v) in headers {
            rb = rb.header(*k, v.as_str());
        }
        rb.call()
    } else {
        let mut rb = agent.post(url);
        if body.is_some() {
            rb = rb.header("Content-Type", "application/json");
        }
        for (k, v) in headers {
            rb = rb.header(*k, v.as_str());
        }
        rb.send(json_bytes.as_slice())
    }
    .and_then(|resp| {
        let status = resp.status().as_u16();
        let retry_after = resp
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .and_then(retry_after);
        let body = resp
            .into_body()
            .with_config()
            .limit(64 * 1024 * 1024)
            .lossy_utf8(true)
            .read_to_string();
        // A failed success body can be retried as a transport failure. For
        // an HTTP error, status and Retry-After still matter without a body.
        let body = if (200..300).contains(&status) {
            body?
        } else {
            body.unwrap_or_default()
        };
        Ok(HttpResult {
            status,
            body: redact_response_key(body, headers),
            retry_after,
        })
    });
    match out {
        Ok(r) => Ok(r),
        Err(e) => {
            telemetry::log_debug(&format!(
                "http {method} {url} failed after {:.1}s: {e}",
                t0.elapsed().as_secs_f64()
            ));
            Err(anyhow::anyhow!("transport error: {e}"))
        }
    }
}

// Some services echo an invalid credential in a response. Remove the original
// key before that body can reach Activity, the wire log or trace files.
fn redact_response_key(body: String, headers: &[(&str, String)]) -> String {
    let Some(key) = headers
        .iter()
        .find_map(|(name, value)| {
            if name.eq_ignore_ascii_case("authorization") {
                value.strip_prefix("Bearer ")
            } else if name.eq_ignore_ascii_case("x-api-key") {
                Some(value.as_str())
            } else {
                None
            }
        })
        .filter(|key| !key.is_empty())
    else {
        return body;
    };
    let escaped_key = json!(key).to_string();
    let escaped_key = &escaped_key[1..escaped_key.len() - 1];
    if !body.contains(key) && !body.contains(escaped_key) {
        return body;
    }
    fn redact(value: &mut Value, key: &str) {
        match value {
            Value::String(text) => *text = text.replace(key, "[redacted]"),
            Value::Array(items) => items.iter_mut().for_each(|value| redact(value, key)),
            Value::Object(object) => object.values_mut().for_each(|value| redact(value, key)),
            _ => {}
        }
    }
    match serde_json::from_str(&body) {
        Ok(mut value) => {
            redact(&mut value, key);
            value.to_string()
        }
        Err(_) => body
            .replace(escaped_key, "[redacted]")
            .replace(key, "[redacted]"),
    }
}

pub fn auth_headers(key: &str, style: &str) -> Vec<(&'static str, String)> {
    if key.is_empty() {
        return vec![];
    }
    if style == "x-api-key" {
        vec![("x-api-key", key.to_string())]
    } else {
        vec![("Authorization", format!("Bearer {key}"))]
    }
}

/// "http://host:port/v1" and "http://host:port" name one endpoint; this
/// client appends /v1/... itself, so a stored /v1 suffix is stripped once.
pub fn normalize_base(url: &str) -> String {
    let mut b = url.trim().trim_end_matches('/').to_string();
    while b.ends_with("/v1") {
        b.truncate(b.len() - 3);
        b = b.trim_end_matches('/').to_string();
    }
    b
}

// ---------------------------------------------------------------------------
// Profile
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
pub struct Profile {
    pub base: String,
    pub model: String,
    pub dialect: String, // ollama | llama_cpp | openai | unknown
    pub auth: String,    // bearer | x-api-key | none
    pub server_version: String,
    pub loaded: Option<bool>,
    pub n_ctx: Option<i64>,
    pub total_slots: Option<i64>,
    pub busy_slots: Option<i64>,
    pub model_names: Vec<String>,
    pub model_sizes: Map<String, Value>,
    pub project_names: Map<String, Value>,
    pub loaded_names: Vec<String>,
    pub model_caps: Map<String, Value>,
    pub thinking: Option<bool>,
    pub think_knob: Option<Value>,
    pub json_mode: Option<String>, // json_schema | json_object | None
    pub verified: Map<String, Value>,
    pub measured: Map<String, Value>,
    pub notes: Vec<String>,
    pub discovered_at: f64,
    pub probed_ok: bool,
}

/// The pinned server uses a native root-array schema, leaving the array prompt
/// and the unconstrained retry compatible with the exact same messages.
pub(crate) fn managed_array_schema(count: usize) -> Value {
    json!({
        "type": "array",
        "items": {"type": "string"},
        "minItems": count,
        "maxItems": count,
    })
}

pub(crate) fn managed_profile(
    base: String,
    model: &str,
    prompt: &crate::runtime::PromptProfile,
) -> Profile {
    use crate::runtime::{OutputConstraint, ReasoningOff};
    Profile {
        base,
        model: model.into(),
        dialect: "llama_cpp".into(),
        server_version: crate::runtime::LLAMA_CPP_TAG.into(),
        n_ctx: Some(i64::from(prompt.context_budget_tokens)),
        think_knob: match prompt.reasoning_off {
            ReasoningOff::None => None,
            ReasoningOff::Template => {
                Some(json!({"chat_template_kwargs": {"enable_thinking": false}}))
            }
            ReasoningOff::Budget => Some(json!({"thinking_budget_tokens": 0})),
        },
        json_mode: (prompt.output_constraint == OutputConstraint::ExactArray)
            .then(|| "json_schema".into()),
        ..Profile::default()
    }
}

fn as_str_vec(v: Option<&Value>) -> Vec<String> {
    v.and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|m| m.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn as_map(v: Option<&Value>) -> Map<String, Value> {
    v.and_then(|x| x.as_object()).cloned().unwrap_or_default()
}

impl Profile {
    pub fn key(&self) -> String {
        format!("{}|{}", self.base, self.model)
    }

    pub fn note(&mut self, msg: &str) {
        if !self.notes.iter().any(|n| n == msg) {
            self.notes.push(msg.to_string());
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "base": self.base, "model": self.model, "dialect": self.dialect,
            "auth": self.auth, "server_version": self.server_version,
            "loaded": self.loaded, "n_ctx": self.n_ctx,
            "total_slots": self.total_slots, "busy_slots": self.busy_slots,
            "model_names": self.model_names, "model_sizes": self.model_sizes,
            "project_names": self.project_names, "loaded_names": self.loaded_names,
            "model_caps": self.model_caps, "thinking": self.thinking,
            "think_knob": self.think_knob, "json_mode": self.json_mode,
            "verified": self.verified, "measured": self.measured,
            "notes": self.notes, "discovered_at": self.discovered_at,
            "probed_ok": self.probed_ok,
            "verdict_version": VERDICT_VERSION,
        })
    }

    /// Whether the reasoning probe has ever measured this model under the current
    /// definition. What it prevents is the opposite error to trusting a stale
    /// verdict: a model that was measured and came back inconclusive must not be
    /// asked again on every run, or a slow alias never gets a batch translated.
    pub fn measured_reasoning(&self) -> bool {
        self.verified.get("reason_probe").and_then(|x| x.as_i64()) == Some(VERDICT_VERSION)
    }

    pub fn from_value(v: &Value) -> Profile {
        let g = |k: &str| v.get(k);
        let s = |k: &str| g(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        // What a stored `thinking` *means* depends on how it was measured, so the
        // record says which measurement wrote it. Verdicts from before the reasoning
        // probe asked a translation-shaped question are dropped rather than read
        // under the new meaning: the first one asked for "exactly: OK", which aliases
        // that spend most of their tokens on private reasoning answered promptly, so
        // every verdict stored under it claims "does not think" about models that do
        // — including in the Settings menu, which would advertise it as a fact.
        let version = g("verdict_version").and_then(|x| x.as_i64()).unwrap_or(1);
        let mut prof = Profile {
            base: s("base"),
            model: s("model"),
            dialect: {
                let d = s("dialect");
                if d.is_empty() {
                    "unknown".into()
                } else {
                    d
                }
            },
            auth: {
                let a = s("auth");
                if a.is_empty() {
                    "none".into()
                } else {
                    a
                }
            },
            server_version: s("server_version"),
            loaded: g("loaded").and_then(|x| x.as_bool()),
            n_ctx: g("n_ctx").and_then(|x| x.as_i64()),
            total_slots: g("total_slots").and_then(|x| x.as_i64()),
            busy_slots: g("busy_slots").and_then(|x| x.as_i64()),
            model_names: as_str_vec(g("model_names")),
            model_sizes: as_map(g("model_sizes")),
            project_names: as_map(g("project_names")),
            loaded_names: as_str_vec(g("loaded_names")),
            model_caps: as_map(g("model_caps")),
            thinking: g("thinking").and_then(|x| x.as_bool()),
            think_knob: g("think_knob").cloned(),
            json_mode: g("json_mode").and_then(|x| x.as_str()).map(String::from),
            verified: as_map(g("verified")),
            measured: as_map(g("measured")),
            notes: as_str_vec(g("notes")),
            discovered_at: g("discovered_at").and_then(|x| x.as_f64()).unwrap_or(0.0),
            probed_ok: g("probed_ok").and_then(|x| x.as_bool()).unwrap_or(false),
        };
        if version != VERDICT_VERSION {
            prof.thinking = None;
            prof.think_knob = None;
            // Only the thinking verdicts go. Which grammar mode a server accepts was
            // measured the same way then as now, and re-asking costs a generation
            // call each.
            prof.verified.retain(|k, _| !k.starts_with("think_off:"));
        }
        prof
    }

    pub fn ctx_per_slot(&self) -> Option<i64> {
        match (self.n_ctx, self.total_slots) {
            (Some(n), Some(t)) if t > 0 => Some(n / t.max(1)),
            (n, _) => n,
        }
    }
}

// ---------------------------------------------------------------------------
// Store (~/.rpg-translator/providers.json)
// ---------------------------------------------------------------------------

pub fn providers_path() -> std::path::PathBuf {
    app_dir().join("providers.json")
}

const PROVIDERS_VERSION: u64 = 1;

fn load_store_at(path: &std::path::Path) -> anyhow::Result<Map<String, Value>> {
    let mut store = crate::config::read_object(path)?.unwrap_or_default();
    crate::config::check_version(
        store.get("providers_version"),
        &path.display().to_string(),
        PROVIDERS_VERSION,
    )?;
    store.shift_remove("providers_version");
    Ok(store)
}

fn load_store(log: &mut dyn FnMut(&str)) -> Map<String, Value> {
    match load_store_at(&providers_path()) {
        Ok(store) => store,
        Err(e) => {
            log(&format!("could not use the saved provider profiles: {e:#}"));
            Map::new()
        }
    }
}

fn store_profile_at(path: &std::path::Path, prof: &Profile) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let _lock = crate::config::lock_file(&path.with_extension("json.lock"))?;
    let mut store = load_store_at(path)?;
    store.insert("providers_version".into(), PROVIDERS_VERSION.into());
    store.insert(prof.key(), prof.to_value());
    crate::config::atomic_write(path, &serde_json::to_vec_pretty(&store)?)
}

pub fn store_profile(prof: &Profile) {
    if let Err(e) = store_profile_at(&providers_path(), prof) {
        eprintln!("could not save provider profiles: {e:#}");
    }
}

fn profile_in(store: &Map<String, Value>, base: &str, model: &str) -> Option<Profile> {
    store
        .get(&format!("{}|{}", base.trim_end_matches('/'), model))
        .map(Profile::from_value)
}

/// Every model name recorded for one endpoint, gathered from the profiles earlier
/// probes wrote. Split from [`cached_models`] so it can be tested without writing a
/// providers.json into whoever's home directory the tests happen to run in.
fn models_in(store: &Map<String, Value>, base: &str) -> Vec<String> {
    let base = base.trim_end_matches('/');
    let mut out: Vec<String> = store
        .iter()
        .filter_map(|(k, v)| {
            k.split_once('|')
                .filter(|(b, _)| *b == base)
                .map(|_| Profile::from_value(v))
        })
        .flat_map(|p| p.model_names)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// What earlier probes measured about each model on one endpoint: `Some(true)`
/// reasons before it answers, `Some(false)` answers straight away, `None` was asked
/// and could not tell. Keyed per endpoint because the same alias name on a different
/// server is a different answer — which is the whole reason the picker annotates
/// rather than shipping a table of model names it has never met.
fn verdicts_in(store: &Map<String, Value>, base: &str) -> Vec<(String, Option<bool>)> {
    let base = base.trim_end_matches('/');
    let mut out: Vec<(String, Option<bool>)> = store
        .iter()
        .filter_map(|(k, v)| {
            let (b, model) = k.split_once('|')?;
            (b == base && !model.is_empty())
                .then(|| (model.to_string(), Profile::from_value(v).thinking))
        })
        .collect();
    out.sort();
    out
}

/// The model names already known for this endpoint, no network involved: the
/// Settings menu fills from these the moment it opens, so the list is there with the
/// server switched off and on a machine that has never been able to reach it.
pub fn cached_models(base: &str) -> Vec<String> {
    models_in(&load_store(&mut |message| eprintln!("{message}")), base)
}

/// The thinking verdicts already measured for this endpoint's models. See
/// [`verdicts_in`] for what the three states mean.
pub fn thinking_verdicts(base: &str) -> Vec<(String, Option<bool>)> {
    verdicts_in(&load_store(&mut |message| eprintln!("{message}")), base)
}

// ---------------------------------------------------------------------------
// Discovery: dialect, model list, capacity
// ---------------------------------------------------------------------------

fn deep_find_int(v: &Value, names: &[&str]) -> Option<i64> {
    match v {
        Value::Object(o) => {
            for (k, val) in o {
                if let Some(i) = val.as_i64() {
                    let kl = k.to_lowercase();
                    if names.iter().any(|n| kl.contains(n)) {
                        return Some(i);
                    }
                }
            }
            o.values().find_map(|val| deep_find_int(val, names))
        }
        Value::Array(a) => a.iter().find_map(|x| deep_find_int(x, names)),
        _ => None,
    }
}

fn contains_any(name: &str, parts: &[&str]) -> bool {
    let l = name.to_lowercase();
    parts.iter().any(|p| l.contains(p))
}

/// Auth-aware GET that remembers which header style worked (mutates `style`).
/// `reachable` flips true the first time the server answers at all.
fn ep_get(
    base: &str,
    path: &str,
    key: &str,
    style: &mut String,
    timeout_s: u64,
    reachable: &mut bool,
) -> Option<Value> {
    let mut styles = vec![];
    if !key.is_empty() {
        styles.push(style.clone());
        for s in ["bearer", "x-api-key"] {
            if !styles.iter().any(|x| x == s) {
                styles.push(s.to_string());
            }
        }
    } else {
        styles.push("none".to_string());
    }
    for st in styles {
        let hdrs = auth_headers(if st == "none" { "" } else { key }, &st);
        match request("GET", &format!("{base}{path}"), &hdrs, None, timeout_s) {
            Ok(res) => {
                *reachable = true;
                if res.status == 401 || res.status == 403 {
                    continue;
                }
                if !(200..300).contains(&res.status) {
                    return None;
                }
                let data = serde_json::from_str(&res.body).ok()?;
                if st != "none" && !key.is_empty() {
                    *style = st;
                }
                return Some(data);
            }
            Err(_) => continue,
        }
    }
    None
}

/// The names an endpoint will serve, and nothing else.
///
/// [`probe`] learns far more — dialect, thinking, grammar modes — and pays for it
/// with several generation calls, which is much too expensive for a menu that only
/// needs a list. Both listing routes are tried because the dialect is not known until
/// something answers: Ollama serves `/api/tags`, everything else `/v1/models`.
///
/// An empty list means it could not be asked, not that the server has no models —
/// which is why the caller keeps the typed field rather than trusting a blank menu.
pub fn list_models(base: &str, api_key: &str) -> Vec<String> {
    let base = normalize_base(base);
    let mut style = "bearer".to_string();
    let mut reachable = false;
    for path in ["/v1/models", "/api/tags"] {
        let Some(v) = ep_get(&base, path, api_key, &mut style, 8, &mut reachable) else {
            continue;
        };
        let names: Vec<String> = v
            .get("data")
            .or_else(|| v.get("models"))
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|m| {
                m.get("id")
                    .or_else(|| m.get("name"))
                    .and_then(|x| x.as_str())
            })
            .map(|s| s.to_string())
            .collect();
        if !names.is_empty() {
            return names;
        }
    }
    Vec::new()
}

/// The menu probes only numeric addresses chosen by the caller, independent
/// of environment proxies and redirects. An open port is not service evidence.
pub(crate) fn discover_service(target: SocketAddrV4) -> Option<Service> {
    discover_service_at(target, target.port())
}

fn discover_service_at(target: SocketAddrV4, standard_port: u16) -> Option<Service> {
    let deadline = Instant::now() + Duration::from_millis(350);
    let address = format!("http://{target}");
    let get = |path: &str| -> Option<Value> {
        let remaining = deadline.checked_duration_since(Instant::now())?;
        let agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(remaining))
            .build()
            .new_agent();
        let mut response = agent.get(format!("{address}{path}")).call().ok()?;
        if !response.status().is_success() {
            return None;
        }
        response
            .body_mut()
            .with_config()
            .limit(256 * 1024)
            .read_json()
            .ok()
    };
    let service = |name, models| {
        Some(Service {
            name,
            address: address.clone(),
            models,
        })
    };
    let models = |data: &Value, field: &str| {
        let mut found = data
            .get(field)?
            .as_array()?
            .iter()
            .filter_map(|model| {
                model
                    .get("id")
                    .or_else(|| model.get("model"))
                    .or_else(|| model.get("name"))
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>();
        found.sort();
        found.dedup();
        Some(found)
    };
    if standard_port == 11434 {
        if let Some(names) = get("/api/tags").and_then(|data| models(&data, "models")) {
            return service("Ollama", names);
        }
    }
    if let Some((data, names)) =
        get("/v1/models").and_then(|data| models(&data, "data").map(|names| (data, names)))
    {
        let entries = data["data"].as_array()?;
        if names.is_empty() && (!entries.is_empty() || data["object"] != "list") {
            return None;
        }
        let owner = |product: &str| {
            entries.iter().any(|m| {
                m["owned_by"]
                    .as_str()
                    .is_some_and(|s| s.to_ascii_lowercase().contains(product))
            })
        };
        let name = if owner("vllm") {
            "vLLM"
        } else if owner("llama.cpp") || owner("llamacpp") {
            "llama.cpp"
        } else if owner("lmstudio") || owner("lm studio") {
            "LM Studio"
        } else if owner("koboldcpp") {
            "KoboldCpp"
        } else if owner("ollama") {
            "Ollama"
        } else if entries.iter().any(|m| {
            m["owned_by"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("jan"))
        }) {
            "Jan"
        } else {
            match standard_port {
                1234 if get("/api/v0/models").is_some_and(|v| v["data"].is_array()) => "LM Studio",
                8080 if get("/props").is_some_and(|v| {
                    v["default_generation_settings"].is_object() || v["build_commit"].is_string()
                }) =>
                {
                    "llama.cpp"
                }
                5001 if get("/api/extra/version").is_some_and(|v| {
                    v["result"]
                        .as_str()
                        .is_some_and(|s| s.to_ascii_lowercase().contains("koboldcpp"))
                }) =>
                {
                    "KoboldCpp"
                }
                8000 if get("/version").is_some_and(|v| v["version"].is_string()) => "vLLM",
                _ => "OpenAI-compatible",
            }
        };
        return service(name, names);
    }
    if standard_port != 11434 {
        if let Some(names) = get("/api/tags").and_then(|data| models(&data, "models")) {
            return service("Ollama", names);
        }
    }
    if standard_port == 5001 {
        let version = get("/api/extra/version")?;
        if version["result"]
            .as_str()
            .is_some_and(|s| s.to_ascii_lowercase().contains("koboldcpp"))
        {
            let model = get("/api/v1/model")?;
            let name = model["result"].as_str()?.to_owned();
            return service("KoboldCpp", vec![name]);
        }
    }
    None
}

/// Check a fresh connection, even if the previous provider verdict is cached.
/// Verify with a synthetic completion, since some services expose a public
/// model list but require authorization to translate. No game text is sent.
pub(crate) fn test_connection(base: &str, model: &str, key: &str) -> anyhow::Result<String> {
    let resolved;
    let model = if model.is_empty() {
        let names = list_models(base, key);
        resolved = names.iter().find(|&name| name == crate::config::DEFAULT_MODEL)
            .or_else(|| names.first()).cloned()
            .context("The service did not list any models. Check its address and API key, or enter a model name.")?;
        resolved.as_str()
    } else {
        model
    };
    let body = call_body(model, "Reply with exactly: OK", 16, None);
    for style in if key.is_empty() {
        &["none"][..]
    } else {
        &["bearer", "x-api-key"][..]
    } {
        let response = request(
            "POST",
            &format!("{base}/v1/chat/completions"),
            &auth_headers(key, style),
            Some(&body),
            20,
        )?;
        if response.status == 401 || response.status == 403 {
            continue;
        }
        anyhow::ensure!(
            (200..300).contains(&response.status),
            "The connection test returned HTTP {}.",
            response.status
        );
        let data: Value = serde_json::from_str(&response.body)
            .context("The service did not return a chat response.")?;
        anyhow::ensure!(
            data["choices"][0]["message"].is_object(),
            "The service did not return a chat response."
        );
        return Ok(model.into());
    }
    anyhow::bail!("The service rejected the API key.")
}

/// Probe an endpoint; never raises — unreachable yields `probed_ok == false`.
pub fn probe(base: &str, api_key: &str, log: &mut dyn FnMut(&str)) -> Profile {
    let t0 = Instant::now();
    let mut prof = Profile {
        base: base.trim_end_matches('/').to_string(),
        dialect: "unknown".into(),
        auth: "none".into(),
        ..Default::default()
    };
    let mut style = "bearer".to_string();
    let mut reachable = false;
    let b = prof.base.clone();
    macro_rules! get {
        ($path:expr, $timeout:expr) => {
            ep_get(&b, $path, api_key, &mut style, $timeout, &mut reachable)
        };
    }

    if let Some(v) = get!("/api/version", 8) {
        prof.dialect = "ollama".into();
        prof.server_version = v
            .get("version")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
    }
    if let Some(v) = get!("/props", 8) {
        if prof.dialect == "unknown" {
            prof.dialect = "llama_cpp".into();
        }
        prof.n_ctx = deep_find_int(&v, &["n_ctx", "nctx"]).or(prof.n_ctx);
        if prof.server_version.is_empty() {
            prof.server_version = v
                .get("build_commit")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
        }
    }
    if prof.dialect == "unknown" {
        prof.dialect = "openai".into();
    }

    let mut names = Vec::new();
    if prof.dialect == "ollama" {
        if let Some(v) = get!("/api/tags", 8) {
            for m in v
                .get("models")
                .and_then(|x| x.as_array())
                .cloned()
                .unwrap_or_default()
            {
                if let Some(n) = m.get("name").and_then(|x| x.as_str()) {
                    names.push(n.to_string());
                    if let Some(sz) = m.get("size") {
                        prof.model_sizes.insert(n.into(), sz.clone());
                    }
                    let fam = m
                        .get("details")
                        .and_then(|d| d.get("family"))
                        .and_then(|f| f.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| n.split(':').next().unwrap_or(n).to_string());
                    prof.project_names.insert(n.into(), Value::String(fam));
                }
            }
        }
        if let Some(v) = get!("/api/ps", 8) {
            let mut ln: Vec<String> = v
                .get("models")
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            ln.sort();
            prof.loaded_names = ln;
            if !names.is_empty() {
                prof.loaded = Some(!prof.loaded_names.is_empty());
            }
        }
    } else {
        if let Some(v) = get!("/v1/models", 8) {
            let arr = v
                .get("data")
                .or_else(|| v.get("models"))
                .and_then(|x| x.as_array())
                .cloned()
                .unwrap_or_default();
            for m in arr {
                let Some(n) = m
                    .get("id")
                    .or_else(|| m.get("name"))
                    .and_then(|x| x.as_str())
                    .map(String::from)
                else {
                    continue;
                };
                names.push(n.clone());
                if let Some(sz) = m.get("size") {
                    prof.model_sizes.insert(n.clone(), sz.clone());
                }
                let owner = m
                    .get("owned_by")
                    .and_then(|x| x.as_str())
                    .map(String::from)
                    .unwrap_or_else(|| n.split('/').next().unwrap_or(&n).to_string());
                prof.project_names.insert(n.clone(), Value::String(owner));
                if m.get("loaded").and_then(|x| x.as_bool()).unwrap_or(false) {
                    prof.loaded = Some(true);
                }
            }
        }
    }
    prof.model_names = names;
    if !api_key.is_empty() {
        prof.auth = style.clone();
    }

    if let Some(v) = get!("/slots", 8) {
        if let Some(a) = v.as_array() {
            prof.total_slots = Some(a.len() as i64);
            prof.busy_slots = Some(
                a.iter()
                    .filter(|s| {
                        s.get("status")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_lowercase()
                            != "idle"
                    })
                    .count() as i64,
            );
        }
    }
    if prof.n_ctx.is_none() {
        if let Some(v) = get!("/server_info", 8) {
            prof.n_ctx = deep_find_int(&v, &["max_model_len", "n_ctx", "nctx"]);
        }
    }
    prof.probed_ok = reachable;
    if !reachable {
        prof.note(&format!("endpoint unreachable at {}", prof.base));
    }
    prof.discovered_at = now_epoch();
    log(&format!(
        "provider: {} dialect={} models={} version={}",
        prof.base,
        prof.dialect,
        prof.model_names.len(),
        if prof.server_version.is_empty() {
            "?"
        } else {
            &prof.server_version
        }
    ));
    telemetry::log_pipeline_event(
        "provider_probe",
        None,
        None,
        None,
        Some(
            json!({"base": prof.base, "dialect": prof.dialect, "models": prof.model_names.len(),
                    "version": prof.server_version, "reachable": reachable,
                    "n_ctx": prof.n_ctx, "slots": prof.total_slots}),
        ),
        Some(t0.elapsed().as_secs_f64()),
        reachable,
        None,
    );
    prof
}

fn now_epoch() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

// ---------------------------------------------------------------------------
// Knob verification by measurement (measure, do not guess)
// ---------------------------------------------------------------------------

fn think_knob_candidates(dialect: &str) -> Vec<Value> {
    match dialect {
        "ollama" => vec![
            json!({"think": false}),
            json!({"chat_template_kwargs": {"thinking": false}}),
            json!({"chat_template_kwargs": {"enable_thinking": false}}),
        ],
        "llama_cpp" => vec![
            json!({"chat_template_kwargs": {"enable_thinking": false}}),
            json!({"chat_template_kwargs": {"thinking": false}}),
            json!({"thinking_budget": 0}),
        ],
        _ => vec![
            // Prefer a level-aware API when the measured off setting works.
            json!({"reasoning_effort": "none"}),
            json!({"chat_template_kwargs": {"enable_thinking": false}}),
            json!({"thinking_budget": 0}),
            json!({"reasoning_effort": "minimal"}),
        ],
    }
}

/// What one capability probe measured about a model's thinking pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reasoning {
    pub completion_tokens: i64,
    pub content_chars: usize,
    /// The server handed back a non-null `reasoning` / `reasoning_content` field.
    pub reasoning_field: bool,
    /// The reply stopped because it ran out of budget.
    pub truncated: bool,
    /// No text the user would ever read came back.
    pub empty: bool,
}

impl Reasoning {
    /// Did this reply spend its budget thinking?
    ///
    /// The test this replaced asked whether the content was empty, or whether a
    /// reasoning field was present *and* the reply had been truncated — a shape a
    /// reasoning model dodges by answering a trivial prompt in 28 tokens after 93
    /// characters of deliberation. That measurement is what let a profile record
    /// `"thinking": false` about an endpoint measured writing 14 213 completion
    /// tokens for a 10-string batch, nine-tenths of them private reasoning, so
    /// the answer has to be a ratio: reasoning is whatever the tokens went on
    /// when the visible answer was not that long.
    pub fn thinks(&self) -> bool {
        self.reasoning_field
            || (self.truncated && self.empty)
            || (self.completion_tokens > 24
                && self.completion_tokens as f64 > self.content_chars as f64 / 3.0 + 24.0)
    }

    /// Roughly how many generated tokens per token of visible answer — the
    /// multiplier every batch pays. `/ 3.0` is the usual chars-per-token for game
    /// text in either direction, which is close enough to call 40x or 1x.
    pub fn tokens_per_visible(&self) -> f64 {
        let visible = (self.content_chars as f64 / 3.0).max(1.0);
        self.completion_tokens as f64 / visible
    }

    pub fn to_value(&self) -> Value {
        json!({
            "completion_tokens": self.completion_tokens,
            "content_chars": self.content_chars,
            "reasoning_field": self.reasoning_field,
            "tokens_per_visible": (self.tokens_per_visible() * 10.0).round() / 10.0,
            "thinking": self.thinks(),
        })
    }

    /// A sentence a person can act on, quoted straight into the run log.
    pub fn describe(&self) -> String {
        format!(
            "{} tokens for a {}-character answer (~{}x the answer's length)",
            self.completion_tokens,
            self.content_chars,
            self.tokens_per_visible().round() as i64
        )
    }
}

/// Read the thinking numbers out of a completion response.
pub fn measure_reasoning(data: &Value) -> Reasoning {
    let Some(choice) = data.get("choices").and_then(|c| c.get(0)) else {
        // No choice at all: the probe cannot say, and "cannot say" must not be
        // recorded as "does not think" — that is the mistake being repaired.
        return Reasoning {
            completion_tokens: 0,
            content_chars: 0,
            reasoning_field: true,
            truncated: false,
            empty: true,
        };
    };
    let msg = choice.get("message").cloned().unwrap_or(Value::Null);
    let content = msg.get("content").and_then(|c| c.as_str()).unwrap_or("");
    let finish = choice
        .get("finish_reason")
        .and_then(|f| f.as_str())
        .unwrap_or("");
    Reasoning {
        completion_tokens: data
            .get("usage")
            .and_then(|u| u.get("completion_tokens"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0),
        content_chars: content.chars().count(),
        reasoning_field: ["reasoning", "reasoning_content"].iter().any(|key| {
            let field = &msg[*key];
            !field.is_null() && field.as_str().is_none_or(|text| !text.trim().is_empty())
        }),
        truncated: finish == "length",
        empty: content.trim().is_empty(),
    }
}

/// A probe prompt holding a real translation job.
///
/// The thinking pass scales with how hard the request is, so the capability
/// probe has to look like the work it is judging. "Reply with exactly: OK" asks
/// for nothing to think about and measures the wrong answer about any model that
/// is going to be handed dialogue.
const REASONING_PROBE: &str = "Translate this JSON array of 4 English strings to Spanish. \
     Return a JSON array of exactly 4 translated strings, nothing else.\n\
     [\"The old mill is not safe at night.\", \"Do you still have the key?\", \
     \"Wait for me there!\", \"This weapon cannot be used anymore.\"]";

/// Which measurement wrote a capability verdict.
///
/// Bumped whenever what a stored field *means* changes, because a verdict is only as
/// good as the question that produced it: the first reasoning probe asked a model to
/// "reply with exactly: OK", which reasoning aliases answered promptly after thinking
/// at length, so everything written under it records "does not think" about models
/// that spend most of their output thinking. [`Profile::from_value`] drops those;
/// reading them under a new meaning is how a wrong answer outlives its bug.
// v4 also treats empty reasoning fields as absent and probes level-aware
// controls first.
const VERDICT_VERSION: i64 = 4;

enum ProbeFailure {
    Authentication,
    NoReply,
}

/// One warm-up call, distinguishing rejected credentials from other failures.
fn probe_call(
    base: &str,
    api_key: &str,
    style: &str,
    model: &str,
    body: &Value,
    timeout_s: u64,
    trace_api: bool,
) -> Result<Value, ProbeFailure> {
    let t0 = Instant::now();
    let hdrs = auth_headers(api_key, style);
    let req = request(
        "POST",
        &format!("{base}/v1/chat/completions"),
        &hdrs,
        Some(body),
        timeout_s,
    );
    match req {
        Ok(r) if (200..300).contains(&r.status) => {
            serde_json::from_str(&r.body).map_err(|_| ProbeFailure::NoReply)
        }
        Ok(r) => {
            let error = if trace_api {
                format!(
                    "http {}: {}",
                    r.status,
                    r.body.chars().take(300).collect::<String>()
                )
            } else {
                format!("http {}", r.status)
            };
            telemetry::log_api_call(
                "/v1/chat/completions",
                "POST",
                Some(r.status),
                0,
                r.body.len(),
                t0.elapsed().as_secs_f64(),
                false,
                Some(&error),
                model,
                None,
                0,
                Some(Map::from_iter([(
                    "detail".to_string(),
                    json!("knob_verify"),
                )])),
            );
            Err(match r.status {
                401 | 403 => ProbeFailure::Authentication,
                _ => ProbeFailure::NoReply,
            })
        }
        Err(e) => {
            telemetry::log_api_call(
                "/v1/chat/completions",
                "POST",
                None,
                0,
                0,
                t0.elapsed().as_secs_f64(),
                false,
                Some(&e.to_string()),
                model,
                None,
                0,
                Some(Map::from_iter([(
                    "detail".to_string(),
                    json!("knob_verify"),
                )])),
            );
            Err(ProbeFailure::NoReply)
        }
    }
}

fn call_body(model: &str, user_msg: &str, max_tokens: u64, extra: Option<&Value>) -> Value {
    let mut body = json!({
        "model": model,
        "messages": [{"role": "user", "content": user_msg}],
        "temperature": 0.0,
        "max_tokens": max_tokens,
    });
    if let Some(e) = extra.and_then(|e| e.as_object()) {
        let m = body.as_object_mut().unwrap();
        for (k, v) in e {
            m.insert(k.clone(), v.clone());
        }
    }
    body
}

/// Warm-up measurements: thinking-off knob, then JSON grammar mode. One
/// variable per call; results land in `think_knob` / `json_mode`.
///
/// `probe_wait` is how long one probe may take, and it belongs to the caller
/// because it belongs to the endpoint. With a hard 90 s ceiling, these probes
/// timed out against an alias measured answering a real batch in 193 s — and a
/// profile with no verdict is read downstream as "does not think", the exact
/// mistake this function exists to stop. So the ceiling follows the configured
/// `timeout`, clamped to keep a fresh profile's setup bounded.
fn verify_knobs(
    prof: &mut Profile,
    api_key: &str,
    probe_wait: u64,
    trace_api: bool,
    log: &mut dyn FnMut(&str),
) {
    if prof.base.is_empty() {
        return;
    }
    let style = if prof.auth == "x-api-key" {
        "x-api-key"
    } else {
        "bearer"
    };
    let probe_model = if !prof.model.is_empty() {
        prof.model.clone()
    } else {
        prof.model_names.first().cloned().unwrap_or_default()
    };
    let base = prof.base.clone();
    let call = |extra: Option<&Value>, msg: &str, mt: u64| {
        let body = call_body(&probe_model, msg, mt, extra);
        probe_call(
            &base,
            api_key,
            style,
            &probe_model,
            &body,
            probe_wait,
            trace_api,
        )
    };

    // -- thinking off --------------------------------------------------------
    // Measured on a translation-shaped prompt under a 512-token ceiling: room
    // for a direct answer, nowhere near room for a thinking pass, which is what
    // makes the ratio legible. That ceiling is this probe's own — a translation
    // request carries no token limit of any kind.
    let baseline = match call(None, REASONING_PROBE, 512) {
        Ok(reply) => Some(reply),
        Err(ProbeFailure::Authentication) => {
            log("provider: the service rejected the API key. Check the connection's credentials.");
            return;
        }
        Err(ProbeFailure::NoReply) => None,
    };
    if let Some(data) = baseline {
        let probe = measure_reasoning(&data);
        prof.thinking = Some(probe.thinks());
        prof.measured.insert("reasoning".into(), probe.to_value());
        prof.verified
            .insert("baseline".into(), json!(!probe.thinks()));
        prof.verified
            .insert("reason_probe".into(), json!(VERDICT_VERSION));
        if probe.thinks() {
            log(&format!(
                "provider: this model reasons by default - measured {}",
                probe.describe()
            ));
            for knob in think_knob_candidates(&prof.dialect) {
                let desc = serde_json::to_string(&knob).unwrap_or_default();
                // A probe that never answered is *unknown*, not "this knob does
                // not work": recorded as false it would be stored and trusted, and
                // the one endpoint feature this file is meant to measure would be
                // decided by a timeout.
                let verdict = call(Some(&knob), REASONING_PROBE, 512)
                    .ok()
                    .map(|d| !measure_reasoning(&d).thinks());
                prof.verified.insert(
                    format!("think_off:{desc}"),
                    match verdict {
                        Some(b) => json!(b),
                        None => Value::Null,
                    },
                );
                if verdict == Some(true) {
                    prof.think_knob = Some(knob);
                    log(&format!("provider: thinking-off knob verified: {desc}"));
                    break;
                }
            }
            if prof.think_knob.is_none() {
                // The one sentence that turns a five-day run into a config edit:
                // the tool cannot switch this off, and only a different model can.
                prof.note("reasons by default; no request parameter switches it off");
                log(&format!(
                    "provider: no thinking-off knob works - every batch of {probe_model} pays for \
                     its thinking pass ({}). Nothing in the config changes that; `model:` names \
                     another one.",
                    probe.describe()
                ));
            }
        }
    } else {
        // Nothing to measure. Said out loud, because a profile with no verdict is
        // not a profile that says the model answers directly — and `thinking:
        // None` is read downstream as exactly that.
        prof.note(&format!(
            "could not measure thinking: no usable probe reply (deadline {probe_wait} s)"
        ));
        log(&format!(
            "provider: could not measure whether {probe_model} reasons - no usable probe reply \
             (deadline {probe_wait} s). The server's default thinking setting applies."
        ));
        // Recorded as *attempted*, so an alias too slow for the wait this config
        // allows is not asked again on every run. The note above is the honest record
        // of why there is no verdict; silence would be read as "does not think".
        prof.verified
            .insert("reason_probe".into(), json!(VERDICT_VERSION));
    }
    // -- JSON grammar mode ---------------------------------------------------
    for mode in ["json_schema", "json_object"] {
        let rf = if mode == "json_schema" {
            json!({"type": "json_schema", "json_schema": {"name": "t",
                 "schema": {"type": "object", "properties": {"a": {"type": "string"}},
                            "required": ["a"], "additionalProperties": false}}})
        } else {
            json!({"type": "json_object"})
        };
        let ok = call(
            Some(&json!({"response_format": rf})),
            "Answer with JSON {\"a\":\"ok\"}",
            64,
        )
        .ok()
        .and_then(|d| {
            let c = d
                .get("choices")?
                .get(0)?
                .get("message")?
                .get("content")?
                .as_str()?
                .to_string();
            let (i, j) = match (c.find('{'), c.rfind('}')) {
                (Some(i), Some(j)) if j > i => (i, j),
                _ => return Some(false),
            };
            let v: Value = serde_json::from_str(&c[i..=j]).ok()?;
            Some(v.is_object() && v.get("a").is_some())
        })
        .unwrap_or(false);
        prof.verified
            .insert(format!("response_format:{mode}"), json!(ok));
        if ok {
            prof.json_mode = Some(mode.to_string());
            break;
        }
    }
    if prof.discovered_at == 0.0 {
        prof.discovered_at = now_epoch();
    }
    store_profile(prof);
    telemetry::log_pipeline_event(
        "provider_verify",
        None,
        None,
        None,
        Some(
            json!({"base": prof.base, "model": prof.model, "thinking": prof.thinking,
                    "think_knob": prof.think_knob, "json_mode": prof.json_mode}),
        ),
        None,
        true,
        None,
    );
}

// ---------------------------------------------------------------------------
// Model selection + profile resolution
// ---------------------------------------------------------------------------

/// Deterministic translation-worker choice from a probed profile.
pub fn pick_model(prof: &Profile, want: &str) -> String {
    let names = &prof.model_names;
    if names.is_empty() {
        return prof.model.clone();
    }
    if names.len() == 1 {
        return names[0].clone();
    }
    if !want.is_empty() && names.iter().any(|n| n == want) {
        return want.to_string();
    }
    // The shipped default outranks the score when this endpoint actually serves
    // it. The score weighs sizes and slots, and it cannot weigh the one thing
    // that decides how long a run takes: whether a model spends nine-tenths of
    // the tokens it generates on a private thinking pass. That is why this alias
    // is the default (config::DEFAULT_MODEL), measured 39x faster batch for
    // batch on the same server.
    if names.iter().any(|n| n == crate::config::DEFAULT_MODEL) {
        return crate::config::DEFAULT_MODEL.to_string();
    }
    let measured = prof
        .measured
        .get("quality_per_sec")
        .and_then(|m| m.as_object())
        .cloned()
        .unwrap_or_default();
    let ctx_slot = prof.ctx_per_slot().unwrap_or(0);
    let loaded: std::collections::HashSet<&String> = prof.loaded_names.iter().collect();
    let mut best: Option<(String, f64)> = None;
    for n in names {
        let mut s = 0.0f64;
        let fam = prof
            .project_names
            .get(n)
            .and_then(|v| v.as_str())
            .map(String::from)
            .unwrap_or_else(|| n.split(':').next().unwrap_or(n).to_string());
        if !loaded.is_empty() {
            if loaded.contains(n) {
                s += 35.0;
            }
        } else if prof.loaded == Some(true) {
            s += 20.0;
        }
        let size = prof
            .model_sizes
            .get(n)
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if (3e9..=15e9).contains(&size) {
            s += 40.0;
        } else if size > 15e9 && size <= 30e9 {
            s += 20.0;
        } else if (1.5e9..3e9).contains(&size) {
            s += 25.0;
        } else if size > 30e9 {
            s -= 10.0;
        }
        if ctx_slot >= 4096 {
            s += 20.0;
        } else if ctx_slot >= 2048 {
            s += 10.0;
        }
        if let Some(total) = prof.total_slots {
            let idle = total - prof.busy_slots.unwrap_or(0);
            s += if idle > 0 { 10.0 } else { -30.0 };
        }
        if contains_any(n, &["embed", "whisper", "clip", "bge", "rerank"])
            || contains_any(&fam, &["embed", "whisper", "clip", "bge", "rerank"])
        {
            s -= 100.0;
        }
        if contains_any(n, &["vision", "audio", "whisper", "clip", "guard", "embed"]) {
            s -= 40.0;
        }
        let caps: Vec<String> = prof
            .model_caps
            .get(n)
            .and_then(|c| c.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if !caps.is_empty() {
            if !caps.iter().any(|c| c == "completion") {
                s -= 150.0;
            }
            if caps.iter().any(|c| c == "vision") && !caps.iter().any(|c| c == "thinking") {
                s -= 60.0;
            }
            if caps.iter().any(|c| c == "thinking") {
                s += 15.0;
            }
        }
        if contains_any(
            &format!("{n} {fam}"),
            &["coder", "code-model", "code_model"],
        ) {
            s -= 30.0;
        }
        if contains_any(n, &["reap", "mod-"]) {
            s -= 15.0;
        }
        s += measured.get(n).and_then(|v| v.as_f64()).unwrap_or(0.0);
        if best.as_ref().map(|(_, bs)| s > *bs).unwrap_or(true) {
            best = Some((n.clone(), s));
        }
    }
    best.map(|(n, _)| n).unwrap_or_else(|| names[0].clone())
}

/// The model a request should name.
///
/// A name a person typed wins verbatim — some servers resolve a model their own
/// list does not mention, and second-guessing that silently translates with
/// something other than what preflight tested. The shipped default is the one
/// name that is *not* a person's choice, so it is only sent when the endpoint's
/// own list proves it is served; anywhere else the probed pick takes over,
/// visibly, rather than buying a "model not found" before the first string.
pub fn resolve_model(prof: &mut Profile, want: &str, log: &mut dyn FnMut(&str)) -> String {
    let is_default = want == crate::config::DEFAULT_MODEL;
    if !want.is_empty() && !is_default {
        return want.to_string();
    }
    if is_default
        && (prof.model_names.is_empty()
            || prof
                .model_names
                .iter()
                .any(|n| n == crate::config::DEFAULT_MODEL))
    {
        return want.to_string();
    }
    let picked = pick_model(prof, "");
    if is_default && !picked.is_empty() && picked != want {
        log(&format!(
            "model: {} is not served at {} - using {picked} instead (Settings → model names one \
             this endpoint offers)",
            crate::config::DEFAULT_MODEL,
            prof.base
        ));
        prof.note(&format!("default model not offered; fell back to {picked}"));
    }
    picked
}

/// Cached profile for the endpoint (+model), probing / verifying when needed.
pub fn profile_for(cfg: &Map<String, Value>, verify: bool, log: &mut dyn FnMut(&str)) -> Profile {
    let base = normalize_base(get_str(cfg, "api_url", ""));
    if base.is_empty() {
        log(crate::config::NO_ENDPOINT);
        return Profile::default();
    }
    let key = get_str(cfg, "api_key", "").to_string();
    let want = get_str(cfg, "model", "").trim().to_string();
    let store = load_store(log);
    let cached = profile_in(&store, &base, &want).or_else(|| profile_in(&store, &base, ""));
    let needs_probe = match &cached {
        None => true,
        Some(p) => !p.probed_ok || (p.model_names.is_empty() && !want.is_empty()),
    };
    let mut prof = if needs_probe {
        let mut fresh = probe(&base, &key, log);
        if fresh.probed_ok {
            if let Some(old) = &cached {
                if !old.verified.is_empty() {
                    fresh.verified = old.verified.clone();
                    fresh.think_knob = old.think_knob.clone();
                    fresh.json_mode = old.json_mode.clone();
                    fresh.thinking = old.thinking;
                }
                fresh.measured = old.measured.clone();
            }
            fresh
        } else if let Some(old) = cached {
            old
        } else {
            fresh
        }
    } else {
        cached.unwrap()
    };
    prof.base = base.clone();
    // An explicit model from config wins verbatim: servers such as llama.cpp
    // resolve any name to the loaded model, so validating against the model
    // list here would silently translate with a different model than preflight
    // just tested. The shipped default is the exception it deserves: it is not a
    // choice anybody made, and it is never worth a "model not found" on an
    // endpoint that does not serve it — see [`resolve_model`].
    prof.model = resolve_model(&mut prof, &want, log);
    if verify && prof.probed_ok && (prof.verified.is_empty() || !prof.measured_reasoning()) {
        // How long one capability probe may wait. Clamped, not fixed: measured on
        // one gateway, an alias answered a four-string probe in over 90 s and a
        // real batch in 193 s, so the old hard 90 s ceiling reported "cannot tell"
        // about a model that is merely slow — and "cannot tell" is read downstream
        // as "does not think".
        let probe_wait = get_i64(cfg, "timeout", 600).clamp(90, 240) as u64;
        verify_knobs(
            &mut prof,
            &key,
            probe_wait,
            get_bool(cfg, "trace_api", false),
            log,
        );
    }
    store_profile(&prof);
    // A name the caller asked for that resolution moved away from carries the same
    // measurements. Without this, an endpoint that does not serve the shipped
    // default would re-probe and re-verify — four generation calls, minutes on a
    // slow alias — on every run, to reach the same answer.
    if !want.is_empty() && want != prof.model {
        let mut under = prof.clone();
        under.model = want.clone();
        store_profile(&under);
    }
    prof
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT_MODEL;

    fn fake_http(
        responses: Vec<(&'static str, &'static str, Value)>,
        use_server: impl FnOnce(SocketAddrV4),
    ) {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::{Ipv4Addr, TcpListener};
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let std::net::SocketAddr::V4(address) = listener.local_addr().unwrap() else {
            unreachable!();
        };
        let task = std::thread::spawn(move || {
            for (path, status, body) in responses {
                let until = Instant::now() + Duration::from_secs(2);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error)
                            if error.kind() == std::io::ErrorKind::WouldBlock
                                && Instant::now() < until =>
                        {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Err(error) => panic!("while accepting {path}: {error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.contains(&format!(" {path} ")), "{line}");
                let mut content_length = 0;
                loop {
                    line.clear();
                    assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            content_length = value.trim().parse().unwrap();
                        }
                    }
                }
                // Closing a socket with unread POST data can reset it before
                // Wine's client receives the scripted response.
                reader.read_exact(&mut vec![0; content_length]).unwrap();
                let body = body.to_string();
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ).unwrap();
            }
        });
        use_server(address);
        task.join().unwrap();
    }

    #[test]
    fn standard_local_discovery_checks_api_response_shapes_and_model_lists() {
        let models = |owner| json!({"object":"list","data":[{"id":"beta","owned_by":owner},{"id":"alpha"},{"id":"beta"}]});
        let chats = || ("/v1/models", "200 OK", models("user"));
        for (name, port, responses, expected) in [
            (
                "Ollama",
                11434,
                vec![("/api/tags", "200 OK", json!({"models":[{"name":"alpha"}]}))],
                vec!["alpha"],
            ),
            (
                "LM Studio",
                1234,
                vec![chats(), ("/api/v0/models", "200 OK", json!({"data":[]}))],
                vec!["alpha", "beta"],
            ),
            (
                "llama.cpp",
                8080,
                vec![
                    chats(),
                    ("/props", "200 OK", json!({"build_commit":"fixture"})),
                ],
                vec!["alpha", "beta"],
            ),
            (
                "KoboldCpp",
                5001,
                vec![
                    chats(),
                    (
                        "/api/extra/version",
                        "200 OK",
                        json!({"result":"KoboldCpp"}),
                    ),
                ],
                vec!["alpha", "beta"],
            ),
            (
                "vLLM",
                8000,
                vec![("/v1/models", "200 OK", models("vllm"))],
                vec!["alpha", "beta"],
            ),
            (
                "Jan",
                1337,
                vec![("/v1/models", "200 OK", models("Jan"))],
                vec!["alpha", "beta"],
            ),
            (
                "OpenAI-compatible",
                1337,
                vec![chats()],
                vec!["alpha", "beta"],
            ),
        ] {
            fake_http(responses, |target| {
                let server = discover_service_at(target, port).unwrap();
                assert_eq!(server.name, name);
                assert_eq!(server.models, expected);
                assert_eq!(server.address, format!("http://{target}"));
            });
        }
    }

    #[test]
    fn discovery_does_not_follow_a_models_redirect() {
        fake_http(
            vec![
                ("/v1/models", "302 Found\r\nLocation: /forbidden", json!({})),
                ("/api/tags", "404 Not Found", json!({})),
            ],
            |target| assert!(discover_service_at(target, 1234).is_none()),
        );
    }

    #[test]
    fn refuses_to_save_an_endpoint_on_http_auth_failure_and_redacts_its_key() {
        let error = || json!({"error":"invalid fixture-key"});
        fake_http(
            vec![
                ("/v1/chat/completions", "401 Unauthorized", error()),
                ("/v1/chat/completions", "403 Forbidden", error()),
            ],
            |target| {
                let error = test_connection(&format!("http://{target}"), "alpha", "fixture-key")
                    .unwrap_err()
                    .to_string();
                assert!(error.contains("rejected the API key"), "{error}");
                assert!(!error.contains("fixture-key"), "{error}");
            },
        );
        fake_http(
            vec![("/v1/models", "401 Unauthorized", error())],
            |target| {
                let response = request(
                    "GET",
                    &format!("http://{target}/v1/models"),
                    &auth_headers("fixture-key", "bearer"),
                    None,
                    2,
                )
                .unwrap();
                assert!(response.body.contains("[redacted]"));
                assert!(!response.body.contains("fixture-key"));
            },
        );
        fake_http(
            vec![
                ("/v1/models", "200 OK", json!({"data":[{"id":"alpha"}]})),
                (
                    "/v1/chat/completions",
                    "200 OK",
                    json!({"choices":[{"message":{"content":"OK"}}]}),
                ),
            ],
            |target| {
                assert_eq!(
                    test_connection(&format!("http://{target}"), "", "").unwrap(),
                    "alpha"
                )
            },
        );
    }

    fn completion(tokens: i64, content: &str, reasoning: Option<&str>, finish: &str) -> Value {
        let mut msg = json!({"role": "assistant", "content": content});
        if let Some(r) = reasoning {
            msg.as_object_mut()
                .unwrap()
                .insert("reasoning_content".into(), json!(r));
        }
        json!({"choices": [{"message": msg, "finish_reason": finish}],
               "usage": {"completion_tokens": tokens}})
    }

    #[test]
    fn openai_probe_prefers_the_level_aware_reasoning_off_setting() {
        assert_eq!(
            think_knob_candidates("openai")[0],
            json!({"reasoning_effort": "none"})
        );
    }

    #[test]
    fn reasoning_probe_reports_auth_rejection_without_caching_a_verdict() {
        fake_http(
            vec![(
                "/v1/chat/completions",
                "401 Unauthorized",
                json!({"error":"invalid fixture-key"}),
            )],
            |target| {
                let mut profile = Profile {
                    base: format!("http://{target}"),
                    model: "alpha".into(),
                    ..Default::default()
                };
                let mut messages = Vec::new();
                verify_knobs(&mut profile, "fixture-key", 2, false, &mut |message| {
                    messages.push(message.to_owned());
                });
                assert_eq!(messages.len(), 1);
                assert!(messages[0].contains("rejected the API key"));
                assert!(!messages[0].contains("fixture-key"));
                assert!(profile.verified.is_empty());
            },
        );
    }

    /// The number that decides how long a run takes: nine-tenths of a reasoning
    /// model's tokens never reach the screen. Measured on one gateway — `OK` after
    /// 93 characters of deliberation for the trivial prompt the old probe used,
    /// and the same model writing thousands of reasoning tokens for a real batch.
    #[test]
    fn reasoning_is_measured_as_a_ratio_not_a_shape() {
        // The shape that fooled the old probe: a trivial prompt answered in 28
        // tokens, of which 93 characters were private reasoning.
        let ok_probe = completion(28, "OK", Some("We need reply with exactly OK then"), "stop");
        assert!(
            measure_reasoning(&ok_probe).thinks(),
            "a reasoning field is the server admitting it"
        );
        // The same model on a translation prompt: 1 333 tokens for 334 characters
        // of answer.
        let real = completion(1333, &"x".repeat(334), None, "stop");
        assert!(measure_reasoning(&real).thinks());
        // A direct answer: 111 tokens, 334 characters — the tokens went on the
        // answer, so nothing is being paid for twice.
        let direct = completion(111, &"x".repeat(334), None, "stop");
        assert!(
            !measure_reasoning(&direct).thinks(),
            "{:?}",
            measure_reasoning(&direct)
        );
        // The default model's real probe numbers: 18 tokens for 51 characters.
        let fast = completion(18, &"x".repeat(51), None, "stop");
        assert!(!measure_reasoning(&fast).thinks());
        // A short answer that is genuinely short, not a model that thinks.
        assert!(!measure_reasoning(&completion(6, "OK", None, "stop")).thinks());
        assert!(!measure_reasoning(&completion(6, "OK", Some(""), "stop")).thinks());
        // Out of budget with nothing visible: thinking ate it.
        assert!(measure_reasoning(&completion(512, "", None, "length")).thinks());
        // No choice at all is "cannot tell", and must never read as "does not think".
        assert!(measure_reasoning(&json!({"error": "boom"})).thinks());
    }

    /// The shipped default outranks the heuristic score, because the score weighs
    /// sizes and slots and cannot weigh whether a model pays to deliberate.
    #[test]
    fn the_default_model_wins_where_it_is_served() {
        let mut prof = Profile {
            base: "http://h:1".into(),
            // The other name is the one the score would pick: right in the sweet
            // spot on size, and loaded.
            model_names: vec!["sweet-spot-model".into(), DEFAULT_MODEL.into()],
            model_sizes: Map::from_iter([
                ("sweet-spot-model".to_string(), json!(8e9)),
                (DEFAULT_MODEL.to_string(), json!(60e9)),
            ]),
            loaded_names: vec!["sweet-spot-model".into()],
            ..Default::default()
        };
        assert_eq!(pick_model(&prof, ""), DEFAULT_MODEL);
        // A name a person typed still wins where the endpoint serves it.
        assert_eq!(pick_model(&prof, "sweet-spot-model"), "sweet-spot-model");
        prof.model_names = vec!["sweet-spot-model".into()];
        assert_eq!(
            pick_model(&prof, ""),
            "sweet-spot-model",
            "no default offered: score decides"
        );
    }

    /// A default is not a promise about somebody else's server: on an endpoint
    /// that does not serve it, the tool falls back out loud rather than sending a
    /// name that buys a 404 before the first string.
    #[test]
    fn a_default_that_is_not_served_falls_back_visibly() {
        let mut prof = Profile {
            base: "http://h:1".into(),
            model_names: vec!["only-model".into(), "other".into()],
            ..Default::default()
        };
        let mut said: Vec<String> = Vec::new();
        let got = resolve_model(&mut prof, DEFAULT_MODEL, &mut |m| said.push(m.to_string()));
        assert_ne!(got, DEFAULT_MODEL);
        assert_eq!(
            said.len(),
            1,
            "the fallback has to be said, not swallowed: {said:?}"
        );
        assert!(said[0].contains("is not served"), "{said:?}");
        assert!(
            prof.notes.iter().any(|n| n.contains("fell back")),
            "{:?}",
            prof.notes
        );
        // A name of a person's own is never second-guessed, even when the probe
        // did not see it: some servers resolve what their own list omits.
        let said = resolve_model(&mut prof, "qwen-quality", &mut |_| {});
        assert_eq!(said, "qwen-quality");
        // Nothing configured: the plain pick, with no note about a default.
        assert!(!pick_model(&prof, "").is_empty());
    }

    #[test]
    fn provider_registry_stamps_legacy_profiles_and_rejects_future_files() {
        let dir =
            std::env::temp_dir().join(format!("rpgmrt-providers-version-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("providers.json");
        let legacy_key = "http://legacy|m";
        let legacy_profile = json!({"base": "http://legacy", "model": "m", "thinking": true});
        std::fs::write(&path, json!({legacy_key: legacy_profile}).to_string()).unwrap();
        let legacy = load_store_at(&path).unwrap();
        assert_eq!(
            profile_in(&legacy, "http://legacy", "m").unwrap().model,
            "m"
        );
        assert_eq!(verdicts_in(&legacy, "http://legacy"), [("m".into(), None)]);

        let current = Profile {
            base: "http://current".into(),
            model: "m".into(),
            thinking: Some(true),
            ..Profile::default()
        };
        store_profile_at(&path, &current).unwrap();
        let mut disk = crate::config::read_object(&path).unwrap().unwrap();
        assert_eq!(disk["providers_version"], 1);
        assert_eq!(disk[legacy_key], legacy_profile);
        let loaded = load_store_at(&path).unwrap();
        assert_eq!(
            profile_in(&loaded, "http://current", "m").unwrap().thinking,
            Some(true)
        );

        disk.insert("providers_version".into(), 2.into());
        let future = serde_json::to_vec(&disk).unwrap();
        std::fs::write(&path, &future).unwrap();
        assert!(load_store_at(&path)
            .unwrap_err()
            .to_string()
            .contains("version 2 (supports 1 through 1)"));
        assert!(store_profile_at(&path, &current)
            .unwrap_err()
            .to_string()
            .contains("version 2"));
        assert_eq!(std::fs::read(&path).unwrap(), future);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The picker's list is what was measured at one address, so it must not leak to
    /// another: `gemma-4-26b-translate` on a gateway says nothing about the same
    /// alias name on someone's laptop box.
    #[test]
    fn the_menu_reads_one_endpoint_only() {
        let mut store = Map::new();
        store.insert(
            "http://gw|slow-thinker".into(),
            json!({"model_names": ["slow-thinker", "fast-plain"], "thinking": true, "verdict_version": VERDICT_VERSION}),
        );
        store.insert(
            "http://gw|fast-plain".into(),
            json!({"model_names": ["fast-plain"], "thinking": false, "verdict_version": VERDICT_VERSION}),
        );
        store.insert(
            "http://other|elsewhere".into(),
            json!({"model_names": ["elsewhere"]}),
        );

        // Sorted and deduped: two profiles of one endpoint both carry `fast-plain`.
        assert_eq!(
            models_in(&store, "http://gw/"),
            ["fast-plain", "slow-thinker"]
        );
        assert_eq!(
            verdicts_in(&store, "http://gw"),
            vec![
                ("fast-plain".to_string(), Some(false)),
                ("slow-thinker".to_string(), Some(true)),
            ]
        );
        // Probed but inconclusive is recorded as `None`; never probed is no entry at
        // all. The menu has to be able to tell those apart.
        assert_eq!(
            verdicts_in(&store, "http://other"),
            vec![("elsewhere".to_string(), None)]
        );
        assert!(models_in(&store, "http://nowhere").is_empty());
    }

    /// A verdict is only as good as the question that produced it. The first reasoning
    /// probe asked for "exactly: OK" and so recorded "does not think" about aliases
    /// that spend most of their output thinking — and the Settings menu would have
    /// gone on advertising that as a measured fact.
    #[test]
    fn an_old_reasoning_verdict_is_not_a_verdict() {
        let old = Profile::from_value(&json!({
            "base": "http://gw", "model": "m", "thinking": false,
            "think_knob": {"thinking_effort": "off"},
            "verified": {"think_off:{\"thinking_effort\":\"off\"}": true, "json_object": true},
        }));
        assert_eq!(
            old.thinking, None,
            "the stale claim is dropped, not trusted"
        );
        assert!(
            old.think_knob.is_none(),
            "and so is the knob 'verified' alongside it"
        );
        assert!(!old
            .verified
            .contains_key("think_off:{\"thinking_effort\":\"off\"}"));
        assert_eq!(
            old.verified.get("json_object"),
            Some(&json!(true)),
            "which grammar a server accepts was measured the same way then as now"
        );
        assert!(
            !old.measured_reasoning(),
            "so the reasoning probe gets to run once more"
        );

        // Measured, and inconclusive, is a different thing from never measured: it
        // must not be re-asked on every run, or a slow alias never translates a batch.
        let fresh = Profile::from_value(&json!({
            "base": "http://gw", "model": "m", "thinking": null,
            "verified": {"reason_probe": VERDICT_VERSION, "json_object": true},
            "notes": ["could not measure thinking: the probe did not answer within 90 s"],
        }));
        assert_eq!(fresh.thinking, None);
        assert!(fresh.measured_reasoning());
    }

    #[test]
    fn version_two_reasoning_verdict_is_remeasured() {
        let old = Profile::from_value(&json!({
            "verdict_version": 2,
            "thinking": true,
            "verified": {"reason_probe": 2},
        }));
        assert_eq!(old.thinking, None);
        assert!(!old.measured_reasoning());
    }
}
