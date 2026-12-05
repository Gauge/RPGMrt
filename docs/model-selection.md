# Choosing a model, because it is the whole speed bill

A run's wall clock is almost entirely the endpoint generating tokens, and one
property of the model dominates it: **how much of what it generates is text the
player will never read.** A reasoning model writes its deliberation before its
answer at the same token rate, so a batch that *answers* in 300 tokens can spend
3 000 doing it. Measured on one gateway serving five aliases — the same 10 game
strings, the same prompt, the same server:

| alias | seconds | generated tokens | thinking text generated |
|---|---|---|---|
| `qwen-quality` | 42.8 | 1 333 | 4 334 characters |
| `gemma-4-26b-translate` | 1.1 | 91 | none |

That is a 39x difference, multiplied by every string in a game, which is why
`model` now defaults to the alias that answers instead of deliberating
(`config::DEFAULT_MODEL`). The default is a measurement, not a name that happened
to be in somebody's config — and it is only a preference: it is sent when the
endpoint's own model list contains it, and otherwise the tool falls back to its
probed pick and says so in the log.

The connection form under **Translator → External** shows this choice rather than asking for it blind: the Model row is a menu
of the names the endpoint itself lists — `/v1/models`, or Ollama's `/api/tags` — with
each name annotated by what a probe measured about *that* endpoint: *answers
directly* or *thinks before answering*. **List models** is one GET; the probes run on the
first translation with that model and pay in generation calls. The list is kept per address in
`providers.json`, so the menu is already full when the window opens with the server
switched off, and a filter box is there because the box this tool is used against
serves a hundred and six models. A typed field sits beside the menu for the case a
menu cannot cover — a server that lists nothing, or a name it resolves without
listing — and a name the endpoint does not offer gets its own line under the row,
worded differently for the shipped default (a run names one it does serve, and says
so) than for a name somebody chose (a run sends it as written).

The registry has a top-level `"providers_version": 1`. An absent stamp means
v1. RPGT reports newer registry versions and leaves the file intact. The
per-profile `verdict_version` tracks the definition used by the probes.

Two things follow, and the run log says both instead of leaving them to be
discovered an hour in:

- **The thinking-off knob may not exist.** Each endpoint is asked, with a prompt
  like the real work, whether a thinking-off parameter it *accepts* changes what
  comes back. Measured on the gateway above: it parses
  `chat_template_kwargs.enable_thinking`, `thinking_budget` and
  `reasoning_effort`, answers 200 OK and reasons anyway. The startup log
  reports when the probe finds no working control. With `no_thinking: true`,
  requests send the verified off form when available. Otherwise, untuned
  models can try the legacy `chat_template_kwargs.enable_thinking: false`
  flag. A rejection removes the flag from the retry and subsequent requests.
- **Some endpoints support thinking levels.** For an untuned model on a
  connection identified as llama.cpp, the probe tries `reasoning_effort` first.
  When that control is verified, the request carries the configured level.
  A verified template switch stays inside `chat_template_kwargs` when turned on.
- **Reasoning is measured on a prompt like the work.** The probe this replaced
  asked a model to "reply with exactly: OK" and recorded *does not think* about
  an endpoint later measured writing 14 213 completion tokens — nine-tenths of
  them private reasoning, 597 s of one user's clock — for a single 10-string
  batch. The probe now translates four sentences and compares the tokens
  generated against the answer shown; a `reasoning_content` field, an answer
  eaten whole by the budget, or generated tokens far beyond the answer's length
  each count as thinking.
- **A verdict says which measurement wrote it.** The wrong probe's answer is still
  sitting in people's `providers.json`, so a profile records its `verdict_version`
  and a thinking verdict written before this one is dropped on read rather than read
  under a meaning it was never measured under — otherwise **Translator** goes on
  advertising *answers directly* about a model that does not. The probe then runs
  once more per endpoint. A model that was measured and came back inconclusive is
  marked as measured, so a slow alias is not asked again on every run.
  Version 5 re-measures older verdicts to check for named levels on llama.cpp
  connections. Existing response-format measurements are retained.

The table this section is written from came from running each model through the
real binary — one isolated `RPGMRT_HOME` each, so the shared cache is never touched and
one alias's answers cannot make the next skip the API.

Its rows are only comparable inside about a minute of the clock. The endpoint is
shared with whatever else is using it — including another measurement run —
and measured 8 and 146 generated tokens per second in two rows of one table, 18×,
for the same model at the same shape; switching aliases on a multi-alias gateway adds
~150 s of model swap before the first batch even answers. Ratios survive that
(tokens per token of answer, thinks or does not). Seconds per string do not, and a
comparison an hour apart measures the weather.

## Test a language pair

In **Translator → Local** or **External**, choose a source and target
language and select **Test** for a model. The result appears in the table
for the model and pair, with chrF2, acceptance, completeness, code
integrity and speed on hover. A test uses the aligned synthetic examples
and the same reference-calibrated completeness and
[rating thresholds](model-catalogue.md#language-pair-ratings) as the
managed catalogue. Results stay in the current app session.

An Internet or network endpoint receives synthetic test text only. The
test does not read a game's files, change the active translator or write
to the translation cache. On the command line, run
`rpgt models test connection --pair ja:en` for the active endpoint or
replace `connection` with a saved connection's name or ID.

For small managed models, compare whole-game wall time alongside the
blind meaning and code checks for your language pair. The measured
slot count, memory footprint, and CPU thread count show which timings
apply to each hardware tier. The catalogue models were tuned and checked
on real Japanese → English lines.
