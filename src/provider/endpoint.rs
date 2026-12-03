//! OpenAI-compatible translation transport, discovery and capability probes.

use super::*;
use crate::config::Settings;
use crate::harness::DispatchWidth;
use crate::llm::backend::{
    remove_thinking_knob, Backend, BackendRequest, BackendResponse, RequestCooldown,
};
use crate::llm::{is_loopback_endpoint, thinking_request, BackendCaps, Llm, StructuredOutput};
use crate::runtime::{request_defaults, NativeRequest, PromptProfile, RequestAnswer, RequestInput};
use anyhow::{bail, ensure, Result};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Clone, Default)]
pub(crate) struct EndpointBackend {
    key: String,
    legacy_template_flag: Arc<AtomicBool>,
    legacy_template_configured: bool,
    native_profile: bool,
    external_single_cap_rejected: Option<Arc<AtomicBool>>,
}

impl EndpointBackend {
    pub(crate) fn connect(cfg: &Settings, log: &mut dyn FnMut(&str)) -> Result<(Self, Profile)> {
        let base = normalize_base(cfg.connection.api_url.as_deref().unwrap_or(""));
        if base.is_empty() {
            bail!("{}", crate::config::NO_ENDPOINT);
        }
        let key = crate::config::endpoint_key(cfg)?;
        let want_model = cfg
            .connection
            .model
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string();
        let timeout = cfg.connection.timeout.unwrap_or(600).max(30) as u64;
        let mut profile = profile_for_key(cfg, &key, true, false, &providers_path(), log);
        if profile.model_list_error == Some(ModelListError::Authentication) {
            return Err(ModelListError::Authentication.into());
        }
        // The name `profile_for` settled on wins, including its fallback off the
        // shipped default when this endpoint does not serve it. Re-applying the
        // configured name here would undo exactly that decision, and a default is
        // not a promise about somebody else's server. A name a person typed is
        // still theirs, verbatim.
        let mut model = if want_model.is_empty() || want_model == crate::config::DEFAULT_MODEL {
            if profile.model.is_empty() {
                want_model
            } else {
                profile.model.clone()
            }
        } else {
            want_model
        };
        if profile.probed_ok && model.is_empty() {
            model = detect_model(&base, &key, timeout)?;
        }
        profile.model = model.clone();
        let prompt = crate::runtime::endpoint_prompt_profile(&model)?;
        let catalogue_model = prompt.is_some();
        // Thinking is on by default now, so say here — once, before any money is
        // spent — when its level cannot be named: the run still gets whatever
        // the server does by default, and the user learns that instead of
        // wondering why a slower model never seemed to think.
        if !catalogue_model && profile.probed_ok && profile.think_knob.is_none() {
            // The measured answer, not a guess: verify_knobs probed a translation
            // prompt and recorded what fraction of the reply was thinking.
            let ratio = profile
                .measured
                .get("reasoning")
                .and_then(|r| r.get("tokens_per_visible"))
                .and_then(|v| v.as_f64());
            let reasons = profile.thinking.unwrap_or(false);
            let wants_off = cfg.translation.no_thinking.unwrap_or(false)
                || crate::config::thinking_level(cfg) == "off";
            if reasons {
                // The case that costs days: a model that thinks on every batch and
                // nothing on the server able to be asked to stop, so every token of
                // that thinking is paid for at the server's generating rate — 24
                // tok/s measured in this user's own run ledger, 14 213 tokens for a
                // single 10-string batch. Saying it once, before the run, is worth
                // more than any retry ladder.
                let meas = match ratio {
                    Some(r) if r > 1.5 => format!(" (measured: ~{:.0}x the answer's length)", r),
                    _ => String::new(),
                };
                // A config that already asked for reasoning off deserves to be told
                // its own setting is the one that cannot be honoured.
                let asked = if wants_off {
                    " - and `no_thinking` cannot help here, because there is no knob to send"
                } else {
                    ""
                };
                log(&format!(
                    "thinking: {model} reasons by default and this endpoint has no parameter that \
                     switches it off{asked}{meas} - every batch pays for the thinking pass. A model \
                     that answers directly is the only fix; Settings -> model names one this \
                     endpoint offers.",
                ));
            } else if !wants_off {
                log(
                    "thinking: this endpoint has no verified thinking parameter, so the level is \
                     not sent and the server default applies",
                );
            }
            // A model that answers directly and a config that asked for no
            // thinking has nothing left to be warned about.
        }
        // The llama.cpp flag is only used when no verified knob exists: on
        // some servers it makes responses slower AND less accurate.
        let use_thinking_flag = if !catalogue_model && profile.think_knob.is_none() {
            cfg.translation.no_thinking.unwrap_or(false)
        } else {
            false
        };
        let external_single_cap_rejected = (!is_loopback_endpoint(&base)).then(|| {
            Arc::new(AtomicBool::new(
                profile.verified.get(EXTERNAL_SINGLE_CAP_VERDICT) == Some(&Value::Bool(false)),
            ))
        });
        if profile.probed_ok {
            log(&format!("LLM: model={model} base={base}"));
        }
        Ok((
            Self {
                key,
                legacy_template_flag: Arc::new(AtomicBool::new(use_thinking_flag)),
                legacy_template_configured: use_thinking_flag,
                native_profile: prompt.is_some_and(|prompt| prompt.request.is_some()),
                external_single_cap_rejected,
            },
            profile,
        ))
    }

