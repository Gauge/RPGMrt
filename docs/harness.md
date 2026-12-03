# Translation harness: how a model is asked to translate

Translate's first request is the game title (the one the Library shows:
`package.json` `title`, else `System.json` `gameTitle`), alone, with the same
checks as any line. It is cached at once, so the Library can show it while the
rest is translated. A failed title is asked first again on the next run. Empty
titles, titles made only of control codes and the folder-name fallback are
not asked.

Translate assembles requests from the MV/MZ scene index. Conversations,
choice branches, common events and CSV message pages each have separate
batches in command order. Picture, sound and other presentation commands
can connect messages in the same conversation. A common-event call connects
messages only when its commands and nested calls can be classified as
presentation. Speaker labels refer to the zero-based row index
in the system prompt. Applicable pronouns and glossary renderings are
context alongside the unchanged JSON array request. Follow
[Characters and pronouns](characters.md) for precedence and editing.


Status: **design agreed; the experiment runs as part of Phase 1**, while the
managed local models are being hooked up. Written 2026-11-21. The aim was to
set the existing prompting method aside and find the
simplest task a model can be given that still produces accurate translations at
reasonable speed.

This document owns how a request to a model is shaped: unit of work, context,
code handling, output format and constraints. The model catalogue and runtime
live in [`local-hosting.md`](local-hosting.md); the checks that judge an answer
live in [`translation-checks.md`](translation-checks.md).

## Why the current method is hard for small models

Today one request asks the model to do several hard things at once:
- read about ten rules;
- translate up to 40 unrelated lines;
- tell context lines from lines to translate;
- keep numbered `§N§` markers;
- escape backslashes inside JSON;
- return exactly N items in order.

Each is a place a 1–9 B model slips, and the recovery ladder in `llm.rs` exists
to clean up after it. The goal is to stop asking for most of that.

## Ideas, each removing one burden

1. **One line per request, plain-text answer.** No JSON, no counting, no
   alignment. The "wrong number of answers" and "broken JSON" failures
   disappear.
2. **The scene as conversation history.** Translate a scene (a conversation,
   common event or map event page) line by line, with the earlier lines of the
   scene as previous chat turns: the source as the user turn, the accepted
   translation as the assistant turn. This gives context, speaker continuity
   and examples of the expected output for free. llama.cpp reuses the cached
   prefix (`cache_prompt`), so each new line costs only its own tokens. The
   history is capped (e.g. the last 8–12 lines) to bound the context.
3. **Codes become tags.**
   - Paired codes become paired tags: `\C[2]…\C[0]` → `<c2>…</c2>`.
   - Argument codes become self-closing tags: `\N[1]` → `<n1/>`, `%1` → `<p1/>`.
   - Models preserve HTML-like tags far better than invented markers, pairs stay
     paired by construction, and there are no backslashes to escape.
   - Pure timing codes at the very start or end of a line (`\.`, `\|`, `\!`,
     `\^`, `\>`, `\<`) are stripped before translation and restored after.
   - The mapping is reversible and checked: unmasking must reproduce exactly the
     original codes (rule B3).
4. **Per-line grammar on our own server.** llama.cpp accepts a GBNF grammar per
   request. Build one from the line's tags:
   - every required tag appears exactly once;
   - paired tags nest correctly;
   - movable tags may appear in any permitted order;
   - nothing else that looks like a tag can appear.

   The model then *cannot* drop, invent or unbalance a code. **Optionally, for
   pairs with different scripts**, the grammar also excludes the source script's
   letters, so a Korean→English answer cannot keep Hangul. That is measured
   before it is trusted, since kept names may legitimately need the source
   script.
5. **The model's native prompt, minimal rules.**
   - Dedicated translation models (Hy-MT2, Index-Translate) get exactly the
     instruction they were trained on.
   - General models get one or two sentences.
   - This lives in the per-model prompt profiles (`catalogue/prompt-profiles.json`).
6. **Only the glossary entries this line uses.** Include just the names and
   terms whose source text appears in the current line (plus the scene's
   speaker), not a 300-entry list.
