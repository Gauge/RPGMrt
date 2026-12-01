# Plugin data files

MV and MZ games can keep dialogue in files loaded by plugins. RPGMrt scans
enabled plugin sources for literal data paths, filename templates with a
fixed directory and one substitution, simple URL bindings used by a loader,
and configured file parameters declared with
`@type file` or `file[]` and `@dir data`. It also reads the path parameters
of the supported ExternMessage and UskCsvLoader versions. The scan reports
each CSV or TXT file and the plugins with evidence for it. JSON files in
the data directory need a known engine schema before RPGMrt can write them.
A plugin's JSON can store dispatch keys or JavaScript expressions beside
display strings.

## ExternMessage

RPGMrt uses the column the plugin will read. The first cell is the message
ID. `Default Reference Column Index` is one-based among the message columns.
A missing or empty configured column falls back to the first message column,
as in ExternMessage's `getValue`. Other language columns keep their original
bytes. `Csv File Path` accepts the single path and JSON list forms.

The parser follows ExternMessage's `CsvImportor.parseFromCSV` and `getToken`.
That importer skips quote pairs while looking for separators and can retain
embedded quotes as display text. The writer validates each edited cell by
parsing it again under the same rules. UTF-8, Unicode BOMs, and Windows-31J
(`shift_jis`) are supported. Edits must round-trip in the original encoding.
Re-injecting identical translations changes zero CSV bytes.
With load-time translation (the default), the copy keeps the original CSV.
The edited cells become `cell` operations in the
[translation file](translation-file.md), applied as a plugin reads the file
through `fs`, `XMLHttpRequest` or `fetch`.

Each message cell contains an ordered scene. Translate receives the
speaker from `:name` and tracks pages, including explicit `:page` breaks.
ExternMessage's `convertMessageCommandCore` emits fixed-line pages. The
[message window's text-fit plugin](text-fit.md) shrinks these pages while
preserving their source line count.

- Plain message lines and the display part of enabled `:name[...]` tags can
  be translated. RPG Maker codes such as `\P[1]` are preserved.
- Directive keywords, lookup IDs, face and voice assets, and numeric operands
  stay intact. Lines mixing prose and directives are skipped when ambiguous.
- A closed `:script` or `:script[immediate]` block is one JavaScript document.
  Its string literals use the [Script-command display policy](script-text.md).
  Injection checks that the JavaScript retains its structure.
- New line breaks, directive syntax, and edits that alter the parsed layout
  are refused.

## UskCsvLoader and other CSV or TXT files

UskCsvLoader's `loadUskCsvFiles` reads `csvFiles` as extensionless names under
`data`. Its key/value table allows multiline quoted values and follows
standard CSV quote doubling. The loader exposes the table to other code.

A unique cell or TXT line that matches a recorded screen draw for the same
game and language pair can supply a translation to the
[draw-time backstop](text-fit.md). The file stays intact because another
consumer can read the cell as logic. A scan without matching evidence offers
no translations for these cells. Use the [screen monitor](observe.md) during
play to collect evidence.

Other formats, computed paths without static evidence, and encodings outside
the supported set are skipped.