    #[cfg(test)]
    pub(crate) fn external_fixture() -> Self {
        Self {
            external_single_cap_rejected: Some(Arc::default()),
            ..Self::default()
        }
    }

    pub(super) fn headers(&self, profile: &Profile) -> Vec<(&'static str, String)> {
        auth_headers(&self.key, &profile.auth)
    }

    fn post_http(&self, profile: &Profile, body: &Value, timeout: u64) -> Result<HttpResult> {
        request(
            "POST",
            &self.request_address(profile),
            &self.headers(profile),
            Some(body),
            timeout,
        )
    }
}

/// First model id the endpoint advertises (legacy fallback when config has
/// no model and the probe saw nothing).
fn detect_model(base: &str, key: &str, timeout: u64) -> Result<String> {
    let mut style = "bearer".into();
    let data = ep_get(
        base,
        "/v1/models",
        key,
        &mut style,
        timeout.min(30),
        &mut false,
    )?;
    let mut profile = Profile::default();
    read_model_list(&mut profile, &data, false)?;
    profile
        .model_names
        .into_iter()
        .next()
        .context("The endpoint listed no models.")
}

// Older native verdicts used one request and could not detect ignored kwargs.
// Older negative schema verdicts also included transport failures.
const TEMPLATE_VERDICT: &str = "native_template_control";
const ROOT_SCHEMA_VERDICT: &str = "root_schema_checked";

fn advertised(profile: &Profile, key: &str) -> Option<bool> {
    profile.model_caps.get(&profile.model)?.get(key)?.as_bool()
}

