//! Marker mode: translate the disposable copy with a localhost fake
//! translator, so anything drawn that is not a marker was missed.
//!
//! The translator is a port of `ExplorerMarker` in
//! `tools/boot_check_support.py`, the one the boot check and
//! `tools/explore.sh` use: stable IDs, control codes and numbers kept, and a
//! short label stays short. It runs on 127.0.0.1 only (H1), for the
//! translation subprocess of one diagnostics run, against an isolated home
//! inside the disposable directory, so the user's cache and working copy
//! never change.

use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

pub(crate) const MARKER: &str = "⟦EN⟧";
const MODEL: &str = "diagnostics-marker";
/// The translation subprocess gets this long before the run gives up.
const TRANSLATE_SECONDS: u64 = 25 * 60;

static MARK_ID: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new("⟦EN⟧[A-P]+").expect("fixed marker pattern"));
static LINE_BREAK: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\r\n|[\r\n\x0c]").expect("fixed line pattern"));
static CODES_LINE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?m)^It contains these control codes: (.*)\.$").expect("fixed codes line")
});

/// Split keeping the separators, like Python's `re.split` with a group.
fn split_keep<'a>(pattern: &regex::Regex, text: &'a str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut last = 0;
    for found in pattern.find_iter(text) {
        parts.push(&text[last..found.start()]);
        parts.push(found.as_str());
        last = found.end();
    }
    parts.push(&text[last..]);
    parts
}

fn identifier(part: &str) -> String {
    let words = part.split_whitespace().collect::<Vec<_>>().join(" ");
    let digest = Sha256::digest(words.as_bytes());
    digest
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .take(12)
        .map(|nibble| char::from(b'A' + nibble))
        .collect()
}

/// The marker translation of one string, given the prompt that carried it.
pub(crate) fn mark(text: &str, prompt: &str) -> String {
    let mut tokens = vec![r"§[0-9]+§".to_owned(), r"[0-9]+".to_owned()];
    if let Some(raw) = CODES_LINE.captures(prompt) {
        if &raw[1] != "(none)" {
            let codes = raw[1].split(", then ").map(regex::escape);
            tokens.splice(0..0, codes);
        }
    }
    let keep = regex::Regex::new(&tokens.join("|")).expect("escaped marker tokens");
    let mut result = String::with_capacity(text.len() + 16);
    for line in split_keep(&LINE_BREAK, text) {
        for (index, part) in split_keep(&keep, line).into_iter().enumerate() {
            if index % 2 == 1 || !part.chars().any(char::is_alphabetic) {
                result.push_str(part);
                continue;
            }
            let core = part.trim();
            let before = &part[..part.len() - part.trim_start().len()];
            let after = &part[part.trim_end().len()..];
            let mut id = identifier(part);
            let length = core.chars().count();
            if length <= 3 {
                // A short label (an HP-style abbreviation) stays short, so
                // the probe does not invent an overflow a real one would not.
                id.truncate(length + 1);
            }
            result.push_str(before);
            result.push_str(MARKER);
            result.push_str(&id);
            result.push_str(after);
        }
    }
    result
}

/// What is left of drawn text once every marker is removed.
pub(crate) fn unmarked(text: &str) -> String {
    MARK_ID.replace_all(text, " ").into_owned()
}

/// Marker-mode verdict: unmarked letters are a miss; markers with leftover
/// letters are partly translated.
pub(crate) fn verdict(text: &str) -> &'static str {
    let rest = unmarked(text);
    let letters = rest.chars().any(char::is_alphabetic);
    match (text.contains(MARKER), letters) {
        (_, false) => "complete",
        (true, true) => "partial",
        (false, true) => "untranslated",
    }
}

fn answer(request: &Value) -> String {
    let prompt = request["messages"]
        .as_array()
        .and_then(|messages| messages.last())
        .and_then(|message| message["content"].as_str())
        .unwrap_or_default();
    let text = prompt.rsplit("\n\n").next().unwrap_or(prompt);
    if prompt == "Reply with exactly: OK" {
        return "OK".into();
    }
    if let Some((_, source)) = prompt.split_once("\nSTRING TO TRANSLATE: ") {
        let source = source
            .split("\nADJACENT GAME TEXT (style reference only): ")
            .next()
            .unwrap_or(source);
        return mark(source, prompt);
    }
    if !request["response_format"].is_null() && prompt.contains("JSON") && !prompt.contains('[') {
        return r#"{"a":"ok"}"#.into();
    }
    let candidate = if prompt.contains("JSON array") {
        text.lines().last().unwrap_or(text)
    } else {
        text
    };
    match serde_json::from_str::<Value>(candidate) {
        Ok(Value::Array(rows)) if rows.iter().all(|row| row.is_object() || row.is_string()) => {
            let marked: Vec<String> = rows
                .iter()
                .map(|row| mark(row["t"].as_str().or(row.as_str()).unwrap_or(""), prompt))
                .collect();
            serde_json::to_string(&marked).expect("strings serialize")
        }
        _ => format!("{MARKER}{text}"),
    }
}

