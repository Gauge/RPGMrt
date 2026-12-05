//! The loopback server that answers the plugin in the game.

use crate::{codes, hex};
use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const PROTOCOL: u32 = 1;
const MAX_HEAD: usize = 16 << 10;
const MAX_BODY: usize = 4 << 20;
/// Keeps a full reply well below the 4 MiB the plugin accepts.
const MAX_ANSWER: usize = 64 << 10;
/// The plugin opens 4 at a time.
const MAX_CONNECTIONS: usize = 16;
/// How long a request waits for its slowest line.
const PATIENCE: Duration = Duration::from_secs(30);
/// How long the plugin may take to send a request or read a reply.
const TRANSFER: Duration = Duration::from_secs(10);

/// The app's translation pipeline.
pub trait Translator: Send + Sync {
    /// False while the model is loading or translation is paused.
    /// The game then asks again a few seconds later.
    fn ready(&self) -> bool {
        true
    }

    /// Takes new lines and returns at once; the app answers them later, from
    /// its own threads and in any order. Each line comes only once, unless it
    /// is dropped without an answer.
    fn translate(&self, batch: Batch);
}

/// Lines that appeared together in the game.
#[derive(Debug)]
pub struct Batch {
    /// Language codes as given to [`crate::install::configure`].
    pub from: String,
    pub to: String,
    pub lines: Vec<Line>,
}

/// One line to translate. Dropping it without an answer lets the game ask again.
pub struct Line {
    key: Key,
    codes: Vec<String>,
    shared: Arc<Shared>,
    settled: bool,
}

impl Line {
    pub fn text(&self) -> &str {
        &self.key.text
    }

    /// Parts of the text that the answer must repeat exactly.
    pub fn codes(&self) -> &[String] {
        &self.codes
    }

    /// False once the session is over, so queued work can be skipped.
    pub fn wanted(&self) -> bool {
        !self.shared.lock().stopped
    }

    /// Returns false, and leaves the line open, if the game couldn't use this
    /// text: it is blank, far too long, or its codes don't match.
    pub fn answer(&mut self, text: &str) -> bool {
        let usable =
            !text.trim().is_empty() && text.len() <= MAX_ANSWER && codes::intact(&self.codes, text);
        if usable {
            self.settle(Some(Answer::Text(text.to_owned())));
        }
        usable
    }

    /// Leaves the line in its original language for the rest of the session.
    pub fn refuse(mut self) {
        self.settle(Some(Answer::Never));
    }

    fn settle(&mut self, answer: Option<Answer>) {
        self.settled = true;
        let mut state = self.shared.lock();
        match answer {
            Some(answer) => state.lines.insert(self.key.clone(), answer),
            None => state.lines.remove(&self.key),
        };
        drop(state);
        self.shared.changed.notify_all();
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        if !self.settled {
            self.settle(None);
        }
    }
}

// The text stays out of logs.
impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Line({} bytes)", self.key.text.len())
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    from: Arc<str>,
    to: Arc<str>,
    text: String,
}

enum Answer {
    Pending,
    Never,
    Text(String),
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    stopped: bool,
    lines: HashMap<Key, Answer>,
    open: usize,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Where the plugin finds the bridge. The token is a secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Connection {
    pub url: String,
    pub token: String,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Connection({})", self.url)
    }
}

/// The running server. Dropping it ends the session and all of its threads.
pub struct Bridge {
    connection: Connection,
    address: SocketAddr,
    shared: Arc<Shared>,
    server: Option<JoinHandle<()>>,
}

impl Bridge {
    pub fn start(translator: Arc<dyn Translator>) -> Result<Self> {
        Self::with_patience(translator, PATIENCE)
    }

