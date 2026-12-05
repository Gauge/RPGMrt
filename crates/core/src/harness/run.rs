use super::client::{Call, Harness, Message};
use super::{
    assemble_scenes, grammar, prompt::Prompts, source_exclusion, ScenePosition, TaggedLine,
};
use crate::{
    codes::display_text,
    runtime::PromptProfile,
    scriptcheck::{completeness, leftover_count, safe_to_inject},
};
use anyhow::Result;
use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Strategy {
    #[value(name = "A")]
    A,
    #[value(name = "B")]
    B,
    #[value(name = "C")]
    C,
    #[value(name = "D")]
    D,
    #[value(name = "D+")]
    DPlus,
    #[value(name = "UI-1")]
    UiBatch,
    #[value(name = "UI-2")]
    UiLine,
}

impl Strategy {
    pub fn id(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::DPlus => "D+",
            Self::UiBatch => "UI-1",
            Self::UiLine => "UI-2",
        }
    }

    fn history(self) -> bool {
        matches!(self, Self::C | Self::D | Self::DPlus)
    }

    pub(super) fn grammar(self) -> bool {
        matches!(self, Self::D | Self::DPlus)
    }

    pub fn ui(self) -> bool {
        matches!(self, Self::UiBatch | Self::UiLine)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Backend {
    SelfHost,
    Local,
    External,
}

pub struct HarnessOptions<'a> {
    pub backend: Backend,
    pub strategy: Strategy,
    pub slots: usize,
    pub ui_batch_size: usize,
    pub loop_guard: bool,
    pub profile: Option<&'a PromptProfile>,
}

pub struct Line<'a> {
    pub text: &'a str,
    pub kind: &'a str,
    pub scene: Option<ScenePosition>,
    pub speaker: Option<&'a str>,
    pub instruction: Option<&'a str>,
}

#[derive(Default, Serialize)]
pub struct Attempt {
    pub seconds: f64,
    pub source_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub prompt_tokens_processed: Option<u64>,
    pub prompt_tokens_cached: Option<u64>,
    pub loop_guard_hit: bool,
    pub context_truncated: bool,
    pub request_failed: bool,
    pub retry: bool,
    pub accepted: bool,
    pub rows: usize,
}

#[derive(Default)]
pub struct LineResult {
    tagged: Option<String>,
    pub answer: Option<String>,
    pub outcome: &'static str,
    pub first_code_ok: bool,
    pub first_exact_echo: bool,
    pub reason: Option<&'static str>,
}

#[derive(Default)]
struct Part {
    rows: Vec<(usize, LineResult)>,
    attempts: Vec<Attempt>,
}

pub struct GroupRun {
    pub lines: Vec<LineResult>,
    pub attempts: Vec<Attempt>,
    pub seconds: f64,
    pub tokenizer_seconds: f64,
    pub tokenizer_failures: usize,
}

struct Group<'a, 'b> {
    harness: &'a Harness<'b>,
    lines: &'a [Line<'a>],
    source_tokens: &'a [Option<u64>],
    prompts: Prompts<'a>,
    glossary: &'a [(String, String)],
}