impl Backend for EndpointBackend {
    fn capabilities(&self, profile: &Profile, cfg: &Settings) -> BackendCaps {
        let (output, judgment) = match profile.json_mode.as_deref() {
            Some("root_schema") => (
                StructuredOutput::RootSchema,
                Some(StructuredOutput::RootSchema),
            ),
            Some("json_schema") => (
                StructuredOutput::WrappedSchema,
                Some(StructuredOutput::WrappedSchema),
            ),
            Some("json_object") => (StructuredOutput::JsonObject, None),
            _ => (StructuredOutput::Plain, None),
        };
        let configured_parallel = cfg
            .translation
            .parallel_requests
            .unwrap_or(request_defaults().endpoint_parallel_requests)
            .clamp(1, 64) as usize;
        BackendCaps {
            output,
            judgment,
            template_options: advertised(profile, "chat_template_kwargs") == Some(true)
                || profile
                    .verified
                    .get(TEMPLATE_VERDICT)
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| {
                        !self.native_profile
                            && profile
                                .think_knob
                                .as_ref()
                                .is_some_and(|knob| knob.get("chat_template_kwargs").is_some())
                    }),
            max_parallel_requests: configured_parallel,
            context_window: profile
                .ctx_per_slot()
                .and_then(|value| usize::try_from(value).ok()),
            streaming: advertised(profile, "streaming"),
            sampling: advertised(profile, "honours_sampling"),
            batch_of_lines: advertised(profile, "batch_of_lines").unwrap_or(true),
            conversation: true,
            tokenizer: false,
        }
    }

    fn require_array_schema(&self) -> bool {
        // The prompt and output checks also work with OpenAI response_format
        // or plain chat on servers that cannot enforce a native root schema.
        false
    }

    fn fork(&self) -> Box<dyn Backend> {
        Box::new(self.clone())
    }

    fn request_address(&self, profile: &Profile) -> String {
        format!("{}/v1/chat/completions", profile.base)
    }

    fn translate(
        &self,
        profile: &Profile,
        request: BackendRequest<'_>,
        timeout: u64,
    ) -> Result<BackendResponse> {
        self.post_http(profile, request.body, timeout)
            .map(Into::into)
    }

    fn health(&self, profile: &Profile, _timeout: Duration) -> Result<()> {
        if profile.model_list_error == Some(ModelListError::Authentication) {
            return Err(ModelListError::Authentication.into());
        }
        ensure!(profile.probed_ok, "endpoint unreachable: {}", profile.base);
        Ok(())
    }

    fn preflight(
        &self,
        client: &Llm,
        target: &str,
        log: &mut dyn FnMut(&str),
    ) -> (bool, Vec<String>) {
        if client.prompt_profile().is_some() {
            crate::pipeline::profile_preflight(client, target)
        } else {
            self.check(&client.cfg, &client.profile.borrow(), log)
        }
    }

    fn thinking(&self, profile: &Profile, cfg: &Settings, effort: &str) -> Option<Value> {
        let wants_off = cfg.translation.no_thinking.unwrap_or(false) || effort == "off";
        thinking_request(
            profile.think_knob.as_ref(),
            wants_off,
            effort,
            self.legacy_template_flag.load(Relaxed),
        )
    }

    fn save_profile(&self, profile: &Profile) {
        store_profile(profile);
    }

    fn external_single_cap_enabled(&self) -> bool {
        self.external_single_cap_rejected
            .as_ref()
            .is_some_and(|rejected| !rejected.load(Relaxed))
    }

    fn reject_external_single_cap(&self, profile: &Profile) {
        if let Some(rejected) = &self.external_single_cap_rejected {
            if !rejected.swap(true, Relaxed) {
                let mut profile = profile.clone();
                profile
                    .verified
                    .insert(EXTERNAL_SINGLE_CAP_VERDICT.into(), Value::Bool(false));
                self.save_profile(&profile);
            }
        }
    }

    fn demote_rejected_knobs(&self, profile: &mut Profile, body: &mut Value, worker: bool) -> bool {
        let object = body.as_object_mut().expect("chat request object");
        let output =
            object.remove("response_format").is_some() | object.remove("json_schema").is_some();
        if output {
            profile.json_mode = None;
        }
        let thinking = remove_thinking_knob(profile, body);
        // Another worker may have disabled the flag after this request was
        // built. Remove the stale copy from the request as well.
        let legacy = self.legacy_template_configured
            && body.get("chat_template_kwargs") == Some(&json!({"enable_thinking": false}));
        if legacy {
            body.as_object_mut()
                .expect("chat request object")
                .remove("chat_template_kwargs");
            self.legacy_template_flag.store(false, Relaxed);
        }
        let demoted = output || thinking || legacy;
        if demoted {
            profile.note("knob 400'd after verification; demoted");
            if !worker {
                self.save_profile(profile);
            }
        }
        demoted
    }

    fn dispatch_width(&self, caps: &BackendCaps) -> DispatchWidth {
        DispatchWidth::new((1..=caps.max_parallel_requests).collect(), true)
    }

    fn back_off_on_server_error(&self) -> bool {
        true
    }

    fn batch_cooldown(&self) -> Option<Arc<RequestCooldown>> {
        Some(Arc::default())
    }
}

pub(crate) fn endpoint_preflight_ping(model: &str) -> Value {
    let defaults = request_defaults();
    json!({
        "model": model, "temperature": defaults.preflight_ping_temperature,
        "max_tokens": defaults.preflight_ping_max_tokens,
        "messages": [{"role": "user", "content": defaults.endpoint.text("preflight_ping")}],
    })
}

pub(crate) fn endpoint_preflight_translation(model: &str, tgt: &str, masked: &[String]) -> Value {
    let defaults = request_defaults();
    json!({
        "model": model, "temperature": defaults.preflight_translation_temperature,
        "max_tokens": defaults.preflight_translation_max_tokens,
        "messages": [
            {"role": "system", "content": defaults.endpoint.render("preflight_system", &[("tgt", tgt)])},
            {"role": "user", "content": serde_json::to_string(masked).unwrap()},
        ],
    })
}