    fn with_patience(translator: Arc<dyn Translator>, patience: Duration) -> Result<Self> {
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context("opening a local port")?;
        let address = listener.local_addr()?;
        let mut token = [0; 32];
        getrandom::fill(&mut token)
            .map_err(|error| anyhow::anyhow!("no random numbers: {error}"))?;
        let connection = Connection {
            url: format!("http://{address}/translate"),
            token: hex(&token),
        };
        let shared = Arc::<Shared>::default();
        let server = Server {
            shared: shared.clone(),
            translator,
            authorization: format!("Bearer {}", connection.token),
            patience,
        };
        let server = thread::Builder::new()
            .name("unity-bridge".into())
            .spawn(move || server.run(&listener))?;
        Ok(Self {
            connection,
            address,
            shared,
            server: Some(server),
        })
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.shared.lock().stopped = true;
        self.shared.changed.notify_all();
        // Wakes the thread that waits for connections.
        let woken = TcpStream::connect_timeout(&self.address, Duration::from_secs(1)).is_ok();
        if let Some(server) = self.server.take() {
            if woken || server.is_finished() {
                let _ = server.join();
            }
        }
    }
}

#[derive(Deserialize)]
struct Request {
    v: u32,
    from: String,
    to: String,
    lines: Vec<Asked>,
}

#[derive(Deserialize)]
struct Asked {
    id: i64,
    text: String,
    #[serde(default)]
    codes: Vec<String>,
}

#[derive(Serialize)]
struct Reply {
    v: u32,
    lines: Vec<Answered>,
}

#[derive(Serialize)]
struct Answered {
    id: i64,
    text: String,
}

struct Server {
    shared: Arc<Shared>,
    translator: Arc<dyn Translator>,
    authorization: String,
    patience: Duration,
}

impl Server {
    fn run(&self, listener: &TcpListener) {
        thread::scope(|scope| loop {
            let stream = listener.accept();
            let mut state = self.shared.lock();
            if state.stopped {
                break;
            }
            let Ok((stream, _)) = stream else {
                drop(state);
                thread::sleep(Duration::from_millis(50));
                continue;
            };
            // One connection too many is closed, and the plugin tries again.
            if state.open == MAX_CONNECTIONS {
                continue;
            }
            state.open += 1;
            drop(state);
            let work = move || {
                let _ = self.serve(&stream);
                self.shared.lock().open -= 1;
            };
            let started = thread::Builder::new()
                .name("unity-request".into())
                .spawn_scoped(scope, work);
            if started.is_err() {
                self.shared.lock().open -= 1;
            }
        });
    }