impl Harness<'_> {
    pub fn run(
        &self,
        source: &str,
        target: &str,
        lines: &[Line<'_>],
        glossary: &[(String, String)],
    ) -> GroupRun {
        let tokenize = Instant::now();
        let source_tokens: Vec<_> = lines
            .iter()
            .map(|line| self.source_tokens(line.text))
            .collect();
        let tokenizer_seconds = tokenize.elapsed().as_secs_f64();
        let tokenizer_failures = if self.options.backend == Backend::SelfHost {
            source_tokens
                .iter()
                .filter(|tokens| tokens.is_none())
                .count()
        } else {
            0
        };
        let start = Instant::now();
        let group = Group {
            harness: self,
            lines,
            source_tokens: &source_tokens,
            prompts: Prompts::new(self.options.profile, source, target),
            glossary,
        };
        let scenes = if self.options.strategy == Strategy::UiBatch {
            let mut kinds = BTreeMap::<_, Vec<_>>::new();
            for (index, line) in lines.iter().enumerate() {
                kinds.entry(line.kind).or_default().push(index);
            }
            kinds
                .into_values()
                .flat_map(|kind| {
                    kind.chunks(self.options.ui_batch_size)
                        .map(<[usize]>::to_vec)
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        } else if self.options.strategy.history() {
            assemble_scenes(
                &lines
                    .iter()
                    .map(|line| line.scene.clone())
                    .collect::<Vec<_>>(),
            )
        } else {
            (0..lines.len()).map(|index| vec![index]).collect()
        };
        let mut pieces: Vec<_> = (0..scenes.len())
            .map(|_| Mutex::new(Part::default()))
            .collect();
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..self.options.slots.min(scenes.len()) {
                scope.spawn(|| loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(scene) = scenes.get(index) else {
                        break;
                    };
                    let part = if self.options.strategy == Strategy::UiBatch {
                        group.ui_batch(scene)
                    } else {
                        group.scene(scene)
                    };
                    *pieces[index].lock().expect("result lock") = part;
                });
            }
        });
        let mut output: Vec<_> = (0..lines.len()).map(|_| LineResult::default()).collect();
        let mut attempts = Vec::new();
        for part in pieces.drain(..) {
            let part = part.into_inner().expect("result lock");
            attempts.extend(part.attempts);
            for (index, result) in part.rows {
                output[index] = result;
            }
        }
        GroupRun {
            lines: output,
            attempts,
            seconds: start.elapsed().as_secs_f64(),
            tokenizer_seconds,
            tokenizer_failures,
        }
    }
}

const HISTORY_LINES: usize = 10;
const HISTORY_BYTES: usize = 1800;
const TAG_NOTE: &str =
    "Preserve the tags exactly, with each one appearing once and pairs kept around matching text.";
const RETRY_NOTE: &str =
    "Translate the whole line without commentary. Keep required names and tags.";

struct Task<'a> {
    index: usize,
    strategy: Strategy,
    history: &'a VecDeque<(Message, Message)>,
}

struct Accepted {
    answer: String,
    tagged: String,
    outcome: &'static str,
}

impl Group<'_, '_> {
    fn scene(&self, scene: &[usize]) -> Part {
        let strategy = self.harness.options.strategy;
        let mut part = Part::default();
        let mut history = VecDeque::new();

        for &index in scene {
            let (result, turn) = self.line(
                Task {
                    index,
                    strategy,
                    history: &history,
                },
                &mut part.attempts,
            );
            if let Some(turn) = turn {
                history.push_back(turn);
                limit_history(&mut history);
            }
            part.rows.push((index, result));
        }
        part
    }