fn serve(mut stream: TcpStream) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut raw = Vec::new();
    let mut buffer = [0; 16 * 1024];
    let header_end = loop {
        let read = stream.read(&mut buffer)?;
        ensure!(read > 0, "connection closed before the request headers");
        raw.extend_from_slice(&buffer[..read]);
        if let Some(end) = raw.windows(4).position(|window| window == b"\r\n\r\n") {
            break end + 4;
        }
        ensure!(raw.len() < 1 << 20, "request headers too large");
    };
    let head = String::from_utf8_lossy(&raw[..header_end]).into_owned();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    ensure!(length <= 64 << 20, "request body too large");
    while raw.len() < header_end + length {
        let read = stream.read(&mut buffer)?;
        ensure!(read > 0, "connection closed before the request body");
        raw.extend_from_slice(&buffer[..read]);
    }
    let body = if head.starts_with("GET ") {
        json!({"data": [{"id": MODEL, "object": "model"}]})
    } else {
        let request: Value = serde_json::from_slice(&raw[header_end..header_end + length])?;
        json!({"choices": [{"message": {"role": "assistant", "content": answer(&request)},
            "finish_reason": "stop"}]})
    };
    let body = serde_json::to_vec(&body)?;
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    stream.flush()?;
    // The client may already have closed its end.
    let _closed = stream.shutdown(Shutdown::Both);
    Ok(())
}

/// The localhost fake translator, stopped when dropped.
pub(crate) struct Service {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Service {
    pub(crate) fn start() -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                std::thread::spawn(move || {
                    if let Err(error) = serve(stream) {
                        eprintln!("Marker translator request failed: {error:#}");
                    }
                });
            }
        });
        Ok(Self {
            port,
            stop,
            thread: Some(thread),
        })
    }

    pub(crate) fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wake the accept loop so it sees the stop flag.
        let _woken = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(thread) = self.thread.take() {
            let _joined = thread.join();
        }
    }
}

/// A marker-translated working copy inside the disposable home.
pub(crate) struct Prepared {
    pub copy: PathBuf,
    pub source: String,
    pub target: String,
    pub cache: PathBuf,
}

fn run_step(
    mut command: Command,
    log: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<(bool, String, String)>> {
    let out = home_file(log, "out")?;
    let err = home_file(log, "err")?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::from(fs::File::create(&out)?))
        .stderr(Stdio::from(fs::File::create(&err)?))
        .spawn()
        .context("Could not start the marker translation.")?;
    let deadline = Instant::now() + Duration::from_secs(TRANSLATE_SECONDS);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if cancelled() || Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            break None;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let (stdout, stderr) = (fs::read_to_string(&out)?, fs::read_to_string(&err)?);
    let mut record = fs::OpenOptions::new().create(true).append(true).open(log)?;
    writeln!(record, "{command:?}\n{stdout}{stderr}")?;
    Ok(status.map(|status| (status.success(), stdout, stderr)))
}

fn home_file(log: &Path, suffix: &str) -> Result<PathBuf> {
    let parent = log.parent().context("marker log needs a parent")?;
    Ok(parent.join(format!("step.{suffix}")))
}

