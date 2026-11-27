#[cfg(test)]
use super::catalogue_models;
use super::{CatalogueEntry, Hardware, TESTED_LANGUAGES};
use crate::codes::BatchLiterals;
use crate::config;
use crate::connections::Connection;
use crate::lang::canonical_lang_key;
use crate::llm::Llm;
use crate::pipeline::{self, CheckedAnswer, Ctl};
use crate::scriptcheck::benchmark_completeness;
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;
use std::time::Instant;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct LanguagePair {
    source: String,
    target: String,
}

impl LanguagePair {
    pub fn new(source: &str, target: &str) -> Result<Self> {
        let source = canonical_lang_key(source);
        let target = canonical_lang_key(target);
        ensure!(
            TESTED_LANGUAGES.contains(&source.as_str())
                && TESTED_LANGUAGES.contains(&target.as_str()),
            "Choose two languages from the tested set"
        );
        ensure!(
            source != target,
            "Choose different source and target languages"
        );
        Ok(Self { source, target })
    }

    pub fn parse(pair: &str) -> Result<Self> {
        let (source, target) = pair.split_once(':').context("Expected SOURCE:TARGET")?;
        ensure!(!target.contains(':'), "Expected SOURCE:TARGET");
        Self::new(source, target)
    }
}

impl fmt::Display for LanguagePair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} → {}", self.source, self.target)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum PairRating {
    Poor,
    Ok,
    Good,
}

impl fmt::Display for PairRating {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Poor => "Poor",
            Self::Ok => "OK",
            Self::Good => "Good",
        })
    }
}

/// Store raw counts over all selected lines and the reference control when
/// available. Code integrity measures the first properly sized reply.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairMeasurement {
    pub strings: usize,
    pub accepted: usize,
    pub complete: usize,
    #[serde(default)]
    pub reference_complete: Option<usize>,
    pub code_checks: usize,
    pub code_failures: usize,
    pub chrf: f64,
    pub lines_per_minute: f64,
}

impl PairMeasurement {
    fn completeness_percent(&self) -> f64 {
        // A control with no complete verdicts cannot calibrate the metric.
        let denominator = self
            .reference_complete
            .filter(|&count| count > 0)
            .unwrap_or(self.strings);
        (100.0 * self.complete as f64 / denominator as f64).min(100.0)
    }

    pub fn rating(&self) -> PairRating {
        if self
            .measures_against(PairRating::Good)
            .into_iter()
            .all(|(_, value, minimum)| value >= minimum)
        {
            PairRating::Good
        } else if self
            .measures_against(PairRating::Ok)
            .into_iter()
            .all(|(_, value, minimum)| value >= minimum)
        {
            PairRating::Ok
        } else {
            PairRating::Poor
        }
    }