    fn line(
        &self,
        task: Task<'_>,
        attempts: &mut Vec<Attempt>,
    ) -> (LineResult, Option<(Message, Message)>) {
        let line = &self.lines[task.index];
        let source_tokens = self.source_tokens[task.index];
        let mut result = LineResult {
            outcome: "failed",
            ..LineResult::default()
        };
        if self.harness.options.loop_guard && source_tokens.is_none() {
            result.reason = Some("source token count unavailable for loop guard");
            return (result, None);
        }
        let Ok(tagged) = TaggedLine::new(line.text) else {
            result.reason = Some("source control-code input exceeds limit");
            return (result, None);
        };
        let excluded = if task.strategy == Strategy::DPlus {
            source_exclusion(self.prompts.source, self.prompts.target)
        } else {
            Vec::new()
        };
        let grammar = if task.strategy.grammar() {
            match grammar(&tagged, &excluded) {
                Ok(rules) => Some(rules),
                Err(_) => {
                    result.reason =
                        Some("per-line grammar exceeds the control-code combination limit");
                    return (result, None);
                }
            }
        } else {
            None
        };
        let mut notes = Vec::new();
        if !tagged.tags.is_empty() {
            notes.push(TAG_NOTE);
        }
        if let Some(note) = line.instruction {
            notes.push(note);
        }
        let ui_note = format!(
            "This is a game menu term ({}).",
            line.kind.replace('_', " ")
        );
        if task.strategy == Strategy::UiLine {
            notes.push(&ui_note);
        }
        let hits = self.prompts.hits(line, self.glossary);
        let input = |retry_note: bool| {
            let mut notes = notes.clone();
            if retry_note {
                notes.push(RETRY_NOTE);
            }
            let note = notes.join("\n");
            Message::new(
                "user",
                self.prompts.user(
                    &tagged.text,
                    &hits,
                    (!note.is_empty()).then_some(note.as_str()),
                ),
            )
        };
        let original_input = input(false);
        let history = task.strategy.history();
        let mut prefix: Vec<_> = self
            .prompts
            .system()
            .map(|system| Message::new("system", system))
            .into_iter()
            .collect();
        if history {
            for (user, assistant) in task.history {
                prefix.extend([user.clone(), assistant.clone()]);
            }
        }
        let mut partial: Option<Accepted> = None;
        let mut echo_seen = false;
        let mut validation_retry = false;
        let mut loop_retry = false;
        let mut retry = false;

        loop {
            let mut messages = prefix.clone();
            messages.push(if validation_retry {
                input(true)
            } else {
                original_input.clone()
            });
            let reply = self.harness.complete(
                Call {
                    messages,
                    grammar: grammar.as_deref(),
                    history,
                    source_tokens,
                    rows: 1,
                    retry,
                    discourage_repetition: loop_retry,
                },
                attempts,
            );
            let attempt = attempts.last_mut().expect("recorded request");
            if attempt.loop_guard_hit {
                // An earlier partial cannot hide two consecutive loop failures.
                if loop_retry {
                    result.reason = Some("model repeated itself");
                    return (result, None);
                }
                loop_retry = true;
                retry = true;
                continue;
            }
            let restored = reply.as_deref().and_then(|reply| tagged.restore(reply));
            if !retry {
                result.first_code_ok = restored.is_some();
                result.first_exact_echo = restored.as_deref() == Some(line.text);
            }
            let mut recheck_echo = false;
            if let (Some(answer), Some(markup)) = (restored, reply) {
                let is_echo = answer == line.text && safe_to_inject(line.text, &answer);
                if let Some(candidate) = self.check(line.text, answer, markup, echo_seen) {
                    if candidate.outcome != "partial" {
                        attempt.accepted = true;
                        return finish(result, original_input, candidate);
                    }
                    if partial.as_ref().is_none_or(|old| {
                        self.residue(&candidate.answer) < self.residue(&old.answer)
                    }) {
                        partial = Some(candidate);
                    }
                } else if is_echo && !echo_seen {
                    echo_seen = true;
                    recheck_echo = true;
                }
            }
            if loop_retry || (validation_retry && !recheck_echo) {
                break;
            }
            validation_retry = true;
            retry = true;
        }

        if let Some(candidate) = partial {
            // Partial text is reportable but does not become a scene example.
            result.answer = Some(candidate.answer);
            result.tagged = Some(candidate.tagged);
            result.outcome = "partial";
        } else {
            result.reason = Some("no valid translation after retry");
        }
        (result, None)
    }

    fn residue(&self, answer: &str) -> usize {
        leftover_count(answer, self.prompts.source, self.prompts.target)
    }

    fn check(
        &self,
        source: &str,
        answer: String,
        tagged: String,
        echo_seen: bool,
    ) -> Option<Accepted> {
        let source_has_letters = display_text(source).chars().any(char::is_alphabetic);
        if !safe_to_inject(source, &answer)
            || (source_has_letters && !display_text(&answer).chars().any(char::is_alphabetic))
        {
            return None;
        }
        let outcome = if source == answer && source_has_letters {
            if echo_seen {
                "kept"
            } else {
                return None;
            }
        } else {
            match completeness(&answer, self.prompts.source, self.prompts.target) {
                "untranslated" => return None,
                "partial" => "partial",
                _ => "translated",
            }
        };
        Some(Accepted {
            answer,
            tagged,
            outcome,
        })
    }