/// Why a marker translation did not produce a copy, as a run status.
pub(crate) enum Outcome {
    Ready(Prepared),
    Failed(&'static str, String),
    Cancelled,
}

/// Translate `original` with markers into `home/games`, using only `home`.
pub(crate) fn prepare(
    original: &Path,
    home: &Path,
    target: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<Outcome> {
    fs::create_dir(home)?;
    let home = home.canonicalize()?;
    let service = Service::start()?;
    let log = home.join("marker.log");
    let exe = std::env::current_exe()?;
    let mut target = target.to_owned();
    let configure = |target: &str| -> Result<()> {
        let config = json!({
            "config_version": 2, "source_language": "Auto", "target_language": target,
            "connections": [{"id": MODEL, "name": MODEL, "address": service.endpoint(), "model": MODEL}],
            "active_connection": MODEL,
        });
        crate::config::atomic_write(&home.join("config.json"), config.to_string().as_bytes())
    };
    let command = |args: &[&std::ffi::OsStr]| {
        let mut command = Command::new(&exe);
        command
            .args(args)
            .env("RPGMRT_HOME", &home)
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .current_dir(&home);
        command
    };
    static PAIR: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?m)^Source: (.+) -> (.+)$").unwrap());
    static SAME: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?m)^This game is already in (.+)\.$").unwrap());
    static WORKING: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?m)^Working copy: (.+)$").unwrap());
    let mut translated = None;
    for _ in 0..2 {
        configure(&target)?;
        let Some((ok, stdout, stderr)) = run_step(
            command(&["translate".as_ref(), original.as_os_str()]),
            &log,
            cancelled,
        )?
        else {
            return Ok(if cancelled() {
                Outcome::Cancelled
            } else {
                Outcome::Failed("translation-timeout", String::new())
            });
        };
        if !ok {
            return Ok(Outcome::Failed("translation-failed", stderr));
        }
        if let Some(same) = SAME.captures(&stdout) {
            // A game already in the target gets a different marker target.
            target = if same[1].eq_ignore_ascii_case("english") {
                "Spanish"
            } else {
                "English"
            }
            .into();
            continue;
        }
        translated = Some(stdout);
        break;
    }
    let Some(stdout) = translated else {
        return Ok(Outcome::Failed("translation-failed", "no target".into()));
    };
    let Some(pair) = PAIR.captures(&stdout) else {
        return Ok(Outcome::Failed(
            "translation-failed",
            "no language pair".into(),
        ));
    };
    let source = pair[1].trim().to_owned();
    let Some(copy) = WORKING.captures(&stdout) else {
        return Ok(Outcome::Failed(
            "translation-failed",
            "no working copy".into(),
        ));
    };
    let copy = PathBuf::from(copy[1].trim()).canonicalize()?;
    ensure!(
        copy.parent() == Some(home.join("games").as_path()),
        "The marker translation wrote outside its disposable home."
    );
    // The copy belongs to the marker home, not this process's app home.
    let provenance =
        crate::workdir::read_source(&copy)?.context("The marker copy has no source record.")?;
    ensure!(
        provenance.original.canonicalize()? == original.canonicalize()?,
        "The marker copy names another game."
    );
    let Some((ok, _, stderr)) = run_step(
        command(&[
            "inject".as_ref(),
            "--lang".as_ref(),
            source.as_ref(),
            "--target".as_ref(),
            target.as_ref(),
            original.as_os_str(),
        ]),
        &log,
        cancelled,
    )?
    else {
        return Ok(if cancelled() {
            Outcome::Cancelled
        } else {
            Outcome::Failed("translation-timeout", String::new())
        });
    };
    if !ok {
        return Ok(Outcome::Failed("injection-failed", stderr));
    }
    let cache = home
        .join("cache")
        .join(crate::lang::cache_file_name(&source, &target));
    if !cache.is_file() {
        bail!("The marker translation left no cache.");
    }
    Ok(Outcome::Ready(Prepared {
        copy,
        source,
        target,
        cache,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_keeps_codes_numbers_and_whitespace_with_stable_ids() {
        // Expected values come from tools/boot_check_support.py ExplorerMarker.
        assert_eq!(mark("Hello world", ""), "⟦EN⟧GEOMIIMKAALC");
        let prompt = "It contains these control codes: \\C[2], then \\C[0].\n\nx";
        let marked = mark("\\C[2]Red\\C[0] has 12 apples\nnext", prompt);
        assert_eq!(
            marked,
            "\\C[2]⟦EN⟧LKBJ\\C[0] ⟦EN⟧JBFA 12 ⟦EN⟧PFJADPFBODEB\n⟦EN⟧MGMBMJKJMIFE"
        );
        assert_eq!(mark("HP", ""), "⟦EN⟧JEE");
        assert_eq!(mark("Hello  world", ""), mark("Hello world", ""));
        assert_eq!(mark("§1§ found §2§", ""), mark("§1§ found §2§", ""));
        assert!(mark("§1§ found §2§", "").starts_with("§1§ ⟦EN⟧"));
        assert_eq!(mark("123 !", ""), "123 !");
    }

    #[test]
    fn marker_verdicts_follow_the_marker_rule() {
        assert_eq!(verdict("⟦EN⟧ABCDEF: 12"), "complete");
        assert_eq!(verdict("12/30"), "complete");
        assert_eq!(verdict("村人"), "untranslated");
        assert_eq!(verdict("⟦EN⟧ABCDEF 村人"), "partial");
        assert_eq!(verdict("⟦EN⟧ABC⟦EN⟧DEF"), "complete");
    }

    #[test]
    fn service_answers_batches_single_strings_and_probes() {
        let service = Service::start().unwrap();
        let agent = ureq::Agent::new_with_defaults();
        let url = format!("{}/v1/chat/completions", service.endpoint());
        let mut response = agent
            .post(&url)
            .send_json(json!({"messages": [{"role": "user",
                "content": "Translate this JSON array.\n\n[\"Hello world\", {\"t\": \"HP\"}]"}]}))
            .unwrap();
        let body: Value = response.body_mut().read_json().unwrap();
        let rows: Vec<String> =
            serde_json::from_str(body["choices"][0]["message"]["content"].as_str().unwrap())
                .unwrap();
        assert_eq!(rows, [mark("Hello world", ""), mark("HP", "")]);
        let mut response = agent
            .post(&url)
            .send_json(json!({"messages": [{"role": "user", "content": "Reply with exactly: OK"}]}))
            .unwrap();
        let body: Value = response.body_mut().read_json().unwrap();
        assert_eq!(body["choices"][0]["message"]["content"], "OK");
        let mut models = agent
            .get(format!("{}/v1/models", service.endpoint()))
            .call()
            .unwrap();
        let body: Value = models.body_mut().read_json().unwrap();
        assert_eq!(body["data"][0]["id"], MODEL);
    }
}