    fn measures_against(&self, rating: PairRating) -> [(&'static str, f64, f64); 3] {
        let (quality, acceptance, completeness) = match rating {
            PairRating::Good => (38.0, 95.0, 85.0),
            PairRating::Ok | PairRating::Poor => (25.0, 85.0, 70.0),
        };
        [
            ("chrF2", self.chrf, quality),
            (
                "acceptance %",
                100.0 * self.accepted as f64 / self.strings as f64,
                acceptance,
            ),
            ("completeness %", self.completeness_percent(), completeness),
        ]
    }

    pub fn rating_detail(&self) -> String {
        let mut detail = self.summary();
        let next = match self.rating() {
            PairRating::Good => return detail,
            PairRating::Ok => PairRating::Good,
            PairRating::Poor => PairRating::Ok,
        };
        let misses: Vec<_> = self
            .measures_against(next)
            .into_iter()
            .filter(|(_, value, minimum)| value < minimum)
            .map(|(metric, value, minimum)| format!("{metric} {value:.1} < {minimum:.0}"))
            .collect();
        detail.push_str(&format!("\nBelow {next} · {}", misses.join(" · ")));
        detail
    }

    pub fn summary(&self) -> String {
        self.format_summary(true)
    }

    pub fn quality_summary(&self) -> String {
        self.format_summary(false)
    }

    fn format_summary(&self, include_speed: bool) -> String {
        let mut summary = format!(
            "chrF2 {:.1} · {}/{} accepted · {}/{} complete · {}/{} codes intact on first reply",
            self.chrf,
            self.accepted,
            self.strings,
            self.complete,
            self.strings,
            self.code_checks - self.code_failures,
            self.code_checks,
        );
        if include_speed {
            summary.push_str(&format!(" · {:.0} lines/min", self.lines_per_minute));
        }
        if let Some(reference) = self
            .reference_complete
            .filter(|&count| count != self.strings)
        {
            summary.push_str(&format!(
                " · {reference}/{} reference complete",
                self.strings
            ));
            if reference > 0 {
                summary.push_str(&format!(
                    " · {:.1}% calibrated complete",
                    self.completeness_percent()
                ));
            }
        }
        summary
    }

    fn valid(&self) -> bool {
        self.strings > 0
            && self.complete <= self.accepted
            && self.accepted <= self.strings
            && self
                .reference_complete
                .is_none_or(|count| count <= self.strings)
            && self.code_failures <= self.code_checks
            && self.code_checks <= self.strings
            && (0.0..=100.0).contains(&self.chrf)
            && self.lines_per_minute.is_finite()
            && self.lines_per_minute > 0.0
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairEvidence {
    pub host: String,
    pub source: String,
    pub target: String,
    pub synthetic: PairMeasurement,
    #[serde(default)]
    pub human: Option<PairMeasurement>,
}

impl PairEvidence {
    pub fn rating(&self) -> PairRating {
        self.human.map_or(self.synthetic.rating(), |human| {
            self.synthetic.rating().min(human.rating())
        })
    }

    pub fn quality(&self) -> f64 {
        self.human.unwrap_or(self.synthetic).chrf
    }

    pub(super) fn key(&self) -> Result<LanguagePair> {
        let pair = LanguagePair::new(&self.source, &self.target)?;
        ensure!(
            super::one_line(&self.host)
                && self.source == pair.source
                && self.target == pair.target
                && self.synthetic.valid()
                && self.human.is_none_or(|human| human.valid()),
            "invalid language-pair evidence for {pair}"
        );
        Ok(pair)
    }
}

impl CatalogueEntry {
    pub fn evidence_for(&self, pair: &LanguagePair) -> Option<&PairEvidence> {
        self.pair_evidence
            .iter()
            .find(|row| row.source == pair.source && row.target == pair.target)
    }
}

pub(in crate::runtime) fn compare_quality(
    left: Option<&PairEvidence>,
    right: Option<&PairEvidence>,
) -> std::cmp::Ordering {
    left.map(PairEvidence::rating)
        .cmp(&right.map(PairEvidence::rating))
        .then_with(|| match (left, right) {
            (Some(left), Some(right)) => left.quality().total_cmp(&right.quality()),
            _ => std::cmp::Ordering::Equal,
        })
}

pub fn recommendation_for_pair(
    pair: &LanguagePair,
    hardware: &Hardware,
    cpu_only: bool,
) -> Result<Option<&'static CatalogueEntry>> {
    let rows = crate::runtime::speed::ranked_models(
        Some(pair),
        hardware,
        cpu_only,
        &crate::runtime::speed::Resources::detect(hardware),
        &crate::runtime::speed::History::default(),
    )?;
    Ok(crate::runtime::speed::best_for_pair(&rows).map(|row| row.entry))
}

const SYNTHETIC: &str = include_str!("../../../bench/synthetic-v1.json");

#[derive(Deserialize)]
struct SyntheticSet {
    version: u32,
    items: Vec<SyntheticLine>,
}

#[derive(Deserialize)]
struct SyntheticLine {
    id: String,
    source_language: String,
    text: String,
    category: String,
    #[serde(default)]
    constraint: String,
    #[serde(default)]
    keep: Vec<String>,
}

type SyntheticIndex = HashMap<String, Vec<SyntheticLine>>;

fn synthetic() -> Result<&'static SyntheticIndex> {
    static INDEX: OnceLock<Result<SyntheticIndex>> = OnceLock::new();
    INDEX
        .get_or_init(|| {
            let set: SyntheticSet = serde_json::from_str(SYNTHETIC)?;
            ensure!(set.version == 1, "Unsupported synthetic test set version");
            let mut index: SyntheticIndex = HashMap::new();
            for item in set.items {
                index
                    .entry(canonical_lang_key(&item.source_language))
                    .or_default()
                    .push(item);
            }
            Ok(index)
        })
        .as_ref()
        .map_err(|error| anyhow::anyhow!("{error:#}"))
}

// Within v1 the locale prefixes differ, and the final numeric ID identifies
// the same scenario in each edition. Category matching catches misalignment.
pub fn synthetic_reference(target: &str, id: &str, category: &str) -> Result<&'static str> {
    let key = canonical_lang_key(target);
    let (_, scenario) = id
        .rsplit_once('-')
        .context("Invalid synthetic scenario ID")?;
    synthetic()?
        .get(&key)
        .into_iter()
        .flatten()
        .find(|row| {
            row.category == category
                && row
                    .id
                    .rsplit_once('-')
                    .is_some_and(|(_, suffix)| suffix == scenario)
        })
        .map(|row| row.text.as_str())
        .with_context(|| format!("No synthetic reference for {id} in {target}"))
}

