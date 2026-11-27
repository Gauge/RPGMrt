# Improving a translation (in the editor, and lines Translate couldn't do)

Decisions (2026-11-22):
- There is **one translation method**. **Translate** does every line in one pass, with the tuned batch method measured in [`local-hosting.md`](local-hosting.md).
- The separate Fast / Heavy choice is removed.
- A slower, more careful process, **Improve**, re-checks individual lines in the advanced editor (**Improve** on a line). This document owns its design.

**"Improve text on screen" and its F8 key were removed**: in use it did not
reach the text players wanted translated, and Auto fix covers that better.
[Auto fix](live-translation.md#auto-fix) replaces it while playing.

**One model does everything** (owner, 2026-11-27). The separate **Improve
model** setting and Translate's finishing step that used it are removed. The
model selected under **Translator** writes and judges Improve's candidates,
translates, and retries failed lines in Translate and Auto fix. It can be
changed at any time, even mid-translation
([Switching models](live-translation.md#switching-models)). On an 8 GB
laptop the 2B translator and the 9B Improve model swapped for every Auto fix
retry and every finishing step, about 20 seconds each.

## Why not a whole-game second pass

The Heavy pass was measured on the reference game. Translated with Index-Translate 9B:
- it added 1 h 15 min to a 22 min translation;
- it changed 3.5 % of lines;
- in a graded sample of changed lines it made 6 better, 3 worse and 31 no different.

Re-checking every line is mostly wasted work, and an unguided second opinion is often a sideways move. Improve spends the effort only on the lines a person picks in the editor (or names on the command line), with much more context, and the player chooses which suggestions to use.

## The process

For each line:

1. **Gather context**, all from data RPGMrt already has; no model call is needed:
   - the scene: up to about a dozen lines before and after, with their current translations, the speaker, and the map or menu it is on (the scene index);
   - the game's names: actor, class, item, skill, state, enemy and map names whose source appears in the line, each with its current translation. This replaces Heavy's model-built glossary, which took 37 minutes on the reference game;
2. **Write candidates** with the selected translator. The scene's earlier lines go in as a conversation (the [harness](harness.md)'s strategy C: source as the user turn, accepted translation as the assistant turn), followed by the line itself. This gives the translator what the batch pass lacked: who is speaking, to whom, and what was just said. It produces two candidates with different sampling.
3. **Check** every candidate with the existing checks:
   - codes intact;
   - written in the target language;
   - complete;
   - not an echo of the request;
   - no text copied from other lines;
   - names consistent with step 1.

   Candidates that fail are dropped.
4. **Judge.** The selected translator judges its own candidates. There is
   no model swap. A Local or External model must support a JSON schema to
   judge. Every verdict is schema-constrained and validated before it can
   select a candidate. A translation-only model (Index-Translate, or a
   connection marked `endpoint_translation_only`) does not judge.
5. **Result.**
   - **In the editor:** **Use suggestion** saves the suggestion and
     **Keep current** dismisses it.
   - When the translator cannot judge, the first validated candidate is
     labelled **Not checked by a judge**. It still requires an explicit
     choice.
   - The editor can suggest a change to manual and reviewed lines for the
     user to consider. The unattended command line protects them.
   - Activity records suggestions, kept lines, failures and accepted changes.

Provenance: an accepted result is saved with pass `improved` and the translator and judge models. It outranks a plain translation; manual and reviewed entries still outrank it (see [`cache-format.md`](cache-format.md)).

## Lines Translate couldn't do

Decisions (2026-11-27; this replaces the 2026-11-25 finishing step).

**Translate** asks every line without a usable translation: lines that
failed or were refused, and incomplete ones (a partial best attempt with
source-language words left). Inside a run, a line whose batch answer fails a
check goes down the recovery ladder (asked again alone, with the same
model). A line with a usable, reviewed or hand-edited translation is never
asked by a plain Translate, so pressing **Translate** again retries exactly
the lines still left.

When lines are still left at the end, Translate says so: "N lines are still
untranslated. Switch to a larger model and press Translate to retry them."
The game page lists the first few with **Open in editor**. There is no
automatic second model.

An incomplete line keeps its partial attempt until an answer passes every
check. A change to an existing translation is never applied by Translate's
gap-filling run; it stays a suggestion, through the editor (or **Translate
everything again**).

### The finishing step it replaces

1.0.0 retried those lines at the end of Translate with a separate Improve
model. On the desktop RTX 5080, Index-Translate 2B left 5 of 246 lines, and
the finishing step stopped the 2B server and finished all 5 with
Index-Translate 9B in one batch: 2.0 s of generation plus 22 s to load and
verify the 9B file. Switching to the 9B and pressing **Translate** does the
same work now, by the user's choice, without a swap on every run.

## Decision after measurement (2026-11-22)

The Improve study measured all variants (numbers in the section below). None met the target of fewer than 1 change in 20 being worse. The judged variant (B, Gemma 4 12B) was the most reliable: in a graded sample, 7 changes were better and 2 worse. **Improve therefore suggests and the user decides** in the editor. Automatic application is re-measured once the character sheet (pronouns) feeds Improve. It is enabled only if it meets the target.

Auto fix does not change an existing usable translation either: it only asks
lines with no usable answer, exactly like Translate's gap-filling run.

## Command line

```sh
rpgmrt improve <game> --line <location-or-hash> …
rpgmrt improve <game> --line <location-or-hash> … --apply
```

Use the location, location hash or unique source hash from
[`rpgmrt edit --list`](editor.md). The command prints each result and its reason.
`--apply` runs unattended. It applies only a candidate preferred by a judge
and protects manual and reviewed lines. Results go to the live table during a
monitored session. Otherwise the command injects them into the working copy.

## Measurements

The Improve study compared context-rich candidates (A), the same candidates with a judge
(B), and direct review and revision by a general model (C). The target for
automatic application was fewer than 1 worse change in 20 and about 30 s
per screen of four lines on the 8 GB laptop (the budget of the on-screen
Improve that was removed on 2026-11-26).

### Desktop trial, 2026-11-22

The RTX 5080 ran llama.cpp b12627 with CUDA, a 4,096-token context and one slot
per process. The trial used 56 sampled human-reference lines across seven
directions and all 40 lines from the graded sample. All 40 graded lines
matched extracted scene context. The corpus drafts came from the earlier batch
profile. The graded comparison used the earlier drafts and cached neighbours.
Variant A picked the first candidate that passed validation. B replayed the
same candidates through a judge. C sent the source, current answer and
context to the general model for direct review. A positive or negative chrF2
delta counts as better or worse on the corpus. The graded-sample grades compare
meaning, voice, scene continuity and control-code placement against the
current draft.

Index-Translate 9B used 5,400 MiB at startup. Gemma 4 12B used 7,744 MiB, so
together they exceed the laptop's 8 GiB. Index took 2.29 s to load and 0.67 s
to unload. Gemma took 3.53 s to load on the first run and 2.60 s on the
repeat, then 0.66 s to unload. Returning to Index took 1.77 s to reload.
The forward swap therefore took 3.26–4.20 s on the desktop and the return
took 2.43 s.

The first unconstrained Gemma trial returned invalid JSON in all 83 judge
calls and applied no changes. The repeat used the managed server's JSON
schema with the same candidates. The client validated the returned verdict
before accepting it.

| Variant | Corpus better | Corpus worse | Mean chrF2 delta | Graded better / worse / same / uncertain | Desktop seconds per line, corpus / graded | Desktop seconds for 4 graded lines | Estimated laptop seconds for 4 graded lines |
|---|---:|---:|---:|---:|---:|---:|---:|
| A · first valid Index candidate | 21/56 | 24/56 (24/47 changed) | −0.59 | 11 / 6 / 22 / 1 | 0.83 / 0.42 | 1.7 | 2.0 |
| B · Gemma 4 12B judge | 10/56 | 7/56 (7/17 changed) | +1.18 | 7 / 2 / 30 / 1 | 1.59 / 1.08 | 7.6–8.5 | 12.9–29.6 |
| C · Gemma 4 12B direct | 9/56 | 12/56 (12/23 changed) | +0.84 | 3 / 3 / 34 / 0 | 2.24 / 1.21 | 8.1–9.0 | 15.7–32.4 |
| B · Qwen3.5 2B judge, both resident | 0/56 | 1/56 (1/1 changed) | −0.02 | 1 / 1 / 38 / 0 | 0.98 / 0.54 | 2.2 | 3.0 |
| C · Qwen3.5 2B direct, both resident | 2/56 | 1/56 (1/4 changed) | +1.04 | 0 / 0 / 40 / 0 | 1.03 / 0.58 | 2.3 | 5.0 |

Index and the experimental Qwen3.5 2B judge occupied 7,032 MiB together on
the desktop. Qwen loaded in 1.26 s and unloaded in 0.36 s. The co-resident
rows assume both models are ready. Direct review failed validation or the
response protocol on 39/96 lines with Gemma and 80/96 with Qwen. A failure
kept the current wording. The 40-line grading sheet and per-line results
stayed local.

Estimates use the earlier Index 9B desktop and laptop throughput comparison
(1.18× longer on the laptop), historical matched general-model generation
throughput (2.16×), and a 1.59–5.22× load-time range from historical laptop
and desktop runs. The laptop figures for Gemma include the forward swap.
Returning to Index adds about 4–13 s. Gemma's desktop usage leaves 448 MiB
on an otherwise empty 8 GiB card. The estimate assumes it fits, and excludes
game and desktop VRAM, scene extraction and the live-table refresh. The
laptop was disconnected during the trial.
