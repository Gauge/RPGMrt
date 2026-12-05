# Records, November 2026

Dated measurements, experiments and checks behind the current documents. They
are kept as evidence. Nothing here describes how RPGMrt works today.

## Visual C++ runtime licence

**Licence (checked 2026-11-26).** Microsoft's [Visual Studio 2022 redistribution list](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution)
lets a licensee "copy and distribute with your program any of the files
within the following folder and its subfolders", naming the Visual C++
redistributable folder (`[VisualStudioFolder]\VC\redist`), and adds "You may
not modify these files"; it excludes `VC\Redist\MSVC\[version]\debug_nonredist`.
[Deployment in Visual C++](https://learn.microsoft.com/en-us/cpp/windows/deployment-in-visual-cpp)
names local deployment, copying the libraries into the application folder,
as one of the three supported ways to deploy them, and
[Redistributing Visual C++ files](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files)
says the DLLs can be installed "in the application local folder". Both pages
recommend central deployment (the Redistributable) instead "for servicing
reasons": Windows Update can't patch app-local copies, so RPGMrt updates them
by moving its pin. RPGMrt copies the files unmodified, from Microsoft's own
server, into its llama.cpp folder only. Not verified: the "Distributable Code"
section of the Visual Studio licence terms itself
(`visualstudio.microsoft.com/license-terms/`), which the redistribution list
makes the governing terms. That page renders its text with JavaScript and
could not be read from the build machine, so its conditions on distributors
(for example adding significant functionality and passing on protective
terms) were not checked against RPGMrt's licence.

## Self Host design notes

Edge cases the design had to cover:

- The game runs on the same machine while translating. Available memory
  reflects its resource use, even if it was opened outside RPGMrt.
- Laptops have two GPUs (integrated and discrete), aggressive power saving, and
  slow throttled CPUs.
- Missing or old GPU drivers: Vulkan is unavailable, so use the CPU fallback.
- Windows: antivirus quarantining or blocking `llama-server.exe`, and the
  firewall prompt (avoided by binding to localhost only).
- Port in use, or a server left running by a previous crashed session.
- No internet, or behind a proxy: the picker states which models are already
  downloaded and works with those.
- A language pair outside the tested set is allowed, with a warning that it is
  unsupported.

Open point: the cadence for updating the pinned llama.cpp release.

## Translation harness experiment

Written 2026-11-21. The aim was to set the prompting method of the time aside
and find the simplest task a model can be given that still produces accurate
translations at reasonable speed. The outcome was to keep batched JSON
(strategy A); current behaviour is in [Translation harness](harness.md).

### Why the current method is hard for small models

Today one request asks the model to do several hard things at once:
- read about ten rules;
- translate up to 40 unrelated lines;
- tell context lines from lines to translate;
- keep numbered `§N§` markers;
- escape backslashes inside JSON;
- return exactly N items in order.

Each is a place a 1–9 B model slips, and the recovery ladder in `llm.rs` exists
to clean up after it. The goal is to stop asking for most of that.

### Ideas, each removing one burden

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

### Proposed shape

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

### The experiment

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

### Results

#### Method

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

#### Correctness checks on 2026-11-21

| Check | Result |
|---|---|
| Tag round trips | All 442 embedded synthetic rows and the sources and references for 2,660 aligned rows in eight local corpora restored byte for byte. |
| Tagged GBNF on b12627 | D and D+ both produced code-intact first replies for two synthetic tagged lines on SmolLM2-135M. Both runs reported server prompt processing and cache reuse. This check verified request compatibility and code integrity. |
| HTTP and validation checks | Scripted tests covered A recovery token counts, chat history and grammar, UI grouping, Heavy edits, retained-name conflicts, code-only replies, and loop-guard truncation and retry. |
| Parallel slot policy | Unit tests verified the VRAM reserve, RAM reserve, model evidence and returning to one slot on rising latency. |

#### Focused GPU comparison on 2026-11-22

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

##### Desktop GPU, RTX 5080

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


##### Reading the desktop scores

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

##### Laptop GPU, RTX 3070 Mobile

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

#### Japanese to English on the laptop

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

#### MVP decision and follow-up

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

## Improve study

The decision it led to is in [Improve](improve.md#decision-after-measurement-2026-11-22).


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


### The finishing step in 1.0.0

1.0.0 retried those lines at the end of Translate with a separate Improve
model. On the desktop RTX 5080, Index-Translate 2B left 5 of 246 lines, and
the finishing step stopped the 2B server and finished all 5 with
Index-Translate 9B in one batch: 2.0 s of generation plus 22 s to load and
verify the 9B file. Switching to the 9B and pressing **Translate** does the
same work now, by the user's choice, without a swap on every run.

## Explorer sweep for 1.0

The 0.11.3 build classified 71 sample-library releases at seed 1 with a
ten-minute budget per game and marker mode. Each mode launched 31 releases.
The other 40 had an unsupported engine or executable. The marker modes ran
in parallel at two jobs each on the desktop AMD iGPU through the Radeon ICD.
The harness isolated game networking, mounts and PIDs and ran at nice 19.

| Marker mode | Completed | Budget reached | Authored map blocked | Engine failure or explorer timeout | Maps entered / swept | Marked | Source gaps | Coverage | Overflow per 100 marked |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Regular | 6 | 11 | 7 | 7 | 599 / 447 | 8,002 | 6 | 99.93% | 2.82 |
| Expansion | 6 | 13 | 7 | 5 | 614 / 467 | 8,048 | 6 | 99.93% | 4.34 |

| Overflow category per 100 marked | Regular | Expansion |
| --- | ---: | ---: |
| Width at font floor | 2.65 | 4.06 |
| Width | 0.04 | 0.04 |
| Line capacity | 0.06 | 0.04 |
| Vertical edge | 0.06 | 0.17 |
| Right edge | 0.07 | 0.06 |

Coverage pools marked and source-gap strings observed in each mode. Across
the 31 releases each mode launched, at least one reach measure
fell in nine regular and 15 expansion runs. Normalized overflow fell in
13 regular and eight expansion runs. In each mode, one of those lower
rates occurred alongside reduced reach. Against the previous measurement, reach fell in
at least one measure for 30 of 31 regular runs and both comparable
expansion runs. That earlier feed counted repeated paints differently.
The anonymized per-game report under `target/explorer-1.0/` pairs coverage,
source gaps, category rates, and reach with the historical measurements.

Guarded replays used untreated copies of the eight releases that failed
or timed out in either marker mode. Three reproduced the same terminal
status in both modes (Sample Titles H, K and BH). Across the other
regular failures, the untreated run completed once and reached its time
budget three times. For the other two expansion failures, the untreated
run reached its time budget once and reached an authored-map block once.
The per-game report includes the shared diagnostic categories. The trial
homes were removed and the explorer sessions had closed by the end.

| Marker pair | Releases per mode | Regular coverage | Regular gaps | Regular overflow / 100 marked | Expansion coverage | Expansion gaps | Expansion overflow / 100 marked |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| English → Spanish | 18 | 99.98% | 1 | 4.36 | 99.97% | 1 | 6.50 |
| French → English | 2 | 100.00% | 0 | 6.06 | 100.00% | 0 | 21.05 |
| German → English | 1 | 99.06% | 5 | 0.19 | 99.06% | 5 | 0.19 |
| Japanese → English | 2 | 100.00% | 0 | 0.00 | 100.00% | 0 | 0.42 |
| Korean → English | 2 | 100.00% | 0 | 7.87 | 100.00% | 0 | 13.40 |
| Portuguese → English | 1 | 100.00% | 0 | 5.66 | 100.00% | 0 | 5.66 |
| Russian → English | 1 | 100.00% | 0 | 0.00 | 100.00% | 0 | 0.00 |
| Spanish → English | 3 | 100.00% | 0 | 0.27 | 100.00% | 0 | 0.39 |
| Traditional Chinese → English | 1 | 100.00% | 0 | 5.99 | 100.00% | 0 | 8.98 |

## Language identifier comparison

The 2026-11-21 comparison used 15 synthetic samples covering all 13 tested
language variants, including short instructions and one longer English
sentence. Both detectors were limited to the 12 candidate models for that
set. Both assign the same language model to Simplified and Traditional Chinese.

| Detector | License | Result on the synthetic samples | Stripped release probe growth |
| --- | --- | --- | --- |
| Whatlang 0.18.0 | MIT | 13 correct top guesses. Only 7 met its built-in reliability threshold and both French and Portuguese examples were misidentified as Spanish. | 296,856 bytes |
| Lingua 1.8.0 | Apache-2.0 | 13 correct and 2 abstentions at a 0.15 relative distance. The abstentions were French and Portuguese. Lingua made a clear call on the English, Spanish and Indonesian commands. | 42,109,448 bytes |

The file sizes compare stripped Linux release builds of the same probe using
LTO. Lingua's short-string confidence behavior justified shipping the larger
models. Both detectors build with Cargo alone. The final dependencies also
include the Apache-2.0 ferrous-opencc dictionaries for variant checks and
MIT OR Apache-2.0 unicode-script for Unicode Script properties.

In the same Linux release build, the stripped RPGMrt executable grew from
11,256,032 bytes to 54,147,304 bytes, an increase of 42,891,272 bytes including
the Unicode and Chinese variant checks.

## Label length limit

The limit is measured, on text whose kind is known: the database labels
above and the database and event text that isn't a label, counting only
one-line strings without sentence punctuation, which are the ones the limit
decides. The study reads only lengths and kinds, never the text
(`label_threshold_study` in `crates/core/src/engine/mvmz/loadtime_plugins.rs`):

Widths are in columns. The candidates are the one-line strings without
sentence punctuation. "Prose" is the database's descriptions, profiles and
messages together with event text (dialogue lines, choices, scrolling
text).

| Set | Games | Database labels (candidates) | Labels p50 / p90 / p99 | Width keeping 99% of labels | Labels above 32 | Prose at or under 32 |
|---|---|---|---|---|---|---|
| Both samples | 2 | 186 | 6 / 10 / 14 | 16 | 0% | 76.6% |
| Library, full-width scripts | 32 | 16,158 | 12 / 21 / 30 | 30 | 0.6% | 83.2% |
| Library, other scripts | 32 | 4,357 | 13 / 26 / 36 | 36 | 3.5% | 85.3% |
| Library, all | 32 | 20,515 | 12 / 22 / 33 | 33 | 1.2% | 83.5% |

Once a string is one line with no sentence punctuation, its length hardly
separates labels from prose: at the best width (23 for the library) the two
error rates still add up to about 80%. So the limit is set from the label
side. The cost of a label translated in memory is the game's own logic
breaking. The cost of prose kept original is only that it's swapped when
drawn. 32 columns keeps 99.4% of the library's full-width labels, and all
of the samples', original in memory.

With that limit, 2,036 of the library's 3,411 translatable plugin parameters
and 1,763 of its 6,340 plugin text-file strings would be labels. The samples
have 4 translatable plugin parameters (all labels) and no plugin text files
the injector writes.

## Draw hook cost

The draw hooks' cost was measured in the game on both samples on the
laptop: a window repainted every frame with 24 database names through
`drawText`, 24 descriptions with an actor name through `drawTextEx`, a
`PIXI.Text` label and 24 direct `fillText` calls (169 swaps a frame). The
hooks took 0.66 ms a frame on average (p95 0.77 ms, worst 1.45 ms), within
a repaint of 12–13 ms. Menus redraw on change, not every frame, so a real
scene costs far less.