fn test_model(
    llm: &Llm,
    pair: &LanguagePair,
    ctl: &Ctl,
    log: &mut dyn FnMut(&str),
) -> Result<PairMeasurement> {
    let index = synthetic()?;
    let rows = index
        .get(&pair.source)
        .filter(|rows| !rows.is_empty())
        .context("No synthetic test lines for this source language")?;
    let source = rows[0].source_language.as_str();
    let target = index
        .get(&pair.target)
        .and_then(|rows| rows.first())
        .context("No synthetic test lines for this target language")?
        .source_language
        .as_str();
    let texts: Vec<_> = rows.iter().map(|row| row.text.clone()).collect();
    let references: Vec<_> = rows
        .iter()
        .map(|row| synthetic_reference(target, &row.id, &row.category))
        .collect::<Result<_>>()?;
    let reference_complete = rows
        .iter()
        .zip(&references)
        .filter(|(row, reference)| {
            benchmark_completeness(&row.text, reference, source, target, &row.keep) == "complete"
        })
        .count();
    let (max_batch, max_chars) = llm.batch_limits();
    let batches = pipeline::make_batches(&texts, max_batch, max_chars);
    let mut stats = PairMeasurement {
        strings: rows.len(),
        accepted: 0,
        complete: 0,
        reference_complete: Some(reference_complete),
        code_checks: 0,
        code_failures: 0,
        chrf: 0.0,
        lines_per_minute: 0.0,
    };
    let mut done = 0;
    let mut translated_batch = false;
    let start = Instant::now();
    llm.start_measurement();
    ctl.stage("Testing synthetic translations");
    ctl.set_progress(0, rows.len());
    for batch in &batches {
        ensure!(!ctl.cancelled(), "Language-pair test cancelled");
        let selected = &rows[done..done + batch.len()];
        let others = BatchLiterals::new(batch);
        let prepared: Vec<_> = batch.iter().map(|text| llm.prepare_line(text)).collect();
        let masked: Vec<_> = prepared.iter().map(|line| line.masked.clone()).collect();
        let contexts: Vec<_> = selected.iter().map(|row| row.constraint.clone()).collect();
        let fixed_names: Vec<_> = selected
            .iter()
            .flat_map(|row| &row.keep)
            .map(|term| (term.clone(), term.clone()))
            .collect();
        let replies = llm.translate_batch(
            &masked,
            source,
            target,
            Some(&contexts),
            &fixed_names,
            &[],
            0,
        );
        if let Some(reply) = llm
            .take_first_batch_reply()
            .filter(|reply| reply.answers.len() == batch.len())
        {
            stats.code_checks += batch.len();
            stats.code_failures += prepared
                .iter()
                .zip(reply.answers)
                .filter(|(line, answer)| line.restore(answer).is_none())
                .count();
        }
        match replies {
            Ok(replies) => {
                translated_batch = true;
                for (i, row) in selected.iter().enumerate() {
                    let reference = references[done + i];
                    let verdict = |answer| {
                        benchmark_completeness(&row.text, answer, source, target, &row.keep)
                    };
                    let (answer, _) = pipeline::check_batch_answer(
                        llm,
                        &prepared[i],
                        replies.get(i).map(String::as_str),
                        Some((&others, i)),
                        source,
                        target,
                        &contexts[i],
                    );
                    match answer {
                        CheckedAnswer::Translated(text)
                        | CheckedAnswer::Kept(text)
                        | CheckedAnswer::Partial(text) => {
                            stats.accepted += 1;
                            stats.complete += usize::from(verdict(&text) == "complete");
                            stats.chrf += super::chrf::score(&text, reference);
                        }
                        CheckedAnswer::Failed(reason) => {
                            log(&format!("Synthetic line {} failed: {reason}", row.id))
                        }
                        CheckedAnswer::Refused => {
                            log(&format!("Synthetic line {} was refused", row.id))
                        }
                    }
                }
            }
            Err(error) => log(&format!(
                "Synthetic batch ending at line {} failed: {error:#}",
                done + batch.len()
            )),
        }
        done += batch.len();
        ctl.set_progress(done, rows.len());
    }
    ensure!(!ctl.cancelled(), "Language-pair test cancelled");
    ensure!(
        translated_batch,
        "The endpoint did not return a usable test batch. See the test log for details."
    );
    stats.chrf /= rows.len() as f64;
    stats.lines_per_minute = 60.0 * rows.len() as f64 / start.elapsed().as_secs_f64();
    Ok(stats)
}

