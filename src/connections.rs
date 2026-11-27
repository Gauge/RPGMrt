//! Connection metadata and discovery for services the user can select.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A service's Retry-After applies to the connection, including workers
/// attempting recovery on different lines from the same translation run.
#[derive(Default)]
pub(crate) struct RequestCooldown(Mutex<Option<Instant>>);

impl RequestCooldown {
    pub(crate) fn defer(&self, delay: Duration) {
        let now = Instant::now();
        // Retain a deadline beyond the retry budget, even when the remote
        // server supplies a delay too large for Instant to represent.
        let deadline = now + delay.min(Duration::from_secs(86400));
        let mut until = self.0.lock().expect("request cooldown");
        *until = Some(until.map_or(deadline, |old| old.max(deadline)));
    }

    pub(crate) fn remaining(&self) -> Option<Duration> {
        self.0
            .lock()
            .expect("request cooldown")
            .and_then(|until| until.checked_duration_since(Instant::now()))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: String,
    pub name: String,
    pub address: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_key: bool,
}

impl Connection {
    pub fn privacy(&self) -> Privacy {
        Privacy::for_address(&self.address)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Privacy {
    ThisMachine,
    Network,
    Internet,
}

impl Privacy {
    pub fn for_address(address: &str) -> Self {
        if let Ok(uri) = address.parse::<ureq::http::Uri>() {
            if let Some(host) = uri.host() {
                if host.trim_end_matches('.').eq_ignore_ascii_case("localhost") {
                    return Self::ThisMachine;
                }
                let ip = host.trim_matches(['[', ']']).parse::<IpAddr>();
                match ip {
                    Ok(IpAddr::V4(ip)) => return Self::v4(ip),
                    Ok(IpAddr::V6(ip)) => {
                        if let Some(ip) = ip.to_ipv4_mapped() {
                            return Self::v4(ip);
                        }
                        if ip.is_loopback() {
                            return Self::ThisMachine;
                        }
                        if ip.is_unique_local() || ip.is_unicast_link_local() {
                            return Self::Network;
                        }
                    }
                    Err(_) => {}
                }
            }
        }
        Self::Internet
    }

    fn v4(ip: Ipv4Addr) -> Self {
        if ip.is_loopback() {
            Self::ThisMachine
        } else if ip.is_private() || ip.is_link_local() {
            Self::Network
        } else {
            Self::Internet
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ThisMachine | Self::Network => "your network",
            Self::Internet => "internet",
        }
    }
}

/// A tokenizer-free estimate. Count UTF-8 bytes and include JSON framing
/// plus the usual system prompt per batch. Context, reasoning and retries
/// vary by model and can make actual usage higher.
#[derive(Clone, Debug, Default)]
pub struct TokenEstimate {
    pub input: usize,
    pub output: usize,
}

impl TokenEstimate {
    pub(crate) fn for_lines<'a>(
        lines: impl IntoIterator<Item = &'a str>,
        cfg: &crate::config::Map<String, crate::config::Value>,
    ) -> Self {
        Self::for_line_sizes(
            lines
                .into_iter()
                .map(|line| (line.len(), line.chars().count())),
            cfg,
        )
    }

    pub(crate) fn for_line_sizes(
        lines: impl IntoIterator<Item = (usize, usize)>,
        cfg: &crate::config::Map<String, crate::config::Value>,
    ) -> Self {
        use crate::config::{get_i64, DEFAULT_BATCH_STRINGS};
        let max_lines = get_i64(cfg, "batch_strings", DEFAULT_BATCH_STRINGS).max(1) as usize;
        let max_chars = get_i64(cfg, "batch_chars", 4500).max(1) as usize;
        let mut estimate = Self::default();
        let (mut chars, mut count) = (0, 0);
        for (bytes, line_chars) in lines {
            if count == 0 || count >= max_lines || chars + line_chars > max_chars {
                estimate.input += 600;
                chars = 0;
                count = 0;
            }
            chars += line_chars;
            count += 1;
            let text = bytes.div_ceil(4);
            estimate.input += text + 4;
            estimate.output += text + 2;
        }
        estimate
    }

    pub fn label(&self, price_per_million: Option<f64>) -> String {
        let mut label = format!(
            "Estimated tokens · {} input · {} output",
            self.input, self.output
        );
        if let Some(price) = price_per_million.filter(|price| price.is_finite() && *price >= 0.0) {
            let cost = price * (self.input + self.output) as f64 / 1_000_000.0;
            label.push_str(&format!(" · ≈ ${cost:.4} USD"));
        }
        label
    }
}

pub const PORTS: &[(&str, u16)] = &[
    ("Ollama", 11434),
    ("LM Studio", 1234),
    ("llama.cpp", 8080),
    ("KoboldCpp", 5001),
    ("vLLM", 8000),
    ("Jan", 1337),
];

#[derive(Clone, Debug)]
pub struct Service {
    pub name: &'static str,
    pub address: String,
    pub models: Vec<String>,
}

fn subnet_targets(interfaces: &[Ipv4Addr]) -> Vec<SocketAddrV4> {
    let mut subnets = std::collections::BTreeSet::new();
    for ip in interfaces.iter().filter(|ip| ip.is_private()) {
        let [a, b, c, _] = ip.octets();
        subnets.insert([a, b, c]);
    }
    subnets
        .into_iter()
        .flat_map(|[a, b, c]| (1..=254).map(move |d| Ipv4Addr::new(a, b, c, d)))
        .filter(|ip| !interfaces.contains(ip))
        .flat_map(|ip| {
            PORTS
                .iter()
                .map(move |&(_, port)| SocketAddrV4::new(ip, port))
        })
        .collect()
}

pub(crate) fn local_services() -> Vec<Service> {
    discover(
        &PORTS
            .iter()
            .map(|&(_, port)| SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
            .collect::<Vec<_>>(),
        &|| false,
        &|_, _| {},
        crate::provider::discover_service,
    )
}

pub(crate) fn scan_network(ctl: &crate::pipeline::Ctl) -> Result<Vec<Service>> {
    let targets = subnet_targets(&crate::runtime::interface_ipv4()?);
    Ok(discover(
        &targets,
        &|| ctl.cancelled(),
        &|done, total| ctl.set_progress(done, total),
        crate::provider::discover_service,
    ))
}

fn discover(
    targets: &[SocketAddrV4],
    cancelled: &(impl Fn() -> bool + Sync),
    progress: &(impl Fn(usize, usize) + Sync),
    probe: impl Fn(SocketAddrV4) -> Option<Service> + Sync,
) -> Vec<Service> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new((0, Vec::new()));
    progress(0, targets.len());
    std::thread::scope(|scope| {
        for _ in 0..targets.len().min(32) {
            let (next, results, probe) = (&next, &results, &probe);
            scope.spawn(move || {
                while !cancelled() {
                    let index = next.fetch_add(1, Relaxed);
                    let Some(&target) = targets.get(index) else {
                        break;
                    };
                    let found = probe(target);
                    let mut state = results.lock().expect("discovery results lock");
                    state.0 += 1;
                    if let Some(service) = found {
                        state.1.push((index, service));
                    }
                    progress(state.0, targets.len());
                }
            });
        }
    });
    let (_, mut found) = results.into_inner().expect("discovery results lock");
    found.sort_by_key(|(index, _)| *index);
    found.into_iter().map(|(_, service)| service).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_targets_only_private_distinct_slash_24s_and_standard_ports() {
        let targets = subnet_targets(&[
            Ipv4Addr::new(10, 20, 30, 1),
            Ipv4Addr::new(10, 20, 30, 2),
            Ipv4Addr::new(172, 16, 42, 17),
            Ipv4Addr::new(169, 254, 4, 8),
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::new(172, 32, 0, 2),
        ]);
        assert_eq!(targets.len(), (252 + 253) * PORTS.len());
        assert_eq!(*targets[0].ip(), Ipv4Addr::new(10, 20, 30, 3));
        assert!(targets.iter().all(|target| target.ip().is_private()
            && PORTS.iter().any(|&(_, port)| port == target.port())));
    }

    #[test]
    fn cancelled_discovery_does_not_probe_any_target() {
        let targets = [SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1234)];
        assert!(discover(
            &targets,
            &|| true,
            &|done, total| assert_eq!((done, total), (0, 1)),
            |_| panic!("cancelled probe")
        )
        .is_empty());
    }

