use super::glossary_hits;
use crate::{lang::canonical_lang_key, runtime::PromptProfile};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativePrompt {
    pub model_card: String,
    pub system: Option<String>,
    pub user: String,
    pub constrained_user: Option<String>,
    #[serde(default)]
    pub language_names: std::collections::BTreeMap<String, String>,
}

pub(super) struct Prompts<'a> {
    pub(super) native: Option<&'a NativePrompt>,
    pub(super) source: &'a str,
    pub(super) target: &'a str,
}

impl<'a> Prompts<'a> {
    pub(super) fn new(
        profile: Option<&'a PromptProfile>,
        source: &'a str,
        target: &'a str,
    ) -> Self {
        Self {
            native: profile.and_then(|profile| profile.native_prompt.as_ref()),
            source,
            target,
        }
    }

    fn language(&self, name: &'a str) -> &'a str {
        self.native
            .and_then(|prompt| prompt.language_names.get(&canonical_lang_key(name)))
            .map_or(name, String::as_str)
    }

    pub(super) fn system(&self) -> Option<String> {
        let template = match self.native {
            Some(native) => native.system.as_deref()?,
            None => "Translate {src} game text into {tgt}. Return only the translation.",
        };
        Some(render(
            template,
            self.language(self.source),
            self.language(self.target),
            "",
            "",
        ))
    }

    pub(super) fn user(
        &self,
        text: &str,
        hits: &[(&str, &str)],
        instruction: Option<&str>,
    ) -> String {
        let terms = hits
            .iter()
            .map(|(source, target)| format!("{source} → {target}"))
            .collect::<Vec<_>>()
            .join("; ");
        let constrained = !terms.is_empty() || instruction.is_some();
        let template = self.native.map_or("{text}", |prompt| {
            if constrained {
                prompt.constrained_user.as_deref().unwrap_or(&prompt.user)
            } else {
                &prompt.user
            }
        });
        let mut notes = String::new();
        if !terms.is_empty() {
            notes.push_str("Terminology: ");
            notes.push_str(&terms);
        }
        if let Some(instruction) = instruction {
            if !notes.is_empty() {
                notes.push('\n');
            }
            notes.push_str(instruction);
        }
        let prompt = render(
            template,
            self.language(self.source),
            self.language(self.target),
            text,
            &notes,
        );
        if constrained && !template.contains("{notes}") {
            format!("{notes}\n\n{prompt}")
        } else {
            prompt
        }
    }

    pub(super) fn hits(
        &self,
        line: &super::Line<'_>,
        glossary: &'a [(String, String)],
    ) -> Vec<(&'a str, &'a str)> {
        glossary_hits(line.text, line.speaker, glossary)
    }
}

fn render(template: &str, source: &str, target: &str, text: &str, notes: &str) -> String {
    let parts = [
        ("{src}", source),
        ("{tgt}", target),
        ("{text}", text),
        ("{notes}", notes),
    ];
    let mut rendered = String::new();
    let mut rest = template;
    while let Some((at, field, value)) = parts
        .iter()
        .filter_map(|(field, value)| rest.find(field).map(|at| (at, field, value)))
        .min_by_key(|(at, _, _)| *at)
    {
        rendered.push_str(&rest[..at]);
        rendered.push_str(value);
        rest = &rest[at + field.len()..];
    }
    rendered.push_str(rest);
    rendered
}