pub fn test_connection_pair(
    cfg: &Map<String, Value>,
    connection: Option<&Connection>,
    pair: &LanguagePair,
    ctl: &Ctl,
    log: &mut dyn FnMut(&str),
) -> Result<PairMeasurement> {
    let mut settings = config::defaults();
    for key in [
        "timeout",
        "thinking_effort",
        "no_thinking",
        "batch_strings",
        "batch_chars",
    ] {
        if let Some(value) = cfg.get(key) {
            settings.insert(key.into(), value.clone());
        }
    }
    if let Some(connection) = connection {
        settings.insert("api_url".into(), connection.address.clone().into());
        settings.insert("model".into(), connection.model.clone().into());
        if connection.has_key {
            let key = config::saved_connection_key(&connection.id)?
                .context("API key unavailable. Set it again in Translator.")?;
            settings.insert("api_key".into(), key.into());
        }
    } else {
        for key in ["api_url", "model", "api_key"] {
            if let Some(value) = cfg.get(key) {
                settings.insert(key.into(), value.clone());
            }
        }
    }
    let llm = Llm::new(&settings, log)?;
    if let Some(connection) = connection.filter(|c| !c.model.trim().is_empty()) {
        ensure!(
            llm.model == connection.model.trim(),
            "Endpoint selected '{}' instead of '{}'",
            llm.model,
            connection.model
        );
    }
    test_model(&llm, pair, ctl, log)
}

