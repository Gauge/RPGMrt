# Managed local models

The managed path runs on Linux x64 and Windows x64 with the embedded model
catalogue and a pinned llama.cpp build. Windows is not yet verified on real
hardware.

The first sections are for users. From [Goal](#goal) on, this page holds the
design behind the catalogue, for maintainers. The catalogue models were
tuned and checked on real Japanese → English lines.

## Use a managed model

In first-run setup, **Download a model for this PC** selects the recommended
model and starts the download after any required licence confirmation. In
**Translator → Self Host**, choose the source and target languages,
download the model marked *best for this pair* and click **Use**. A selected
model that needs a download also gets a download button next to the Translate
help on the game page. You can cancel a download and resume it from its row.
Verified models live in `models/` under the RPGMrt data directory.
For which model suits which hardware, see
[Getting started](getting-started.md#3-pick-a-model-for-your-hardware).

The filter starts from the library's most common known source and the
configured target. If the library has no known sources, it uses the explicitly
configured source or waits for a selection. The table shows the pair rating,
chrF2 and this PC's translation speed. Hover over the rating for acceptance,
completeness and code integrity. The **Translation device** selector is also
available under **Settings → Translation hardware**. A CPU fit is marked when the model needs to fall back
to system memory. A model that fits neither is blocked in the picker and
the download manager.

Select a game, press **Translate**, and use **Play** when injection
finishes. The first managed run prepares the pinned runtime and starts it
on a loopback port. Auto source detection runs locally first. If it cannot
identify the language confidently, choose the source when using a
translation-only model such as Hy-MT3 or Index-Translate. The GUI keeps
the server for the next run and stops it when the
translator or GPU setting changes, or when the app exits. **In use** and the
status bar show the active translator and the last run’s speed.

On a terminal:

```sh
rpgmrt models --pair ja:en
rpgmrt models test index-translate-9b --pair ja:en
rpgmrt models download index-translate-9b
rpgmrt models use index-translate-9b
rpgmrt translate "/path/to/game"
```

The CLI stops its managed server at the end of the run. It shares the
[translator setting](configuration.md) with the GUI. Existing endpoint
settings stay active until you select a managed model. **Local** checks six
standard loopback ports.
**External** tests and saves a single OpenAI-compatible connection using the
existing API key storage. The [connection guide](model-selection.md) explains
pair-specific tests on Local and External connections.

## One model for everything

The model under **In use** does everything: **Translate**, its retries of
lines that failed, [Auto fix](live-translation.md#auto-fix), and the
editor's Improve and its judge (owner, 2026-11-27). There is no separate
Improve model. 1.0.0 had one, and swapping between the two on an 8 GB laptop
cost about 20 seconds per swap; a leftover `improve_model` key in
`config.json` is ignored.

- **Lines Translate couldn't do** are asked again in the same run, and again
  on every later **Translate**, with the selected model. When some are still
  left, the run ends with *"N lines are still untranslated. Switch to a larger
  model and press Translate to retry them."*
- **Switching** is allowed at any time, even while Translate runs: the batch
  in flight finishes, the old Self Host server stops, and the new model
  carries on with the remaining lines. See
  [Switching models](live-translation.md#switching-models).
- **Judging:** the editor's Improve (and `rpgmrt improve`) lets the selected
  model judge its own candidates when it can return a checked verdict. A
  translation-only model, or a connection without JSON schema support,
  leaves its suggestions **Not checked by a judge**.

A slow choice is slow: on a PC without a GPU, a 9B model translates only a
few lines a minute, so check the speed shown before choosing a large model.

On a terminal, `rpgmrt models use <ID>` selects the model; `rpgmrt models
improve` only explains that there is no separate Improve model any more.

## Bring your own model

RPGMrt never downloads anything outside its catalogue, but **Self Host** also
runs a GGUF file you already have. Under the catalogue table, **Your models**
takes the path to a `.gguf` file: type or paste it and press **Add GGUF file**.
On a terminal:

```sh
rpgmrt models inspect ~/Models/my-model.Q4_K_M.gguf   # read it, don't load it
rpgmrt models add ~/Models/my-model.Q4_K_M.gguf
rpgmrt models test user-0123456789abcdef --pair ja:en
rpgmrt models use user-0123456789abcdef
rpgmrt models remove user-0123456789abcdef            # the file stays on disk
```

### What happens when you add a file

1. RPGMrt reads the GGUF header: architecture, name, parameter count, tokenizer,
   chat template, and the template's thinking switch (`enable_thinking` or
   reasoning tags), if it has one. Files that aren't GGUF, or whose context is
   under 4,096 tokens, are refused.
2. It computes the file's SHA-256 and recognises it against the catalogue
   embedded in this release. Nothing is looked up online.
3. It checks the file fits this PC (the same memory rules as catalogue models),
   then starts the managed llama.cpp server with it on the selected device.
   The server must answer its health check within 90 seconds, and is then
   stopped. If the GPU can't load it, RPGMrt tries the CPU once and says so.
4. It remembers the file's path, size, hash and what it read in
   `<app dir>/user-models.json` (version 1). The file is never copied, moved
   or changed. If it later changes or disappears, RPGMrt refuses to run it and
   asks you to add it again.

### What the labels mean

| Label | When | Settings used |
|---|---|---|
| **RPGMrt-tested** | The file is byte-identical (same SHA-256) to a catalogue model. | That model's exact tested settings, prompt profile, ratings and speed reference. |
| **based on &lt;model&gt;, this file not tested** | The GGUF metadata matches a catalogue model: same architecture, same tokenizer (type, size and a hash of every token), parameter count within 5%, and its name. Usually another quantization or upload of that model. | That model's prompt profile and settings. Memory needs are sized from this file's own size. No ratings or speed estimate: they were measured on a different file. |
| **not tested by RPGMrt** | Anything else, including fine-tunes and base models of catalogue models. | The generic profile below. |

A "based on" or "not tested" model has not been measured by RPGMrt. It may
translate well, or it may miss lines, break control codes or answer in the
wrong language. RPGMrt's checks still apply to every line it saves, so a bad
model costs time and leaves lines untranslated rather than breaking a game,
but you should test it before relying on it.

The **generic profile** uses cautious settings for a model RPGMrt has not
measured: answers as a JSON array of strings, which keeps line breaks; no neighbouring
lines inside the request (the glossary and character names go in their own
block); the same short English instructions the small catalogue models use;
numbered `§N§` markers for control codes; thinking switched off through
whichever switch the chat template has; 8 lines per request with the usual
output caps and retries; and one request at a time. It is only used to
translate: source-language detection stays with RPGMrt's own language
identifier.

### Choosing and testing a model

- **Prefer a catalogue model** when one is rated Good for your pair: those are
  measured on real game lines.
- **Pick a model trained for translation or a strong instruction-tuned
  model** with an official GGUF. Very small general models (around 2B) often
  answer in the wrong language or drop lines.
- **Mind the size.** The file needs about its own size plus 2 GB of free GPU
  memory to run on the GPU; otherwise it runs on the CPU, much more slowly.
  Q4_K_M is usually the best balance; smaller quantizations lose accuracy.
- **Test it on your language pair** before translating a game: in the row's
  **⋯** menu, **Test on &lt;pair&gt;**, or `rpgmrt models test <id> --pair
  SOURCE:TARGET`. It translates RPGMrt's built-in test lines and reports the
  same rating, completeness, code integrity and speed the catalogue table
  shows. Treat **Poor** as a reason to choose another model.
- llama.cpp in this release is pinned (see below); a model architecture newer
  than that build fails the load check with llama.cpp's own message.

**Local** (Ollama, LM Studio and other servers on this PC) and **External**
connections are unchanged; see the [connection guide](model-selection.md).

## Goal

A user with no AI setup at all can install RPGMrt, pick a model from a short
list and translate a game. The app does the rest: it downloads the model and
the server, runs it, and stops it again.

- **No models in the app download.** Models come from a **fixed catalogue** we
  hand-pick. The app downloads and manages them itself.
- The catalogue includes CPU-capable models and options for machines with a
  capable GPU. Admission follows the category wins below.
- **The GPU is detected and used by default.** Automatic prefers a discrete
  card with the most usable VRAM and favors CUDA when a card supports both
  backends. Select **CPU only** to use system memory.
- **Each model gets its own prompt profile.** Prompting is tuned per model.
  One prompt for every model leaves performance on the table, and very small
  models are the most sensitive to it.
- **The server is llama.cpp** (`llama-server`), run as a managed helper
  process. We do not write an inference engine.

## Translation hardware

Settings and Self Host show each supported GPU by name, dedicated memory, and
shared system memory for integrated graphics. PCI addresses distinguish
identical models. The app matches CUDA and Vulkan entries for the same board
and filters software rasterizers from the hardware list.

**Automatic (recommended)** is the default. A manual choice saves the GPU's
PCI and driver identity. The app looks it up again after a restart, so changes
to device numbering do not change the chosen GPU. If the GPU or its compute
backend is unavailable, RPGMrt uses Automatic for that run and records the
fallback in Activity. Older CPU-only settings continue to work.

The selected device drives model fit, slot sizing, and speed estimates. Small
GPUs stay selectable. If no model fits, the selector warns and models that fit
in system memory run on the CPU. During a managed translation the status bar,
Self Host, and Activity show the device and backend actually used.

Use `rpgmrt hardware` to find the ID. For a single managed run, pass
`--gpu <id|auto|cpu>` to `rpgmrt translate` or `rpgmrt models test`.
These overrides leave the saved choice in place. See [Platforms](platforms.md#game-display-gpu)
for the separate game GPU setting.

Splitting one model across multiple GPUs is a follow-up.

## Catalogue

The catalogue is data embedded in the binary. Each release pins one set of
models and one llama.cpp build. The app never fetches a catalogue from the
network, so the set a release was tested with is exactly what its users get.

Add entries to [`catalogue/models.json`](../catalogue/models.json) under
`models`. Keep the top-level `version` at 1 while the schema is compatible.
Use the synthetic fixture as a field reference. Its `fixture: true` flag keeps
it out of the picker and prevents managed downloads. Omit that flag for a
release model.

| Fields | What to record |
|---|---|
| `id`, `display_name`, `tier` | A unique lowercase hyphenated ID, a picker label and `any-device` or `high`. |
| `download` | The GGUF filename, HTTPS URL containing the immutable commit revision as a path segment, the same revision in `revision`, exact `bytes` and lowercase `sha256`. |
| `licence` | The licence `id` and a one-line `reason` it permits RPGMrt to download and run this quantization. Optional `terms` (one line: conditions such as registration or revenue limits) and `url` (HTTPS). A licence with `terms` must be accepted before its first download: the app asks in a confirmation (from the Translator page, the game page or first-run setup), and `rpgmrt models download` asks on the terminal or takes `--accept-licence`. The acceptance (licence, terms, link and date) is kept in the settings under `accepted_licences`, and RPGMrt asks again only when the terms or link change. The check sits where every model fetch passes (also a missing file that Translate, Improve, Auto fix or Test would fetch): an unaccepted licence stops the fetch with a pointer to the Translator page or `rpgmrt models download <id>`. |
| `minimum_ram_bytes`, `minimum_vram_bytes`, `recommended_vram_bytes` | Measured memory requirements in bytes. Use zero minimum VRAM for CPU-capable `any-device` models and a positive minimum for `high`. Recommended VRAM must meet or exceed the minimum. |
| `context_length`, `prompt_profile` | Model context length in tokens and the ID of its embedded prompt profile. |
| `benchmarks` | Historical measurements with canonical `source` and `target` keys, `format_pass_rate`, `chrf`, `seconds_per_string` and `host`. |
| `replaced_by` | Optional: the catalogue ID that replaced this model. A replaced model is no longer downloaded and is listed only where its download is already complete, so a user who has it keeps using it; a fetch names the replacement instead. It cannot be a recommendation. |
| `speed` | An optional RTX 5080 reference with `gpu_lines_per_minute`, `gpu_slots`, `model_bytes`, `one_slot_vram_mib`, `vram_mib_per_slot` (extra per slot), and optional `gpu_one_slot_lines_per_minute`. Optional `cpu` holds `lines_per_minute`, `threads`, and `memory_channels` for the CPU run. |

Measure `one_slot_vram_mib` from device allocations. A GGUF can include
weights that stay in host memory, so its on-disk size can exceed the GPU
footprint. `model_bytes` still matches the download pin exactly.
| `pair_evidence` | One row per directed pair with canonical `source` and `target` keys, `host`, `synthetic` measurements and optional `human` measurements. Each measurement contains attempted, accepted, complete and reference-complete line counts, first-reply code checks and failures, chrF2 and lines per minute including recovery. |

The picker and runtime use total detected memory to choose placement. A GPU
can run a high-tier model at its minimum VRAM, or an any-device model at its
recommended VRAM. A GPU fit with limited headroom gets a warning. With
insufficient or unverified VRAM, or when GPU use is off, the runtime falls
back to CPU. Reported system RAM below the model minimum rules out CPU use.
If RAM detection fails, the app reports that it could not verify the fit.

A release model needs benchmark evidence over the tested language set and has
to keep placeholders intact under constrained output. A pair-specific model
(its prompt profile lists `directions`) needs evidence only for those pairs.
For another pair the model lists stay complete: such a model is shown last and
greyed out, with "Translates only Japanese → English", and its Download, Use
and Test actions are disabled (its details and licence stay readable). The
Translator page and the game page warn when the model in use does not
translate the current pair; Translate, Improve and `rpgmrt models test` refuse
such a pair before the model is loaded, naming the pairs it does. The check
before Translate uses the model's own direction, with two invented lines per
language from the synthetic test set (a dialogue line and one with two
colour codes), so a Japanese → English model is checked in Japanese.

### Native request shapes (dedicated translation models)

A dedicated translation model translates RPGMrt's instructions as if they were
game text. Its prompt profile can carry a `request` block instead, and Translate
then sends only the line as the user message (no system prompt) and the model's
options as `chat_template_kwargs`; the GGUF's own chat template builds the prompt.

| `request` field | Meaning |
|---|---|
| `model_card` | Where the shape is documented (HTTPS). |
| `input` | `text`: one line per request (`batch_strings: 1`, `output_constraint: none`), the reply is the translation as plain text. `json-array`: the user message is the JSON array of lines and the reply an array (needs an array constraint). |
| `template_kwargs` | Options sent with every request; `{src}` and `{tgt}` become the model's language codes. |
| `language_codes` | The model's code per canonical language key. |
| `context_kwarg` | Optional: the option that receives neighbouring lines (`adjacent_chars_per_string` caps them). |
| `glossary_kwarg` | Optional: the option that receives the line's terms as `[{"source", "target"}]`. |
| `user_template` | Optional: the user message the model card asks for, around the line (`{text}` once; `{src}` and `{tgt}` become the language codes, here full English names). With it, `template_kwargs` can be empty: nothing then needs `chat_template_kwargs`, so the profile works on any chat endpoint without the native-template probe, and the GGUF's own template renders the turn. |
| `marker_retry_template` | Optional: the card's frame for a re-ask of a line carrying `§N§` markers after its first answer failed (Hy-MT3's "delimiters" prompt). The first request keeps `user_template`. Needs `user_template`. |

The `§N§` markers, the single-line recovery ladder and every program check stay
the same; the ladder's re-asks use the same native shape. Record the data and
licence check in the same change. Run `cargo test runtime::catalogue` to
validate the embedded files, profile references, pins and tiers.

## Catalogue policy: general models first, rated per language pair

`catalogue/recommendations.json` maps language pairs and GPU tiers to model
IDs. For Japanese → English, PLaMo 3 Translate 0.8B is the recommendation
for the CPU, integrated graphics or GPUs below 3.5 GiB. PLaMo 3 Translate
2B is recommended from 3.5 through 8 GiB, including 8 GB cards that report
slightly less. For GPUs above 8 GiB the pick is Index-Translate 9B.
Recommendations fall back through the smaller tiers if a model cannot fit.

For other pairs and before a pair is known, the wildcard row keeps
Index-Translate 9B for GPUs that have more than 6 GiB of dedicated memory
and can fit it, and Index-Translate 2B otherwise. A GPU the probe cannot
classify counts as discrete. The recommendation only affects what the app
suggests. Your selected model stays in use until you change it.

- **Category winners are included** (2026-11-23; replaces the
  earlier "at most about 3 + 3" cap). Any model that wins a category, after it
  has been fully optimised (prompt profile, quantisation, batch size, parallel
  slots, output cap), joins the catalogue. Categories: a language pair, a
  hardware tier (CPU only, 8 GB GPU, 16 GB GPU), or the fastest model that meets
  the measured "good enough" bar. A model that wins no category is not added, and
  an incumbent that no longer wins any category is retired.
- **Every setting is tuned, per model**. "Fully optimised"
  means each catalogue model's profile comes from a recorded tuning sweep
  over all the settings we control, not inherited defaults: sampling
  (temperature, including greedy; top-p, top-k, min-p; repetition, presence
  and DRY penalties), prompt shape (native prompt vs batched JSON, system
  prompt wording, few-shot examples, glossary and context size), output
  constraint (JSON array schema or not), batch size and characters,
  the output cap, and server settings (context per slot, slots, batch and
  micro-batch, flash attention, KV cache type, CPU threads). The objective is
  accuracy first (graded meaning, chrF, failures, codes), then speed. The
  sweep and its results are recorded with the profile.
- **Sorted for the user.** The Self Host list and `rpgmrt models --pair` put
  runnable models first, then sort by Good, OK, Poor and unrated. Within a
  rating the list sorts by the pair's chrF2 (human references when available)
  and then this PC's speed. The badge goes to the first runnable rated model.
  An incompatible model keeps its red **!** and fit explanation at the bottom.
- **Rated per pair.** Every entry carries benchmark evidence per tested
  language pair, and the Translator page shows each model's strength *for the
  pair the user selects* (Good / OK / Poor), with weak pairs flagged by the
  yellow **!** and the reason.
- **Coverage goal.** Every tested language pair (CONTRIBUTING B5) must have at
  least one catalogue model rated **Good** for it. While a pair has none, the
  model search continues: download and benchmark more candidates until the gap
  closes.
- **Specialist admission rule.** A model that is strong only on some pairs is
  admitted only if every general model is weak on a pair that matters *and* the
  specialist clearly beats them on the benchmark. It then appears as an ordinary
  row with a "Best for <pair>" badge, never as a new category.
- **Recommendation follows the user.** The recommendation uses the selected
  pair and translation device. The source defaults to the most common known
  source language in the library and the target defaults to the configured
  target language.
- **Later, optional:** an "Auto (best per language pair)" translator that routes
  each pair to its best model, built on the same per-pair data. Not planned
  until the catalogue proves it is needed.

### Speed on this PC

The table and CLI show one lines-per-minute value per model, such as
`380/min` measured or `~380/min` estimated. In the table, hover over the
speed meter to see how the value was obtained. Actual speed varies with line
length, retries and other programs competing for resources.

- **GPU estimate.** Scale the RTX 5080 rate by nominal memory bandwidth. A
  small adapter table covers common GPUs. For unnamed or unlisted adapters,
  use a VRAM-class approximation. Prefer the catalogue's optimized timing.
  Older entries use the earlier capped timings where available, then the pair's
  synthetic timing.
- **Fit and slots.** Subtract the one-slot footprint from free VRAM and apply
  the same reserve, RAM check and tested slot counts as the server. Allow about
  1 GiB of desktop usage when the driver cannot report free VRAM. A measured
  single-slot rate determines how throughput scales between slot counts when
  available. A paired slot measurement provides that factor for Index-Translate 9B. Leave less than
  the reserve and the estimate drops for memory contention. Insufficient free
  VRAM for one slot incurs a large penalty and a warning. If total VRAM is
  below the model requirement, the estimate follows the runtime's CPU fallback.
- **CPU estimate.** Start from the catalogue's measured CPU rate and thread
  count, scaling for usable cores and the processor class's approximate
  memory channels. Older entries use the earlier CPU timings for Hy-MT2 1.8B and
  Index-Translate 2B. Where CPU measurements are missing, use a rough
  memory-bandwidth ratio against the GPU timing.
- **After Translate.** A completed managed run with accepted lines updates
  `<app dir>/model-speeds.json` (version 1). The rate uses the Activity
  summary's processed-line count and excludes scan, connection, preflight,
  and injection. Cancelled and explicitly limited runs are skipped. Each
  update gives a new run 25% weight and limits its input to half to twice
  the previous rate. The rolling rate replaces the estimate for that
  model, backend and physical GPU or CPU model.
- **Calibrating other estimates.** Use runs with at least 50 accepted lines
  and 10 seconds of translation. Exclude CPU runs with fewer available
  threads than at hardware detection or less than half their expected
  throughput, which are signs of throttling. Divide the run's rate by the
  uncorrected estimate for its model, pair and backend under normal memory conditions
  (total RAM and total VRAM minus the desktop reserve). Clamp the ratio to
  0.5–2.0. Average ratios on the same GPU and backend, or the same CPU model,
  then multiply the remaining estimates by that
  average. Each accepted line adds weight, up to 2,000 per model, and that
  weight halves every 30 days. Older speed records without sample weights
  still supply their model's measured value when the device is identifiable.
  Older GPU records keyed by name still count when exactly one detected GPU
  has that name and the backend matches. The next completed run for that
  model upgrades the existing row with the GPU ID. Name-only records stay
  unused when multiple GPUs share the name. A calibration record stores the
  ratio, weight and update time alongside the model ID, pin, backend,
  processor label, optional GPU ID and rolling rate.

### Language-pair ratings

Apply the three thresholds in a row to each dataset. The same thresholds
apply to every model and direction, including a synthetic test of a Local
or External model. If a human-reference sample exists, the pair takes the
lower of the two ratings.

| Rating | Minimum chrF2 | Minimum acceptance | Minimum completeness |
|---|---:|---:|---:|
| Good | 38 | 95% | 85% |
| OK | 25 | 85% | 70% |
| Poor | Below the OK threshold in any column | | |

Acceptance counts translated, kept and safe partial lines and divides by
all attempted lines. Completeness counts accepted lines the language
checker classifies as complete and divides by the number of complete
verdicts on the corresponding reference translations. Cap the result at
100%. When the reference count is zero or unavailable, divide by all
attempted lines. This compares aggregate counts on the same sample. It
lets the checker abstain on short labels or neutral text without making
those abstentions a requirement for Good. An explicitly retained,
source-script name does not count as source prose in either measurement.
The rating tooltip and CLI test report give the raw counts alongside the calibrated
percentage when the reference score differs from a perfect score.

chrF2 gives failed lines zero. Code integrity counts the first correctly
sized batch replies before single-line recovery. Both use the original
sample. Report code integrity and speed alongside the rating.

The model table and `rpgmrt models --pair SOURCE:TARGET` show one composite
quality score when the held-out benchmark produced one for that model and
pair. Within each hardware-fit group, scored models sort by score. Models
without a score follow by speed, which also breaks ties between equal scores.
A pair without any evidence is shown as unrated.

## Prompt profiles

Add profiles to [`catalogue/prompt-profiles.json`](../catalogue/prompt-profiles.json)
under `profiles`. Keep the top-level `version` at 1 while the schema is
compatible. Give each profile a unique hyphenated lowercase ID and reference
it from the model's `prompt_profile` field.

- Write the model's system prompt in `system_prompt` using `{src}` and `{tgt}`
  for the language names. Describe how the model must preserve numbered
  placeholders and preserve the order and pairing of formatting markers.
  The translation code supplies the JSON input and the per-batch instructions.
- Set `sampling` with `temperature`, `top_p`, `top_k`, `min_p` and
  `repeat_penalty`. Set `batch_strings` and `batch_chars` for the measured
  batch limits. A profile can also set `sampling.dry` to discourage repeated
  token sequences using a multiplier, allowed overlap length and lookback.
- Set `context_budget_tokens` to the server context size to use for the job,
  at most the model's `context_length`. This window holds the input and
  generation. Set `context_budget_chars` to cap supplementary context across
  each batch. Under `context`, cap the number of glossary entries, game names
  and accepted translations and the adjacent characters per string. Use zero
  to omit a block. For single-string recovery, the adjacency limit also
  applies and the completeness reminder is still sent when needed. Set
  `no_context_shift` when a measured profile needs llama-server to stop
  at the context limit.
- Set `translation_only` for models that must only receive translation requests.
  Set `endpoint_model_markers` for recognizable aliases of these models on
  user-provided endpoints.
- Enable `preserve_edge_codes` on a profile when the benchmark supports it.
  The app retains leading choice conditions and position codes, and timing
  codes at either edge. It restores their original bytes after translation
  and checks all decoded codes before saving.
- Enable `single_output_guard` only after measuring accepted output lengths
  for a non-reasoning profile. It caps a plain one-line recovery request at
  four times its source token count plus 64, with a minimum of 96. A reply
  that hits the cap is discarded and the model gets one retry with a higher
  repetition penalty.
- Set `batch_output_multiplier` only after the batched accuracy comparison
  qualifies a non-reasoning profile. See
  [how the harness sets the limit](harness.md#sizing-and-recovering-a-batch).
- Set `reasoning_used` to match how the profile runs. `reasoning_off: "none"`
  uses the model's default. Use `"template"` to send
  `chat_template_kwargs.enable_thinking: false`, or `"budget"` to send
  `thinking_budget_tokens: 0` for a template with reasoning tags. Verify the
  chosen switch with the model before recording evidence.
- Set `output_constraint` to `"exact-array"` or `"array"`. The pinned
  llama-server b12627 accepts native `json_schema` on a chat completion.
  RPGMrt sends a root array of strings. With `"exact-array"` its `minItems`
  and `maxItems` are the current batch length, including when recovery splits
  a batch; with `"array"` the length is free (1 to the batch length plus 2),
  so a model that slips by a line gives a wrong count, which recovery then
  handles, instead of padding or merging answers to fit. Index-Translate 2B
  uses `"array"`; keep `"exact-array"` unless a model measures better without
  the count. Numbered-line and plain-text
  recovery keep their own formats. Use `"none"` to measure unconstrained
  output in a benchmark. On HTTP 400 RPGMrt logs the demotion, retries the
  same prompt without the schema, and disables the constraint for the rest
  of the job. The usual code, chatter and language checks still run.
  [Pinned llama-server documentation](https://github.com/ggml-org/llama.cpp/blob/b12627/tools/server/README.md)

A profile supplies sampling, reasoning, and the default batch size. The
catalogue profiles were tuned and checked on real Japanese → English lines;
a profile change needs measured results on real lines.

## Hardware detection

Run `cargo run -- hardware` to see RAM, the CPU model and features, each GPU
and its detected VRAM, available GPU backends, and the selected device. Linux
reads `/proc` and `/sys` and queries the installed CUDA and Vulkan drivers
directly. The report marks unavailable values as unknown and excludes
software Vulkan devices from GPU selection.

CUDA takes precedence when the driver supports the pinned build. Otherwise
the app tries Vulkan, which requires a Vulkan 1.2 device with a compute queue.
Within a backend, the app prefers discrete GPUs and then more VRAM. With no
usable GPU, the report explains the CPU fallback. Set `"cpu_only": true` in
`config.json` to select the CPU explicitly. GPU jobs can request a specific layer count
when the model will only partly fit in VRAM.

## Downloads

- Each download uses a pinned HTTPS URL, byte count and SHA-256. The manager
  checks disk space for the remaining bytes before opening the connection
  and reports progress for each asset. Cancelled and interrupted transfers
  retain a `.part` file. Resume requests the missing bytes with HTTP Range
  and checks the returned range. If the server sends the full file, the
  manager starts that transfer from byte zero.
- The manager checks size and SHA-256 before publishing a download by atomic
  rename and verifies cached downloads when they are requested. It deletes
  a file that fails verification and returns an error.
- Models live under `<app dir>/models/` and release archives and installed
  builds under `<app dir>/runtime/`. Managed model removal is limited to the
  named model and its partial file inside the managed models directory.
- Downloads follow the pinned URLs. The release catalogue ships with the app.

HTTPS downloads and HTTPS endpoints work on x64 CPUs without AVX2. Rustls uses
ring, which detects CPU features at runtime and selects the available
implementation. To check compilation against baseline x86-64 on a Linux x64
build host, run `RUSTFLAGS="-C target-cpu=x86-64" cargo build --locked`.

### Pinned llama.cpp release

The managed runtime uses [llama.cpp b12627](https://github.com/ggml-org/llama.cpp/releases/tag/b12627).
[`src/runtime/release.rs`](../src/runtime/release.rs) records the exact asset
names, compressed byte counts and SHA-256 digests for Linux and Windows x64.

| Platform | CPU | Vulkan | CUDA |
|---|---|---|---|
| Linux x64 | Ubuntu x64 | Ubuntu Vulkan x64 | Ubuntu CUDA 12.8 x64 plus its CUDA runtime archive |
| Windows x64 (Phase 2) | Windows CPU x64 | Windows Vulkan x64 | Windows CUDA 12.4 x64 plus its CUDA runtime archive |

Linux extraction happens in a private staging directory. The installer
accepts the pinned archives' flat layout and verifies that shared-library
symlinks resolve to files within the build before it publishes the directory.

### Visual C++ runtime

Every pinned b12627 Windows ZIP (CPU, CUDA 12.4, Vulkan) imports
`VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` and `MSVCP140.dll` without bundling
them (`objdump -p` on the CPU and Vulkan ZIPs, 2026-11-26; all three were
checked). The Windows managed install therefore puts these three DLLs beside
`llama-server.exe` (app-local deployment), so Self Host does not depend on
the user having installed the Visual C++ Redistributable.

- **Source.** Microsoft's own redistributable payload,
  `Microsoft.VC.14.44.17.14.CRT.Redist.X64.base.vsix` (Visual C++ 14.44,
  Visual Studio 17.14), from the release channel manifest that the Visual
  Studio installer uses. The URL on `download.visualstudio.microsoft.com` is
  content-addressed by its SHA-256. `release.rs` pins the URL, byte count
  (3 224 191) and SHA-256 like the llama.cpp ZIPs, and also pins each DLL's
  own SHA-256. Only `VC/Redist/MSVC/14.44.35112/x64/Microsoft.VC143.CRT/` is
  read; `debug_nonredist` is never touched.
- **When.** The payload is downloaded and checked with the llama.cpp archives
  at managed-install time, which already downloads, and is cached under
  `<app dir>/runtime/` like them. There is no other network use (H1: a
  pinned download). An install made before this version, whose
  `install.json` lacks `vc_runtime_sha256`, is rebuilt from the cached
  archives on next use.
- **Fallback.** If Windows still can't load the runtime (the server exits
  with `STATUS_DLL_NOT_FOUND`), Self Host says so and points to the install
  guide's [Visual C++ runtime](install-guide.md#visual-c-runtime) section,
  and the system check's Visual C++ item reports it missing when an install
  lacks its copy and System32 lacks the DLLs.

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

## Server lifecycle

- The job owns a server handle. The supervisor starts `llama-server` on
  **127.0.0.1 at a randomly assigned port**, checks that the child owns the
  listener, and waits for a successful `/health` before returning the
  endpoint. It passes the model, context size, GPU layer count and server
  slot count explicitly. CUDA selection names the exposed device so a
  missing CUDA backend fails startup with a diagnostic. A run whose hardware
  placement selects the CPU reports it as such.
- The managed launcher caps the prompt cache at 256 MiB (`--cache-ram 256`).
  Translation uses independent scene batches. See [the harness](harness.md)
  for speaker metadata and [Characters and pronouns](characters.md) for the
  optional first-run model pass. With the pinned server's default
  8,192 MiB prompt cache, a November 2026 trial with a 0.8B model reached
  8,929 MiB peak RSS. Catalogue RAM thresholds use the 256 MiB setting.
- The supervisor restarts a crashed server up to twice per job by default.
  After the first successful start the endpoint stays at the same port.
  A replacement process has to pass the health check before the manager
  reports it ready.
- Dropping the handle stops and reaps the process. On Linux the child also
  receives a termination signal if its supervisor dies. Starting another
  job checks the versioned PID record against its Linux boot ID and process
  start time before signalling a leftover process via its PID file descriptor.
  A lock prevents concurrent jobs from taking ownership of the same runtime.
- The log is `<app dir>/runtime/llama-server.log`. A model profile can record
  the CUDA slot counts that improved speed with accuracy within the
  one-slot run-to-run range. After loading one slot, RPGMrt reads free GPU
  and system memory and picks the largest validated slot count that fits both.
  It budgets 2 GiB of free VRAM plus the measured KV cost of each extra slot.
  The host RAM budget is a fixed 4 GiB for the OS and the game plus the
  profile's `concurrency.host_ram_mib_per_slot` for each slot beyond the first.
  Profiles without a measurement budget 256 MiB per extra slot. With unknown
  headroom, CPU or partial offload, or no validated parallel setting, the server
  uses one slot. Each slot receives the full context budget in the model profile.
- Dispatch starts one batch at a time and increases towards the allocated
  slot count while completed lines per minute improve. It pulls back on
  failures or falling throughput. Two consecutive between-batch samples
  below the current width's RAM reserve cause the supervisor to restart at
  one slot on the same port. A recovered or unavailable RAM sample clears
  the signal. Low free VRAM or a multi-slot server failure still triggers
  the one-slot fallback. A new server sizes its slots again. When RAM reduces
  the usable slot count, Activity and the run summary show the limit and the
  free memory reading. See
  [`CONTRIBUTING.md`](../CONTRIBUTING.md) for the governing rule.
- The server log records startup arguments and time to health. The run summary
  in the terminal and Activity reports lines processed, time including
  injection, peak concurrency, lines per minute, connection time, preflight, token counts, and recovery
  requests. The local API ledger includes prompt cache hits and evaluation
  times when the endpoint supplies those counters.

## Edge cases to design for

- The game runs on the same machine while translating. Available memory
  reflects its resource use, even if it was opened outside RPGMrt.
- **Laptops** have two GPUs (integrated and discrete), aggressive power
  saving, and slow throttled CPUs.
- **Missing or old GPU drivers**: Vulkan is unavailable, so use the CPU
  fallback.
- **Windows:** antivirus quarantining or blocking `llama-server.exe`, and the
  firewall prompt (avoided by binding to localhost only).
- **Port in use**, or a server left running by a previous crashed session.
- **No internet, or behind a proxy:** the picker states which models are
  already downloaded and works with those.
- **A language pair outside the tested set** is allowed, with a warning that
  it is unsupported.

## Open points

- The cadence for updating the pinned llama.cpp release.