7. **UI text treated separately.** Item, skill and menu terms have no scene. They
   are batched by kind with a "these are game menu terms" instruction, or sent
   one by one, whichever the experiment shows works better.
8. **Heavy is an editing pass.** Give the model the source, the Fast draft and
   the scene, and ask for a corrected line, or the same line if it is already
   right. Small models are better editors than translators from scratch.

## Proposed shape

**Self Host (our own llama.cpp server):**
- scenes run in order, one line per request;
- the scene so far is the chat history;
- codes are tagged, with a per-line grammar;
- only the glossary hits for that line are included;
- the model's native prompt is used;
- UI terms go through their own short path;
- Heavy is an editing pass over Fast.

The existing language-ID, completeness and code checks stay as the safety net.

**Speed** comes from prefix-cache reuse within a scene and parallel server
slots for independent scenes. The history-based strategies keep each
scene sequential.

**Local and External connections** (Ollama, LM Studio, hosted APIs) may not
support grammars or cache reuse. They keep tags, history and native prompts but
rely on validation and retries instead of guarantees. Batching may still win
there; the experiment measures that rather than assuming it.

## The experiment

The strategies were implemented as switchable modes of the measurement
build, so they ran through the real masking and check code:

| Id | Strategy |
|---|---|
| A | Current batched JSON (the baseline; the earlier benchmark runs) |
| B | One line per request, plain text, tags, native prompt |
| C | B plus scene history |
| D | C plus a per-line grammar (Self Host only) |
| D+ | D plus the source-script exclusion for crossed-script pairs |
| UI-1 / UI-2 | UI terms batched by kind vs one by one |
| H | Heavy editing pass over the best of B–D (retired with Heavy) |

**Data:**
- the synthetic set (`bench/synthetic-v1.json`, all 13 tested languages);
- a local reference corpus built from officially localized games
  (Sample Title A JA→ES/TR/UK, Sample Title B EN→ES/PT/FR, Sample Title C
  ZH-Hant↔EN). It is never committed, and only scores are reported.

Scenes need ordered lines, so the corpus builder adds scene grouping (event
page or common event, in command order).

**Machines:** a desktop (RTX 5080, plus a CPU-only run) and a laptop
(RTX 3070 Mobile, plus a CPU-only run).

**Models:** the earlier benchmark's shortlist, all fitting 16 GB of VRAM (CONTRIBUTING E4).

**Measured per strategy, model and machine:**
- quality: chrF against human references;
- code integrity: codes intact after unmasking;
- completeness verdicts;
- exact-echo rate;
- lines per minute;
- tokens per second;
- peak RAM and VRAM;
- failure and retry counts.

**Deciding:**
- The winning strategy per backend becomes the default.
- Model selection is re-checked under it, since a model that loses under A may
  win under C/D.
- Per-model prompt profiles are tuned under the chosen strategy, not under A.

## Decisions