    #[test]
    fn estimating_tokens_is_local_and_includes_only_lines_and_supplied_price() {
        let mut cfg = crate::config::defaults();
        cfg.insert("batch_strings".into(), 1.into());
        let estimate = TokenEstimate::for_lines(["abcd", "defghijk"], &cfg);
        assert_eq!((estimate.input, estimate.output), (1211, 7));
        assert_eq!(
            estimate.label(None),
            "Estimated tokens · 1211 input · 7 output"
        );
        assert!(estimate.label(Some(10.0)).contains("≈ $0.0122 USD"));
        assert_eq!(TokenEstimate::for_lines([], &cfg).output, 0);
    }

    #[test]
    fn privacy_distinguishes_loopback_private_and_public() {
        assert_eq!(
            Privacy::for_address("http://localhost:1234"),
            Privacy::ThisMachine
        );
        assert_eq!(
            Privacy::for_address("http://[::ffff:127.0.0.1]:1234"),
            Privacy::ThisMachine
        );
        assert_eq!(
            Privacy::for_address("http://192.168.1.77"),
            Privacy::Network
        );
        assert_eq!(Privacy::for_address("http://[fe80::1]"), Privacy::Network);
        assert_eq!(
            Privacy::for_address("https://api.example.com"),
            Privacy::Internet
        );
    }
}