    fn ui_batch(&self, indexes: &[usize]) -> Part {
        let mut part = Part::default();
        let tags = indexes
            .iter()
            .map(|index| TaggedLine::new(self.lines[*index].text))
            .collect::<Result<Vec<_>>>();
        let Ok(tags) = tags else {
            part.rows = indexes
                .iter()
                .map(|index| {
                    (
                        *index,
                        LineResult {
                            outcome: "failed",
                            reason: Some("source control-code input exceeds limit"),
                            ..LineResult::default()
                        },
                    )
                })
                .collect();
            return part;
        };
        let inputs: Vec<_> = tags.iter().map(|tagged| &tagged.text).collect();
        let text = json!(inputs).to_string();
        let kind = self.lines[indexes[0]].kind.replace('_', " ");
        let mut hits: Vec<_> = indexes
            .iter()
            .flat_map(|index| self.prompts.hits(&self.lines[*index], self.glossary))
            .collect();
        hits.sort_unstable();
        hits.dedup();
        let instructions: Vec<_> = indexes
            .iter()
            .enumerate()
            .filter_map(|(position, index)| {
                self.lines[*index]
                    .instruction
                    .map(|note| format!("Item {}: {note}", position + 1))
            })
            .collect();
        let base_note = format!("These are game menu terms of one kind ({kind}). Return a JSON array of exactly {} translated strings in input order. {TAG_NOTE}", indexes.len());
        let source_tokens = indexes.iter().try_fold(0u64, |sum, index| {
            self.source_tokens[*index].map(|tokens| sum.saturating_add(tokens))
        });
        let mut partials: Vec<Option<Accepted>> = (0..indexes.len()).map(|_| None).collect();
        let mut results: Vec<_> = (0..indexes.len())
            .map(|_| LineResult {
                outcome: "failed",
                ..LineResult::default()
            })
            .collect();
        for retry in [false, true] {
            let note = [
                base_note.clone(),
                instructions.join("\n"),
                if retry {
                    RETRY_NOTE.into()
                } else {
                    String::new()
                },
            ]
            .join("\n");
            let mut messages: Vec<_> = self
                .prompts
                .system()
                .map(|s| Message::new("system", s))
                .into_iter()
                .collect();
            messages.push(Message::new(
                "user",
                self.prompts.user(&text, &hits, Some(&note)),
            ));
            let reply = self.harness.complete(
                Call {
                    messages,
                    grammar: None,
                    history: false,
                    source_tokens,
                    rows: indexes.len(),
                    retry,
                    discourage_repetition: false,
                },
                &mut part.attempts,
            );
            let parsed = reply
                .and_then(|reply| serde_json::from_str::<Vec<String>>(&reply).ok())
                .filter(|rows| rows.len() == indexes.len());
            if let Some(rows) = parsed {
                for (i, row) in rows.into_iter().enumerate() {
                    let result = &mut results[i];
                    if result.answer.is_some() {
                        continue;
                    }
                    let source = self.lines[indexes[i]].text;
                    let restored = tags[i].restore(&row);
                    if !retry {
                        result.first_code_ok = restored.is_some();
                        result.first_exact_echo = restored.as_deref() == Some(source);
                    }
                    if let Some(candidate) = restored.and_then(|answer| {
                        self.check(source, answer, row, retry && result.first_exact_echo)
                    }) {
                        if candidate.outcome == "partial" {
                            if partials[i].as_ref().is_none_or(|old| {
                                self.residue(&candidate.answer) < self.residue(&old.answer)
                            }) {
                                partials[i] = Some(candidate);
                            }
                        } else {
                            result.answer = Some(candidate.answer);
                            result.outcome = candidate.outcome;
                        }
                    }
                }
                if results.iter().all(|result| result.answer.is_some()) {
                    part.attempts.last_mut().expect("recorded request").accepted = true;
                    break;
                }
            }
        }
        for (result, partial) in results.iter_mut().zip(partials) {
            if result.answer.is_none() {
                if let Some(partial) = partial {
                    result.answer = Some(partial.answer);
                    result.outcome = "partial";
                } else {
                    result.reason = Some("no valid UI translation after retry");
                }
            }
        }
        part.rows = indexes.iter().copied().zip(results).collect();
        part
    }
}

fn finish(
    mut result: LineResult,
    user: Message,
    answer: Accepted,
) -> (LineResult, Option<(Message, Message)>) {
    let assistant = Message::new("assistant", answer.tagged.clone());
    result.answer = Some(answer.answer);
    result.tagged = Some(answer.tagged);
    result.outcome = answer.outcome;
    (result, Some((user, assistant)))
}

fn limit_history(history: &mut VecDeque<(Message, Message)>) {
    let mut bytes = history
        .iter()
        .map(|(user, assistant)| user.content.len() + assistant.content.len())
        .sum::<usize>();
    while history.len() > HISTORY_LINES || bytes > HISTORY_BYTES {
        let (user, assistant) = history.pop_front().expect("history exceeds budget");
        bytes -= user.content.len() + assistant.content.len();
    }
}