impl EndpointBackend {
    fn check(
        &self,
        cfg: &Settings,
        prof: &Profile,
        log: &mut dyn FnMut(&str),
    ) -> (bool, Vec<String>) {
        use crate::{
            codes::{codes_ok, mask_codes},
            config, llm, runtime,
        };
        let mut lines: Vec<String> = Vec::new();
        let base = &prof.base;
        if base.is_empty() {
            return (false, vec![config::NO_ENDPOINT.into()]);
        }
        if let Err(error) = self.health(prof, Duration::ZERO) {
            return (false, vec![error.to_string()]);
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
            crate::provider::pick_model(prof, cfg.connection.model.as_deref().unwrap_or(""))
        } else {
            prof.model.clone()
        };
        if model.is_empty() {
            lines.push(format!("no models available at {base}"));
            return (false, lines);
        }
        lines.push(format!("model: {model}"));
        // How long preflight may wait for one call. It follows the configured
        // `timeout` rather than a number invented here, because a gateway that keeps
        // five aliases resident loads one on demand — measured 45 s, 105 s, 117 s and
        // 147 s for the first request to four aliases on one server, and 150 s past a
        // hard-coded 120 s ceiling reads to the user as "Preflight failed - not
        // starting translation" on an endpoint that would have translated the whole
        // game fine. If a run is allowed to wait for a call, preflight may too.
        let wait = cfg.connection.timeout.unwrap_or(600).clamp(120, 900) as u64;
        let ping = endpoint_preflight_ping(&model);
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
                let response = self.post_http(prof, body, wait).inspect_err(|_| {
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
                if let Some(delay) = llm::retry_delay(
                    response.status,
                    response.retry_after,
                    attempt,
                    wait,
                    &mut reason,
                )
                .filter(|_| attempt < 3)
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

        let tgt = cfg
            .translation
            .target_language
            .as_deref()
            .unwrap_or("English")
            .to_string();
        let samples = runtime::preflight_samples("english").expect("English preflight samples");
        let masked: Vec<String> = samples.iter().map(|s| mask_codes(s).0).collect();
        // A budget, not a limit: this probe has to leave room for a reasoning model's
        // thinking pass on top of two short strings, or it fails a capable endpoint
        // for the crime of deliberating. Translation requests themselves carry no
        // token limit at all.
        let width = if self.capabilities(prof, cfg).batch_of_lines {
            samples.len()
        } else {
            1
        };
        for (index, chunk) in masked.chunks(width).enumerate() {
            let start = index * width;
            let body = endpoint_preflight_translation(&model, &tgt, chunk);
            match request(&body, chunk.len(), "preflight translation") {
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
                    if arr.len() != chunk.len() {
                        return fail(
                            lines,
                            format!(
                                "mini-translation returned {} of {} strings",
                                arr.len(),
                                chunk.len()
                            ),
                        );
                    }
                    for (orig, tr) in samples[start..].iter().zip(&arr) {
                        if !codes_ok(orig, tr) {
                            return fail(
                                lines,
                                "control codes not preserved in preflight output".into(),
                            );
                        }
                    }
                }
                Ok(r) => return fail(lines, format!("mini-translation failed: http {}", r.status)),
                Err(e) => return fail(lines, format!("mini-translation failed: {e}")),
            }
        }
        lines.push("translation check: OK".into());
        (true, lines)
    }
}

/// Recognize both the current llama.cpp field and its earlier status field.
pub(super) fn slot_usage(value: &Value) -> Option<(i64, i64)> {
    let slots = value.as_array()?;
    if slots.is_empty() {
        return None;
    }
    let mut ids = std::collections::HashSet::new();
    let mut busy = 0;
    for slot in slots {
        if !ids.insert(slot.get("id")?.as_u64()?) {
            return None;
        }
        let processing =
            slot.get("is_processing")
                .and_then(Value::as_bool)
                .or_else(
                    || match slot.get("status")?.as_str()?.to_ascii_lowercase().as_str() {
                        "idle" => Some(false),
                        "processing" | "busy" => Some(true),
                        _ => None,
                    },
                )?;
        busy += i64::from(processing);
    }
    Some((i64::try_from(slots.len()).ok()?, busy))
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
            ep_get(&b, $path, api_key, &mut style, $timeout, &mut reachable).ok()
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

    let ollama = prof.dialect == "ollama";
    let models_path = if ollama { "/api/tags" } else { "/v1/models" };
    prof.model_list_error = ep_get(&b, models_path, api_key, &mut style, 8, &mut reachable)
        .and_then(|data| read_model_list(&mut prof, &data, ollama))
        .err();

    if ollama {
        if let Some(v) = get!("/api/ps", 8) {
            prof.loaded_names = v
                .get("models")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("name").and_then(Value::as_str).map(str::to_owned))
                .collect();
            prof.loaded_names.sort();
            if !prof.model_names.is_empty() {
                prof.loaded = Some(!prof.loaded_names.is_empty());
            }
        }
    }
    if !api_key.is_empty() {
        prof.auth = style.clone();
    }

