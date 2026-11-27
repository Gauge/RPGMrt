# Edit translations

Choose **Edit translations…** from the game page’s **⋯** menu after scanning
the selected game and language pair. **← Game page** returns to the game.

Every occurrence has a row, including repeated text and Script-command
literals that extraction has proven safe to translate. Search matches the
original or the answer without regard to case. The status counts describe the
whole scan. **Not reviewed** includes pending and failed lines. **Failed**
shows recorded failures. A line with no recorded answer or failure reads
**No answer yet**. The editor shows nearby lines from the same conversation,
choice branch, or common event, and any other locations using the same text.
**Last change** shows the retained pass, model, timestamp and review flag.

## Editing and review

Choose **Edit** to change the answer. Click a code chip, then click in the
text to move it. Delete or Backspace removes a selected chip whole. Use
**Insert code** to restore a missing chip. Changes save after a short pause
when all control codes pass validation. **Undo** restores the preceding
saved answer for that line until you close the application.

The language check reuses the translator’s completeness and language
identification. Short labels and names can have inconclusive results.
The window check is a character-width and line-count estimate. Actual
game measurements depend on the font, window, and runtime values expanded
by control codes. See [text fit](text-fit.md).

When multiple locations use the same original, choose the shared translation
or create an override for this location. Existing overrides keep their
location scope. **Keep original** stores a manual answer with the original
text and marks it as intentional. On a translated line, find this action
by right-clicking **Edit**. **Mark reviewed** records human approval.
A newer on-disk answer causes the editor to report a conflict while retaining
the unsaved text. Reopen the editor to see the current answer.

**Improve** checks the selected line using [the Improve process](improve.md):
scene context, two candidates and a judge. The line list remains usable during the request. **Use
suggestion** saves the proposed text as a location override. **Keep current**
dismisses it. The editor uses the game page’s exporter for **Export translation
pack**. Use **Translate** or the CLI’s **Inject** to apply saved edits to the
working copy.

## Command line

```sh
rpgmrt edit <game> --list [--filter failed|partly|unreviewed|reviewed] [--search TEXT]
rpgmrt edit <game> --set <location-or-hash> <text> [--only-here] [--reviewed]
```

The command uses the configured target and the pinned or detected source.
Listing emits one JSON object per line with `location`, `location_hash`,
`source_hash`, `status`, `original`, and `translation`. The location uses
a file path followed by a JSON Pointer and a byte offset for Script
literals. Pass a location or location hash with `--only-here` when the same
source hash occurs more than once. Without `--only-here`, the command updates
the shared answer. `--reviewed` records approval in the same write.

## Translation outcomes

A finished or stopped Translate records the latest processed failures and
partial answers in `state/editor-outcomes-<game>-<pair>.json`. The keys are
source-text hashes, and values contain `failed` or `partial`, a plain
diagnostic, and a Unix timestamp in milliseconds. A later successful attempt
clears the preceding diagnostic. The record has `version: 1`, is written
atomically under a lock, and rejects unsupported versions. It contains no
source or answer text and is local to the original game and language pair.
Activity can show more detail in the same session.