pub fn test_managed_pair(
    model: &super::ManagedModel,
    pair: &LanguagePair,
    ctl: &Ctl,
    log: &mut dyn FnMut(&str),
) -> Result<PairMeasurement> {
    let llm = Llm::new_managed(&config::defaults(), model, log)?;
    test_model(&llm, pair, ctl, log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tested_direction_has_aligned_synthetic_references() {
        let by_language = synthetic().unwrap();
        for &source in TESTED_LANGUAGES {
            assert!(by_language[source].len() >= 30);
            for &target in TESTED_LANGUAGES {
                if source == target {
                    continue;
                }
                for item in &by_language[source] {
                    let reference = synthetic_reference(target, &item.id, &item.category).unwrap();
                    assert!(
                        crate::codes::raw_codes_ok(&item.text, reference),
                        "{} to {target}",
                        item.id
                    );
                }
            }
        }
    }

    #[test]
    fn embedded_controls_match_live_synthetic_scoring_in_all_directions() {
        let by_language = synthetic().unwrap();
        let models: Vec<_> = catalogue_models().unwrap().collect();
        for &source in TESTED_LANGUAGES {
            for &target in TESTED_LANGUAGES.iter().filter(|&&target| target != source) {
                let pair = LanguagePair::new(source, target).unwrap();
                let count = by_language[source]
                    .iter()
                    .filter(|row| {
                        let reference =
                            synthetic_reference(target, &row.id, &row.category).unwrap();
                        benchmark_completeness(&row.text, reference, source, target, &row.keep)
                            == "complete"
                    })
                    .count();
                for model in &models {
                    let evidence = model.evidence_for(&pair).unwrap();
                    assert_eq!(evidence.synthetic.reference_complete, Some(count), "{pair}");
                    assert!(evidence
                        .human
                        .is_none_or(|human| human.reference_complete.is_some()));
                }
            }
        }
    }

    #[test]
    fn rating_checks_each_metric_and_keeps_pair_variants_distinct() {
        let good = PairMeasurement {
            strings: 100,
            accepted: 95,
            complete: 85,
            reference_complete: None,
            chrf: 38.0,
            code_checks: 95,
            code_failures: 1,
            lines_per_minute: 100.0,
        };
        assert_eq!(good.rating(), PairRating::Good);
        for ok in [
            PairMeasurement { chrf: 37.9, ..good },
            PairMeasurement {
                accepted: 94,
                ..good
            },
            PairMeasurement {
                complete: 84,
                ..good
            },
        ] {
            assert_eq!(ok.rating(), PairRating::Ok);
        }
        assert_eq!(
            PairMeasurement {
                complete: 69,
                ..good
            }
            .rating(),
            PairRating::Poor
        );
        assert_eq!(
            LanguagePair::parse("ja:EN").unwrap(),
            LanguagePair::parse("Japanese:English").unwrap()
        );
        assert!(LanguagePair::parse("zh-Hant:zh-Hans").is_ok());
        assert!(LanguagePair::parse("ja:Japanese").is_err());
    }

    #[test]
    fn calibrates_only_completeness_against_the_matching_reference() {
        let measurement = PairMeasurement {
            strings: 34,
            accepted: 33,
            complete: 23,
            reference_complete: Some(27),
            chrf: 38.0,
            code_checks: 34,
            code_failures: 0,
            lines_per_minute: 100.0,
        };
        assert_eq!(measurement.rating(), PairRating::Good);
        assert!(measurement
            .rating_detail()
            .contains("27/34 reference complete"));
        assert_eq!(
            PairMeasurement {
                accepted: 32,
                ..measurement
            }
            .rating(),
            PairRating::Ok
        );
        assert_eq!(
            PairMeasurement {
                chrf: 37.9,
                ..measurement
            }
            .rating(),
            PairRating::Ok
        );
        assert_eq!(
            PairMeasurement {
                complete: 22,
                ..measurement
            }
            .rating(),
            PairRating::Ok
        );
        for absent in [None, Some(0), Some(34)] {
            assert_eq!(
                PairMeasurement {
                    reference_complete: absent,
                    ..measurement
                }
                .rating(),
                PairRating::Poor
            );
        }
        assert!(!PairMeasurement {
            reference_complete: Some(35),
            ..measurement
        }
        .valid());
    }
}