    /// Repeats a read or write until it can go ahead, the time is up or the
    /// session ends. Windows has no way to wake a thread that blocks in one.
    fn patiently(
        &self,
        end: Instant,
        mut transfer: impl FnMut() -> io::Result<usize>,
    ) -> io::Result<usize> {
        loop {
            match transfer() {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                result => return result,
            }
            if Instant::now() >= end || self.shared.lock().stopped {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn serve(&self, stream: &TcpStream) -> io::Result<()> {
        stream.set_nonblocking(true)?;
        let (status, body) = match self.read(stream)? {
            Ok(body) => catch_unwind(AssertUnwindSafe(|| self.reply(&body)))
                .unwrap_or(Err("500 Internal Server Error"))
                .map_or_else(|status| (status, String::new()), |body| ("200 OK", body)),
            Err(status) => (status, String::new()),
        };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let reply = head + &body;
        let mut left = reply.as_bytes();
        let end = Instant::now() + TRANSFER;
        while !left.is_empty() {
            left = &left[self.patiently(end, || { stream }.write(left))?..];
        }
        Ok(())
    }

    /// Reads the whole request, then says whether it is one to answer: a reply
    /// sent before the end could be lost when the connection closes.
    fn read(&self, stream: &TcpStream) -> io::Result<Result<Vec<u8>, &'static str>> {
        let end = Instant::now() + TRANSFER;
        let read = |buffer: &mut Vec<u8>| -> io::Result<()> {
            let mut part = [0; 16 << 10];
            let count = self.patiently(end, || { stream }.read(&mut part))?;
            buffer.extend_from_slice(&part[..count]);
            Ok(())
        };
        let mut buffer = Vec::new();
        let (start, length, waits, verdict) = loop {
            read(&mut buffer)?;
            let mut headers = [httparse::EMPTY_HEADER; 64];
            let mut request = httparse::Request::new(&mut headers);
            match request.parse(&buffer) {
                Ok(httparse::Status::Complete(start)) => {
                    let header = |name: &str| {
                        let found = request
                            .headers
                            .iter()
                            .find(|h| h.name.eq_ignore_ascii_case(name));
                        found.map(|header| header.value)
                    };
                    let length = header("Content-Length").and_then(|value| {
                        std::str::from_utf8(value)
                            .ok()?
                            .trim()
                            .parse::<usize>()
                            .ok()
                    });
                    let Some(length) = length else {
                        return Ok(Err("411 Length Required"));
                    };
                    let verdict = if !same(
                        header("Authorization").unwrap_or(b""),
                        self.authorization.as_bytes(),
                    ) {
                        Err("401 Unauthorized")
                    } else if (request.method, request.path) != (Some("POST"), Some("/translate")) {
                        Err("404 Not Found")
                    } else {
                        Ok(())
                    };
                    break (start, length, header("Expect").is_some(), verdict);
                }
                Ok(httparse::Status::Partial) if buffer.len() < MAX_HEAD => {}
                _ => return Ok(Err("400 Bad Request")),
            }
        };
        if length > MAX_BODY {
            return Ok(Err("413 Content Too Large"));
        }
        // .NET can ask for this before it sends the body.
        if waits && buffer.len() == start {
            { stream }.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        while buffer.len() < start + length {
            read(&mut buffer)?;
        }
        Ok(verdict.map(|()| buffer[start..start + length].to_vec()))
    }

    fn reply(&self, body: &[u8]) -> Result<String, &'static str> {
        let request: Request = serde_json::from_slice(body).map_err(|_| "400 Bad Request")?;
        if request.v != PROTOCOL {
            return Err("400 Bad Request");
        }
        let (from, to) = (Arc::<str>::from(request.from), Arc::<str>::from(request.to));
        let asked: Vec<_> = request
            .lines
            .into_iter()
            .map(|line| {
                let key = Key {
                    from: from.clone(),
                    to: to.clone(),
                    text: line.text,
                };
                (line.id, key, line.codes)
            })
            .collect();

        let ready = self.translator.ready();
        let mut lines = Vec::new();
        let mut state = self.shared.lock();
        if ready {
            for (_, key, codes) in &asked {
                if !state.lines.contains_key(key) {
                    state.lines.insert(key.clone(), Answer::Pending);
                    lines.push(Line {
                        key: key.clone(),
                        codes: codes.clone(),
                        shared: self.shared.clone(),
                        settled: false,
                    });
                }
            }
        } else if !asked
            .iter()
            .any(|(_, key, _)| state.lines.contains_key(key))
        {
            return Err("503 Service Unavailable");
        }
        drop(state);
        if !lines.is_empty() {
            self.translator.translate(Batch {
                from: from.to_string(),
                to: to.to_string(),
                lines,
            });
        }

        let waiting = |state: &mut State| {
            !state.stopped
                && asked
                    .iter()
                    .any(|(_, key, _)| matches!(state.lines.get(key), Some(Answer::Pending)))
        };
        let (state, _) = self
            .shared
            .changed
            .wait_timeout_while(self.shared.lock(), self.patience, waiting)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let lines = asked
            .iter()
            .filter_map(|(id, key, _)| match state.lines.get(key) {
                Some(Answer::Text(text)) => Some(Answered {
                    id: *id,
                    text: text.clone(),
                }),
                _ => None,
            })
            .collect();
        drop(state);
        serde_json::to_string(&Reply { v: PROTOCOL, lines })
            .map_err(|_| "500 Internal Server Error")
    }
}

/// Takes as long for a near miss as for a wild guess.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |found, (a, b)| found | (a ^ b)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const SHORT: Duration = Duration::from_millis(150);

    /// Answers by what the line says, and keeps what it should be slow with.
    #[derive(Default)]
    struct App {
        paused: AtomicBool,
        asked: AtomicUsize,
        slow: Mutex<Vec<Line>>,
    }

    impl Translator for App {
        fn ready(&self) -> bool {
            !self.paused.load(Ordering::SeqCst)
        }

        fn translate(&self, batch: Batch) {
            assert_eq!((batch.from.as_str(), batch.to.as_str()), ("ja", "en"));
            self.asked.fetch_add(batch.lines.len(), Ordering::SeqCst);
            for mut line in batch.lines {
                match line.text() {
                    "slow" => self.slow.lock().unwrap().push(line),
                    "never" => line.refuse(),
                    "drop" => {}
                    "panic" => panic!("expected by the test"),
                    "bad" => {
                        assert!(!line.answer(" \n"));
                        assert!(!line.answer("lost its code"));
                        assert!(!line.answer(&"x".repeat(MAX_ANSWER + 1)));
                        assert!(line.answer("good <b>"));
                    }
                    text => assert!(line.answer(&format!("EN {text}"))),
                }
            }
        }
    }

    fn start(patience: Duration) -> (Arc<App>, Bridge) {
        let app = Arc::<App>::default();
        let bridge = Bridge::with_patience(app.clone(), patience).unwrap();
        (app, bridge)
    }

    fn raw(address: SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    fn post(bridge: &Bridge, token: &str, body: &str) -> (u16, String) {
        let reply = raw(
            bridge.address,
            &format!(
                "POST /translate HTTP/1.1\r\nHost: x\r\nauthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        let (head, body) = reply.split_once("\r\n\r\n").unwrap();
        (head[9..12].parse().unwrap(), body.to_owned())
    }

    fn ask(bridge: &Bridge, texts: &[&str]) -> (u16, Value) {
        let lines: Vec<_> = texts
            .iter()
            .enumerate()
            .map(|(id, text)| {
                let codes: &[&str] = if *text == "bad" { &["<b>"] } else { &[] };
                json!({ "id": id + 7, "text": text, "codes": codes, "speaker": "later" })
            })
            .collect();
        let body = json!({ "v": 1, "from": "ja", "to": "en", "lines": lines, "scene": "later" });
        let (status, body) = post(bridge, &bridge.connection.token, &body.to_string());
        (status, serde_json::from_str(&body).unwrap_or(Value::Null))
    }

    #[test]
    fn answers_by_id_and_remembers() {
        let (app, bridge) = start(PATIENCE);
        assert!(bridge.connection.url.starts_with("http://127.0.0.1:"));
        for _ in 0..2 {
            let (status, reply) = ask(&bridge, &["漢字", "never", "bad", "漢字"]);
            assert_eq!(status, 200);
            assert_eq!(
                reply,
                json!({"v": 1, "lines": [
                    {"id": 7, "text": "EN 漢字"},
                    {"id": 9, "text": "good <b>"},
                    {"id": 10, "text": "EN 漢字"},
                ]})
            );
        }
        assert_eq!(
            app.asked.load(Ordering::SeqCst),
            3,
            "each line is translated once"
        );
    }

    #[test]
    fn a_slow_line_comes_later_without_being_asked_twice() {
        let (app, bridge) = start(SHORT);
        for _ in 0..2 {
            assert_eq!(
                ask(&bridge, &["slow", "a"]).1["lines"],
                json!([{"id": 8, "text": "EN a"}])
            );
        }
        let mut line = app.slow.lock().unwrap().pop().unwrap();
        assert!(app.slow.lock().unwrap().is_empty());
        assert!(line.answer("done"));
        drop(line);
        assert_eq!(
            ask(&bridge, &["slow"]).1["lines"],
            json!([{"id": 7, "text": "done"}])
        );
    }

    #[test]
    fn a_dropped_line_ends_the_wait_and_is_asked_again() {
        let (app, bridge) = start(PATIENCE);
        for count in 1..3 {
            assert_eq!(ask(&bridge, &["drop"]).1["lines"], json!([]));
            assert_eq!(app.asked.load(Ordering::SeqCst), count);
        }
        assert_eq!(ask(&bridge, &["panic"]).0, 500);
        assert_eq!(
            ask(&bridge, &["a"]).0,
            200,
            "the bridge survives a fault in the app"
        );
    }

    #[test]
    fn a_pause_still_gives_known_answers() {
        let (app, bridge) = start(PATIENCE);
        ask(&bridge, &["a"]);
        app.paused.store(true, Ordering::SeqCst);
        assert_eq!(ask(&bridge, &["b"]).0, 503);
        assert_eq!(
            ask(&bridge, &["b", "a"]).1["lines"],
            json!([{"id": 8, "text": "EN a"}])
        );
        app.paused.store(false, Ordering::SeqCst);
        assert_eq!(ask(&bridge, &["b"]).0, 200);
    }

    #[test]
    fn refuses_everything_else() {
        let (app, bridge) = start(PATIENCE);
        let token = bridge.connection.token.clone();
        let good = r#"{"v":1,"from":"ja","to":"en","lines":[{"id":1,"text":"a"}]}"#;
        assert_eq!(post(&bridge, "wrong", good).0, 401);
        assert_eq!(post(&bridge, "", good).0, 401);
        assert_eq!(app.asked.load(Ordering::SeqCst), 0);
        assert_eq!(post(&bridge, &token, "{").0, 400);
        assert_eq!(
            post(&bridge, &token, &good.replace(":1,\"from", ":2,\"from")).0,
            400
        );
        assert_eq!(post(&bridge, &token, good).0, 200);

        let with = |line: &str, headers: &str| {
            raw(
                bridge.address,
                &format!("{line} HTTP/1.1\r\nAuthorization: Bearer {token}\r\n{headers}\r\n"),
            )
        };
        assert!(with("GET /translate", "Content-Length: 0\r\n").contains(" 404 "));
        assert!(with("POST /other", "Content-Length: 0\r\n").contains(" 404 "));
        assert!(with("POST /translate", "").contains(" 411 "));
        assert!(with("POST /translate", "Content-Length: 99999999\r\n").contains(" 413 "));
        assert!(raw(bridge.address, "\0\0\r\n\r\n").contains(" 400 "));
    }

    #[test]
    fn supports_clients_that_wait_before_the_body() {
        let (_, bridge) = start(PATIENCE);
        let mut stream = TcpStream::connect(bridge.address).unwrap();
        let body = r#"{"v":1,"from":"ja","to":"en","lines":[]}"#;
        let head = format!(
            "POST /translate HTTP/1.1\r\nAuthorization: Bearer {}\r\nExpect: 100-continue\r\nContent-Length: {}\r\n\r\n",
            bridge.connection.token,
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        let mut part = [0; 25];
        stream.read_exact(&mut part).unwrap();
        assert_eq!(&part, b"HTTP/1.1 100 Continue\r\n\r\n");
        stream.write_all(body.as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        assert!(reply.ends_with(r#"{"v":1,"lines":[]}"#), "{reply}");
    }

    #[test]
    fn stopping_ends_every_thread_at_once() {
        let (app, bridge) = start(PATIENCE);
        let address = bridge.address;
        let shared = Arc::downgrade(&bridge.shared);
        let idle = TcpStream::connect(address).unwrap();
        let connection = bridge.connection.clone();
        let waiting = thread::spawn(move || {
            let body = r#"{"v":1,"from":"ja","to":"en","lines":[{"id":1,"text":"slow"}]}"#;
            let mut stream = TcpStream::connect(address).unwrap();
            let head = format!(
                "POST /translate HTTP/1.1\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n\r\n{body}",
                connection.token,
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            let _ = stream.read_to_end(&mut Vec::new());
        });
        while app.slow.lock().unwrap().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        let clock = Instant::now();
        drop(bridge);
        assert!(
            clock.elapsed() < Duration::from_secs(5),
            "{:?}",
            clock.elapsed()
        );
        waiting.join().unwrap();
        assert!(TcpStream::connect(address).is_err());
        let mut line = app.slow.lock().unwrap().pop().unwrap();
        assert!(!line.wanted());
        assert!(line.answer("too late"), "answering late is harmless");
        drop((line, idle));
        assert!(
            shared.upgrade().is_none(),
            "nothing keeps the session alive"
        );
        assert_eq!(Arc::strong_count(&app), 1);
    }
}
