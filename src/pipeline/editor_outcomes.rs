//! Durable, text-free diagnostics for the editor.

use crate::{cache, config, lang};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Failed,
    Partial,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Outcome {
    pub status: Status,
    pub reason: String,
    pub time: i64,
}

#[derive(Deserialize, Serialize)]
struct Record {
    version: u64,
    entries: BTreeMap<String, Outcome>,
}

fn path(game: &Path, source: &str, target: &str) -> Result<PathBuf> {
    Ok(config::state_dir().join(format!(
        "editor-outcomes-{}-{}",
        cache::game_key(game)?,
        lang::cache_file_name(source, target)
    )))
}

fn read(path: &Path) -> Result<Record> {
    let Some(data) = config::read_object(path)? else {
        return Ok(Record {
            version: 1,
            entries: BTreeMap::new(),
        });
    };
    config::check_version(data.get("version"), &path.display().to_string(), 1)?;
    Ok(serde_json::from_value(serde_json::Value::Object(data))?)
}

pub(crate) fn load(game: &Path, source: &str, target: &str) -> Result<BTreeMap<String, Outcome>> {
    Ok(read(&path(game, source, target)?)?.entries)
}

#[derive(Default)]
pub(crate) struct Run {
    updates: BTreeMap<String, (i64, Option<Outcome>)>,
}

impl Run {
    pub(super) fn record(&mut self, text: &str, answer: &super::CheckedAnswer, retried: bool) {
        use super::CheckedAnswer::*;
        let time = chrono::Utc::now().timestamp_millis();
        let problem = match answer {
            Translated(_) | Kept(_) => None,
            Partial(_) => Some((Status::Partial, "Source-language text remains.")),
            Failed(reason) if retried => Some((Status::Failed, reason.as_str())),
            // Provider errors can carry a raw response body. Activity carries
            // the original report in memory under the existing privacy rules.
            Failed(_) => Some((
                Status::Failed,
                "The request failed before an answer could be checked.",
            )),
            Refused => Some((Status::Failed, "The service refused this line.")),
        };
        self.update(text, time, problem);
    }

    #[cfg(test)]
    pub(crate) fn record_failure(&mut self, text: &str, reason: &str) {
        let time = chrono::Utc::now().timestamp_millis();
        self.update(text, time, Some((Status::Failed, reason)));
    }

    fn update(&mut self, text: &str, time: i64, problem: Option<(Status, &str)>) {
        self.updates.insert(
            crate::rpgmaker::text_key(text),
            (
                time,
                problem.map(|(status, reason)| Outcome {
                    status,
                    reason: reason.into(),
                    time,
                }),
            ),
        );
    }

    pub(crate) fn publish(self, game: &Path, source: &str, target: &str) -> Result<()> {
        if self.updates.is_empty() {
            return Ok(());
        }
        let path = path(game, source, target)?;
        std::fs::create_dir_all(config::state_dir())?;
        let _lock = config::lock_file(&path.with_extension("json.lock"))?;
        let mut state = read(&path)?;
        for (hash, (time, outcome)) in self.updates {
            if state.entries.get(&hash).is_some_and(|old| old.time > time) {
                continue;
            }
            if let Some(outcome) = outcome {
                state.entries.insert(hash, outcome);
            } else {
                state.entries.remove(&hash);
            }
        }
        config::atomic_write(&path, &serde_json::to_vec(&state)?)
    }
}