    if prof.dialect == "llama_cpp" {
        if let Some(slots) = get!("/slots", 8).as_ref().and_then(slot_usage) {
            prof.total_slots = Some(slots.0);
            prof.busy_slots = Some(slots.1);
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

/// Measure the thinking-off knob, then the JSON grammar mode.
///
/// `probe_wait` is how long one probe may take, and it belongs to the caller
/// because it belongs to the endpoint. With a hard 90 s ceiling, these probes
/// timed out against an alias measured answering a real batch in 193 s — and a
/// profile with no verdict is read downstream as "does not think", the exact
/// mistake this function exists to stop. So the ceiling follows the configured
/// `timeout`, clamped to keep a fresh profile's setup bounded.
pub(super) fn verify_knobs(
    prof: &mut Profile,
    api_key: &str,
    probe_wait: u64,
    trace_api: bool,
    prefer_levels: bool,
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
            prof.model_list_error = Some(ModelListError::Authentication);
            log(&ModelListError::Authentication.to_string());
            return;
        }
        Err(ProbeFailure::Rejected | ProbeFailure::Transient) => None,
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
            for knob in think_knob_candidates(&prof.dialect, prefer_levels) {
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
    verify_response_formats(prof, &call);
    if prof.discovered_at == 0.0 {
        prof.discovered_at = now_epoch();
    }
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

fn verify_response_formats(
    prof: &mut Profile,
    call: &impl Fn(Option<&Value>, &str, u64) -> Result<Value, ProbeFailure>,
) {
    for mode in ["json_schema", "json_object"] {
        let rf = if mode == "json_schema" {
            json!({"type": "json_schema", "json_schema": {"name": "t",
                 "schema": {"type": "object", "properties": {"a": {"type": "string"}},
                            "required": ["a"], "additionalProperties": false}}})
        } else {
            json!({"type": "json_object"})
        };
        let verdict = format!("response_format:{mode}");
        match prof.verified.get(&verdict).and_then(Value::as_bool) {
            Some(true) => return,
            Some(false) => continue,
            None => {}
        }
        let reply = call(
            Some(&json!({"response_format": rf})),
            "Answer with JSON {\"a\":\"ok\"}",
            64,
        );
        let ok = match reply {
            Ok(reply) => {
                let content = reply["choices"][0]["message"]["content"]
                    .as_str()
                    .unwrap_or_default();
                content
                    .find('{')
                    .zip(content.rfind('}'))
                    .filter(|(start, end)| start < end)
                    .and_then(|(start, end)| {
                        serde_json::from_str::<Value>(&content[start..=end]).ok()
                    })
                    .is_some_and(|value| value.is_object() && value.get("a").is_some())
            }
            Err(ProbeFailure::Rejected) => false,
            Err(ProbeFailure::Transient) => continue,
            Err(ProbeFailure::Authentication) => {
                prof.model_list_error = Some(ModelListError::Authentication);
                return;
            }
        };
        prof.verified.insert(verdict, json!(ok));
        if ok {
            prof.json_mode = Some(mode.to_string());
            break;
        }
    }
}

fn native_translation_probe(
    profile: &Profile,
    prompt: &PromptProfile,
    pair: &[String; 2],
    kwargs: Option<&Value>,
    call: &impl Fn(&Value) -> Result<Value, ProbeFailure>,
) -> Result<bool, ProbeFailure> {
    let [source, target] = pair;
    let Some([sample, _]) = crate::runtime::preflight_samples(source) else {
        return Ok(false);
    };
    let input = match prompt.layout.input {
        RequestInput::Text => sample.to_owned(),
        _ => json!([sample]).to_string(),
    };
    let body = call_body(&profile.model, &input, 64, kwargs);
    let reply = call(&body)?;
    if crate::llm::service_refused(&reply) {
        return Ok(false);
    }
    let translation = reply["choices"][0]["message"]["content"]
        .as_str()
        .and_then(|content| match prompt.layout.answer {
            RequestAnswer::Plain => Some(content.to_owned()),
            RequestAnswer::JsonArray => {
                let [answer] = crate::llm::parse_json_array(content)
                    .ok()?
                    .try_into()
                    .ok()?;
                Some(answer)
            }
        });
    Ok(translation.as_deref().map(str::trim).is_some_and(|answer| {
        crate::scriptcheck::primary_scripts(target).is_some_and(|scripts| {
            answer
                .chars()
                .filter_map(crate::scriptcheck::char_script)
                .any(|script| scripts.contains(&script))
        }) && !answer.contains(sample)
            && crate::scriptcheck::translation_ok(sample, answer, source, target)
    }))
}

fn native_template_verdict(
    profile: &Profile,
    prompt: &PromptProfile,
    native: &NativeRequest,
    call: &impl Fn(&Value) -> Result<Value, ProbeFailure>,
) -> Result<Option<bool>, ProbeFailure> {
    let Some(first) = prompt.directions.first() else {
        return Ok(None);
    };
    let with_kwargs = |pair: &[String; 2]| {
        let [source, target] = pair;
        let kwargs = native
            .language_kwargs(source, target)
            .map_err(|_| ProbeFailure::Rejected)?;
        native_translation_probe(
            profile,
            prompt,
            pair,
            Some(&json!({"chat_template_kwargs": kwargs})),
            call,
        )
    };
    if !with_kwargs(first)? {
        return Ok(Some(false));
    }
    if let Some(second) = prompt.directions.get(1) {
        return with_kwargs(second).map(Some);
    }
    if first
        .iter()
        .all(|language| native.language_codes.contains_key(language))
    {
        let [source, target] = first;
        match with_kwargs(&[target.clone(), source.clone()]) {
            Ok(true) => return Ok(Some(true)),
            Ok(false) | Err(ProbeFailure::Rejected) => {}
            Err(error) => return Err(error),
        }
    }
    // A translating control makes the result inconclusive even when it
    // paraphrases the answer. The server may have ignored the options.
    match native_translation_probe(profile, prompt, first, None, call) {
        Ok(true) => Ok(None),
        Ok(false) | Err(ProbeFailure::Rejected) => Ok(Some(true)),
        Err(error) => Err(error),
    }
}

pub(super) fn verify_profile(
    prof: &mut Profile,
    key: &str,
    cfg: &Settings,
    log: &mut dyn FnMut(&str),
) {
    let wait = cfg.connection.timeout.unwrap_or(600).clamp(90, 240) as u64;
    let trace = cfg.diagnostics.trace_api.unwrap_or(false);
    let prompt = crate::runtime::endpoint_prompt_profile(&prof.model)
        .ok()
        .flatten();
    if let Some((prompt, native)) =
        prompt.and_then(|prompt| prompt.request.as_ref().map(|native| (prompt, native)))
    {
        // A frame carried in the user message needs nothing from the template.
        if !native.needs_template_options()
            || prof.verified.contains_key(TEMPLATE_VERDICT)
            || advertised(prof, "chat_template_kwargs").is_some()
        {
            return;
        }
        let verdict = native_template_verdict(prof, prompt, native, &|body| {
            probe_call(&prof.base, key, &prof.auth, &prof.model, body, wait, trace)
        });
        match verdict {
            Ok(Some(works)) => {
                prof.verified.insert(TEMPLATE_VERDICT.into(), json!(works));
            }
            Err(ProbeFailure::Rejected) => {
                prof.verified.insert(TEMPLATE_VERDICT.into(), json!(false));
            }
            Err(ProbeFailure::Authentication) => {
                prof.model_list_error = Some(ModelListError::Authentication);
            }
            Ok(None) | Err(ProbeFailure::Transient) => {
                log("Could not verify this model's native template. The endpoint must accept chat_template_kwargs.");
            }
        }
        return;
    }
    let needs_reasoning_probe =
        prompt.is_none_or(|prompt| prompt.reasoning_off != crate::runtime::ReasoningOff::None);
    if needs_reasoning_probe && !prof.measured_reasoning() {
        verify_knobs(prof, key, wait, trace, prompt.is_none(), log);
    }
    if prof.model_list_error == Some(ModelListError::Authentication) {
        return;
    }
    if prompt.is_some_and(|prompt| prompt.output_constraint.array())
        && !prof.verified.contains_key(ROOT_SCHEMA_VERDICT)
        && prof.verified.get("root_schema").and_then(Value::as_bool) != Some(true)
    {
        let body = call_body(
            &prof.model,
            "Return a JSON array containing the string OK.",
            64,
            Some(&json!({"json_schema": managed_array_schema(1, true)})),
        );
        let reply = probe_call(&prof.base, key, &prof.auth, &prof.model, &body, wait, trace);
        let works = match reply {
            Ok(reply) => reply["choices"][0]["message"]["content"]
                .as_str()
                .and_then(|content| serde_json::from_str::<Vec<String>>(content).ok())
                .is_some_and(|items| items.len() == 1),
            Err(ProbeFailure::Rejected) => false,
            Err(ProbeFailure::Transient) => return,
            Err(ProbeFailure::Authentication) => {
                prof.model_list_error = Some(ModelListError::Authentication);
                return;
            }
        };
        prof.verified
            .insert(ROOT_SCHEMA_VERDICT.into(), json!(works));
        if works {
            prof.json_mode = Some("root_schema".into());
        }
    }
    if !needs_reasoning_probe
        && prof
            .verified
            .get(ROOT_SCHEMA_VERDICT)
            .and_then(Value::as_bool)
            == Some(false)
    {
        let (base, key_style, model) = (prof.base.clone(), prof.auth.clone(), prof.model.clone());
        verify_response_formats(prof, &|extra, message, max_tokens| {
            let body = call_body(&model, message, max_tokens, extra);
            probe_call(&base, key, &key_style, &model, &body, wait, trace)
        });
    }
}

pub(super) fn test_catalogue_connection(
    cfg: &Settings,
    mut profile: Profile,
    prompt: &'static crate::runtime::PromptProfile,
    key: &str,
) -> Result<()> {
    verify_profile(&mut profile, key, cfg, &mut |_| {});
    if profile.model_list_error == Some(ModelListError::Authentication) {
        return Err(ModelListError::Authentication.into());
    }
    let backend = EndpointBackend {
        key: key.to_owned(),
        native_profile: prompt.request.is_some(),
        ..EndpointBackend::default()
    };
    let client = Llm::from_backend(cfg, profile, Some(prompt), Box::new(backend))?;
    let target = prompt
        .directions
        .first()
        .map_or("English", |[_, target]| target);
    let (ok, report) = client.preflight(target, &mut |_| {});
    ensure!(ok, "{}", report.join("\n"));
    Ok(())
}

const PROFILE_MAX_AGE: Duration = Duration::from_secs(60 * 60);
const MISSING_MODEL_GRACE: Duration = Duration::from_secs(60);

/// Cached profile for the endpoint and model, with capabilities measured on demand.
pub fn profile_for(cfg: &Settings, verify: bool, log: &mut dyn FnMut(&str)) -> Profile {
    match crate::config::endpoint_key(cfg) {
        Ok(key) => profile_for_key(cfg, &key, verify, false, &providers_path(), log),
        Err(error) => {
            log(&error.to_string());
            Profile {
                model_list_error: Some(ModelListError::Authentication),
                ..Profile::default()
            }
        }
    }
}

/// A manual test always asks for an up-to-date model list and endpoint status.
pub(crate) fn probe_configured(cfg: &Settings, log: &mut dyn FnMut(&str)) -> Result<Profile> {
    probe_configured_at(cfg, &providers_path(), log)
}

pub(super) fn probe_configured_at(
    cfg: &Settings,
    path: &std::path::Path,
    log: &mut dyn FnMut(&str),
) -> Result<Profile> {
    let key = crate::config::endpoint_key(cfg)?;
    let profile = profile_for_key(cfg, &key, true, true, path, log);
    let explicit = cfg
        .connection
        .model
        .as_deref()
        .is_some_and(|model| !model.trim().is_empty());
    if let Some(error) = profile
        .model_list_error
        .filter(|error| !explicit || *error != ModelListError::Unsupported)
    {
        return Err(error.into());
    }
    Ok(profile)
}

pub(super) fn profile_for_key(
    cfg: &Settings,
    key: &str,
    verify: bool,
    force: bool,
    path: &std::path::Path,
    log: &mut dyn FnMut(&str),
) -> Profile {
    let base = normalize_base(cfg.connection.api_url.as_deref().unwrap_or(""));
    if base.is_empty() {
        log(crate::config::NO_ENDPOINT);
        return Profile::default();
    }
    let want = cfg.connection.model.as_deref().unwrap_or("").trim();
    let store = load_store_at(path).unwrap_or_else(|error| {
        log(&format!(
            "could not use the saved provider profiles: {error:#}"
        ));
        Map::new()
    });
    let discovery = profile_in(&store, &base, "");
    let cached = profile_in(&store, &base, want);
    let current = discovery
        .as_ref()
        .filter(|profile| profile.probed_ok)
        .or(cached.as_ref());
    let now = now_epoch();
    let model_list = discovery
        .as_ref()
        .filter(|list| list.models_listed_at > 0.0);
    let needs_probe = force
        || current.is_none_or(|profile| {
            let age = now - profile.discovered_at;
            let list = model_list.unwrap_or(profile);
            let missing = !want.is_empty()
                && want != crate::config::DEFAULT_MODEL
                && list.models_listed_at > 0.0
                && now - list.models_listed_at.max(profile.discovered_at)
                    >= MISSING_MODEL_GRACE.as_secs_f64()
                && !list.model_names.iter().any(|name| name == want);
            !profile.probed_ok || !(0.0..PROFILE_MAX_AGE.as_secs_f64()).contains(&age) || missing
        });
    let mut prof = if needs_probe {
        let mut fresh = probe(&base, key, log);
        if let Some(old) = current.filter(|_| fresh.models_listed_at > 0.0) {
            let advertised = std::mem::take(&mut fresh.model_caps);
            fresh.model_caps = old.model_caps.clone();
            fresh
                .model_caps
                .retain(|name, _| fresh.model_names.contains(name));
            fresh.model_caps.extend(advertised);
        }
        if fresh.probed_ok && fresh.model_list_error != Some(ModelListError::Authentication) {
            if let Err(error) = store_discovery_at(path, &fresh, true) {
                log(&format!("could not save provider profiles: {error:#}"));
            }
        }
        if let Some(old) = current.filter(|_| fresh.models_listed_at == 0.0) {
            if !fresh.probed_ok {
                let error = fresh.model_list_error;
                fresh = old.clone();
                fresh.model_list_error = error;
            } else {
                fresh.copy_model_list(old);
            }
        }
        fresh
    } else {
        current.cloned().unwrap_or_default()
    };
    if let Some(list) = discovery
        .as_ref()
        .filter(|list| list.models_listed_at > prof.models_listed_at)
    {
        prof.copy_model_list(list);
    }
    prof.model = resolve_model(&mut prof, want, log);
    if let Some(old) = profile_in(&store, &base, &prof.model).filter(|old| {
        prof.model_names.contains(&old.model) || !old.model_names.contains(&old.model)
    }) {
        prof.verified = old.verified;
        prof.measured = old.measured;
        prof.think_knob = old.think_knob;
        prof.json_mode = old.json_mode;
        prof.thinking = old.thinking;
    } else {
        prof.verified.clear();
        prof.measured.clear();
        prof.think_knob = None;
        prof.json_mode = None;
        prof.thinking = None;
    }
    if verify
        && prof.probed_ok
        && prof.model_list_error != Some(ModelListError::Authentication)
        && (!force
            || prof.model_list_error.is_none()
            || (!want.is_empty() && prof.model_list_error == Some(ModelListError::Unsupported)))
    {
        verify_profile(&mut prof, key, cfg, log);
    }
    if !prof.model.is_empty() && prof.model_list_error != Some(ModelListError::Authentication) {
        if let Err(error) = store_profile_at(path, &prof) {
            log(&format!("could not save provider profiles: {error:#}"));
        }
    }
    prof
}
