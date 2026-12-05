# Edit translations

Choose **Edit translations…** from the game page’s **⋯** menu after scanning
the selected game and language pair. **Back** returns to the game page.

Every occurrence has a row, including repeated text and Script-command
literals that extraction has proven safe to translate. Search matches the
original or the translation without regard to case. The **All**, **Failed**,
and **Partly** filters and their counts describe the whole scan. **Failed**
shows recorded failures, and **Partly** shows lines where source text remains.
A line with no recorded answer or failure reads **No answer yet**.

## Editing lines

Select any line to see its **ORIGINAL**, editable **TRANSLATION**, and
**Translation Source** in the side panel. Failed and partly translated lines
use the same panel.

Click a control-code chip, then click in the text to move it. Delete or
Backspace removes a selected chip whole. Use **Insert code** to restore a
missing chip. Nothing is saved until you press **Save**. A translation that
breaks control codes is refused with a short message beside **Save**. A newer
on-disk answer causes the editor to report a conflict while retaining the
unsaved text; reopen the editor to see the current answer.

**Improve** checks the selected line using [the Improve process](improve.md)
and puts the model’s suggestion into the **TRANSLATION** box. Edit it if
needed and press **Save** to keep it. Use **Translate** or the CLI’s
**Inject** to apply saved edits to the working copy and the translation file.

## Command line

```sh
rpgt edit <game> --list [--filter failed|partly|unreviewed|reviewed] [--search TEXT]
rpgt edit <game> --set <location-or-hash> <text> [--only-here] [--reviewed]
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