1. **Translation concurrency** (2026-11-22). The production pipeline builds
   each batch within a scene. Independent batches can overlap, including two
   batches in the same scene when their prompts only use source text and saved
   metadata. If a batch's speaker or terminology would use a name translated
   by an earlier batch, it waits for that batch to publish. Results reach the
   cache and live table in scan order, even when a later request finishes first.
   See [managed slot sizing](local-hosting.md#server-lifecycle) and [endpoint
   overrides](configuration.md#expert-translation-overrides) for each backend.
2. **Output length cap: adopted** (2026-11-21), narrowly:
   - **Scope:** only one-line requests to RPGMrt's own Self Host server, with
     the model's thinking switched off.
   - **Size:** 4 × the source line's tokens + 64, with a floor of 96.
   - **Hitting the cap means a loop, not a translation.** The truncated answer is
     never kept or written. The line is retried once with settings that
     discourage repetition (e.g. a repetition penalty). If it loops again, it is
     marked failed with "model repeated itself", which the activity log shows.
   - **Enabled only after the experiment's data confirms the multiplier:** no
     legitimate answer may come near 4 × + 64. If any does, raise the multiplier
     first.
3. **Batch output cap: allowed** (2026-11-23). Runaway batches can fill the
   model context before they stop. Enable a cap per profile only after a
   comparison shows accuracy within the uncapped runs' variation.
4. **External single-line retries** use `max_tokens: 8000` when no smaller
   guard applies (owner, 2026-12-02). RPGMrt discards truncated answers. When
   an HTTP 400 or 422 names `max_tokens`, it replays the request once without
   the limit and remembers the rejection for that connection.

### Sizing and recovering a batch

The candidate limit is `max(128, 4 × source tokens + 8 × rows + 64)`.
The multiplier belongs to the prompt profile. Self Host tokenizes only
the JSON array of masked source rows, which includes their punctuation and
escaping. The eight tokens per row and fixed 64 leave room for answer
framing and shorter strings. Scene notes, glossary entries and system
instructions do not count toward output length. When a qualified catalogue
model is confirmed to answer directly on Local or External, use the source
array's UTF-8 byte count in place of tokenizer counts. Self Host also uses
that estimate if its tokenizer request fails. An endpoint that explicitly
rejects `max_tokens` gets the same request without the cap for the rest of
the run.

When the endpoint reports `finish_reason: length` or at least the requested
number of completion tokens, discard the entire reply before parsing. Split
the request once, retaining each half's source and speaker context. If a half
hits its new cap, the affected rows go through normal single-line validation.
Self Host uses its existing one-line cap and repetition retry. Activity
records each batch cap hit and what recovery does next. The run summary
includes the number of hits. The repetition detectors still check replies
that arrive below the cap.

The profiles and their limits are in the
[prompt profiles](local-hosting.md#prompt-profiles).

### Validating answers after decoding

Before storing a model answer, Translate checks for a leading JSON separator
inside the decoded string. It strips the separator only if the source has
neither character and the remainder supplies positive target-language evidence,
keeps the control codes and clears a conservative length check. Otherwise it
re-asks the line.

Translate uses the benchmark's visible length ratios for collapsed answers,
with additional evidence such as a single character, punctuation or only a
speaker label. It skips this check for Chinese, Japanese and Korean targets,
where one character can carry a word. An all-caps English echo on a Latin-script
target needs evidence of an untranslated label to trigger a retry. Glossary
terms and compact indicators can still be kept.

## Results

### Method

Each strategy (A, B, C, D, D+, UI-1, UI-2) ran against an endpoint that
already had the selected model loaded. A candidate's native harness prompt
came from its `harness-*` profile (those live in
`bench/prompt-profiles.json`, outside the app catalogue). The dedicated translation profiles cite
the model cards and keep the instruction in the user turn. The general
profiles use a short instruction written for RPGMrt in the documented chat
format. The benchmark leaves app translation on the existing pipeline.

The benchmark records per-pair scores and timing, without saving source or
answer text. On Self Host, A's raw source tokens were also counted
through batch recovery. B–H measure those counts
automatically on Self Host. An output exceeds the experimental threshold
when completion tokens are greater than four times the raw source tokens
plus 64. A and UI-1 apply this calculation to the sum of source tokens for
the whole request. Request duration includes the HTTP call. Throughput
excludes separate tokenizer requests. Output-length distributions report
median, 95th percentile and maximum ratios. Counts of accepted answers
within 10% of the threshold flag cases that still need a quality judgment.

C and D use the prior accepted translations as chat turns. The last ten
turn pairs are eligible and the rendered history must fit an additional
1,800-byte budget. Reuse comes from the server's prompt tokens processed and
cached counters. UI results cover eligible menu, item, skill and system
terms. The `kept-names` set adds synthetic
references that require retaining a name in the source script. The main
synthetic set has no human references, so its chrF is blank.

### Correctness checks on 2026-11-21

| Check | Result |
|---|---|
| Tag round trips | All 442 embedded synthetic rows and the sources and references for 2,660 aligned rows in eight local corpora restored byte for byte. |
| Tagged GBNF on b12627 | D and D+ both produced code-intact first replies for two synthetic tagged lines on SmolLM2-135M. Both runs reported server prompt processing and cache reuse. This check verified request compatibility and code integrity. |
| HTTP and validation checks | Scripted tests covered A recovery token counts, chat history and grammar, UI grouping, Heavy edits, retained-name conflicts, code-only replies, and loop-guard truncation and retry. |
| Parallel slot policy | Unit tests verified the VRAM reserve, RAM reserve, model evidence and returning to one slot on rising latency. |

### Focused GPU comparison on 2026-11-22

The desktop comparison covered Hy-MT2 1.8B and 7B under A, C and D. The
laptop comparison measured A for both models. Each completed cell uses the same 816 synthetic lines across 24 language pairs
and 231 human-reference lines across eight corpus directions. The corpus
uses up to 32 aligned rows per direction. It includes both directions of
the Traditional Chinese and English references. The original games were
read only.

Both NVIDIA GPUs used llama.cpp b12627 with one slot, a 4,096-token
context, thinking disabled and a fixed seed. A used batches of up to eight
strings. The server erased the slot cache before each dataset, with
cross-slot prompt snapshots disabled. C and D reused the prefix across
requests within the dataset. The requests were uncapped, with context
shifting disabled.

Accepted counts include translated text, deliberate keeps and safe
partials. Complete counts use the language check. A scores first-reply
codes where the batch has the right number of answers. In C and D every
input has its own request, and the error count is the number of first
replies that did not restore. Runaway counts use measured requests as the
denominator, so the denominators differ between batch and line strategies.

Laptop C and D, CPU runs, measurements at higher slot counts, the cap
trial and the broader strategy comparison are deferred.

#### Desktop GPU, RTX 5080

Synthetic set

| Model | Strategy | chrF2 | Accepted | Complete | First-reply code errors | Lines/min | Runaways | Runaway seconds |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Hy-MT2 1.8B | A | — | 812/816 | 730/816 | 7/688 | 1249 | 0/172 | 0.0 |
| Hy-MT2 1.8B | C | — | 773/816 | 683/816 | 18/816 | 1233 | 0/884 | 0.0 |
| Hy-MT2 1.8B | D | — | 785/816 | 694/816 | 0/816 | 882 | 1/870 | 13.1 |
| Hy-MT2 7B | A | — | 815/816 | 719/816 | 3/784 | 352 | 1/161 | 31.1 |
| Hy-MT2 7B | C | — | 816/816 | 720/816 | 0/816 | 557 | 0/822 | 0.0 |
| Hy-MT2 7B | D | — | 816/816 | 720/816 | 0/816 | 551 | 0/822 | 0.0 |

Human-reference corpus

| Model | Strategy | chrF2 | Accepted | Complete | First-reply code errors | Lines/min | Runaways | Runaway seconds |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Hy-MT2 1.8B | A | 37.18 | 224/231 | 192/231 | 2/175 | 297 | 1/65 | 10.4 |
| Hy-MT2 1.8B | C | 33.69 | 194/231 | 166/231 | 10/231 | 374 | 0/274 | 0.0 |
| Hy-MT2 1.8B | D | 34.15 | 199/231 | 171/231 | 1/231 | 271 | 1/267 | 12.2 |
| Hy-MT2 7B | A | 44.21 | 230/231 | 202/231 | 0/199 | 180 | 0/44 | 0.0 |
| Hy-MT2 7B | C | 33.36 | 189/231 | 165/231 | 59/231 | 160 | 0/292 | 0.0 |
| Hy-MT2 7B | D | 40.87 | 230/231 | 202/231 | 0/231 | 181 | 0/233 | 0.0 |


#### Reading the desktop scores

Coverage accounts for much of the 1.8B corpus gap. A accepted 224 lines,
compared with 194 for C and 199 for D. Failed lines count as zero in
chrF2. The grammar reduced C's ten first-reply code errors to one, while
the number of accepted lines increased by five. An exploratory 1.8B
run of B before the scope change scored 33.14 chrF2, close to C's 33.69.
That comparison gives little support to history as the main source of
the gap.

On 7B, D eliminated C's 59 first-reply code errors and matched A's
corpus acceptance, completeness and speed. A led by 3.34 chrF2 at that
same acceptance level. C and D were faster on the synthetic set. Those
strings have no human references, so they could verify formatting and
throughput but could not resolve the quality difference.

#### Laptop GPU, RTX 3070 Mobile

Synthetic set

| Model | Strategy | chrF2 | Accepted | Complete | First-reply code errors | Lines/min | Runaways | Runaway seconds |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Hy-MT2 1.8B | A | — | 811/816 | 730/816 | 7/696 | 449 | 0/170 | 0.0 |
| Hy-MT2 7B | A | — | 815/816 | 719/816 | 3/792 | 156 | 1/157 | 62.6 |

Human-reference corpus

| Model | Strategy | chrF2 | Accepted | Complete | First-reply code errors | Lines/min | Runaways | Runaway seconds |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Hy-MT2 1.8B | A | 37.18 | 227/231 | 193/231 | 2/175 | 130 | 1/75 | 21.5 |
| Hy-MT2 7B | A | 43.46 | 230/231 | 203/231 | 2/191 | 40 | 2/47 | 123.6 |


Under A, 7B gained 6.28 corpus chrF2 over 1.8B and accepted three more
lines. Its corpus throughput was about one third of 1.8B's. Two long
generations accounted for 123.6 seconds of the 7B corpus run. Those
references cover several directions and supply no Japanese-to-English
quality score.

### Japanese to English on the laptop

Strategy A used the Japanese-to-English subset of the synthetic set.
All four model runs completed on the RTX 3070 Mobile. The synthetic
cases have no human references.

| Model | Accepted | Complete | First-reply code errors | Lines/min | Runaways | Runaway seconds |
|---|---:|---:|---:|---:|---:|---:|
| Hy-MT2 1.8B | 34/34 | 34/34 | 0/26 | 704.6 | 0/6 | 0.0 |
| Hy-MT2 7B | 34/34 | 34/34 | 0/34 | 269.2 | 0/5 | 0.0 |
| Index-Translate 2B | 34/34 | 34/34 | 0/24 | 391.5 | 0/9 | 0.0 |
| Index-Translate 9B | 34/34 | 34/34 | 0/34 | 219.7 | 0/5 | 0.0 |

A second run timed the same 40 distinct fields from a Japanese MZ
sample. The sample covers 27 dialogue lines, eight menu terms and five
item fields. The read-only scan counted 3,450 unique translatable lines.
The estimates divide that count by the measured sample throughput.
They exclude model startup, scanning and injection. The side-by-side
answers stayed local.

| Model | Accepted on sample | Complete on sample | Sample lines/min | Estimated minutes for 3,450 unique lines |
|---|---:|---:|---:|---:|
| Hy-MT2 1.8B | 40/40 | 40/40 | 783.1 | 4.4 |
| Hy-MT2 7B | 40/40 | 40/40 | 293.0 | 11.8 |
| Index-Translate 2B | 40/40 | 40/40 | 714.6 | 4.8 |
| Index-Translate 9B | 40/40 | 40/40 | 249.2 | 13.8 |

### MVP decision and follow-up

Keep strategy A for the MVP. It led on human-reference corpus quality for
both Hy-MT2 models on the desktop. For Japanese to English on the laptop,
all four models passed the checks on these samples. Hy-MT2 1.8B and
Index-Translate 2B gave the shortest estimates. A private sheet holds
the actual text for a quality decision. The larger corpus
runaways show why those estimates describe this sample.

After the MVP, start with 7B under D. Compare batch and one-line requests
under the same prompt and recovery rules, then change the native prompt,
tag representation and retry path one at a time. Test scene history
independently. Keep matching source selections and report first replies
alongside final outcomes so differences in recovery remain visible.
