# Text inside the game's own code (Script commands)

The editor's Script command (event code 355, continued by 655) is JavaScript the
engine `eval`s, and in most games a good part of the text the player reads is
typed into it — battle-log lines, notifications, cutscene captions. That text is
also where a game hides its own identifiers: `this.getItemIfNotFull('テストアイテムA')`
hands out an item *by name*, `$gameVariables.setValue(938, 'テストトークンA')` stores a
token other scripts compare against. Translate either side of that and the game
quietly stops working.

So the decision is made by **context, never by shape**: the tool lexes the
command as JavaScript (the engine's own join of the 355 line and the 655 lines
under it) and asks what each literal was handed to.

| the literal was handed to | verdict | example |
|---|---|---|
| a **display sink** the shipped engine code proves shows text | translate | `$gameMessage.add(…)`, `BattleManager._logWindow.push('addText', …)` |
| a **plugin command** the table has the argument roles of, read out of the plugin body shipping with the game | its text element translates, every sibling never | `this.pluginCommand("PSM_SHOW_POPUP", […, "+テスト状態A", …])` → `args[5]` only |
| a call that reads it as a key, a token, a file name or developer output | never | `…setValue(…)`, `…getIDsOfType(…)`, `console.log(…)`, `showPicture(…)` |
| anything else — a comparison, an assignment, a bare expression, a plugin command the table has never heard of | unknown, and unknown is never written | `if (n === 'テストトークンA')`, `this.pluginCommand("UNKNOWN_POPUP", …)` |

Two rules keep it honest: **a refusal always wins** — a literal that one call
displays and another compares is a string the game reads, so neither copy is
written — and **every rewrite is verified or dropped**: the command is re-lexed
after the rewrite, and unless the JavaScript has the same skeleton, the same
literal count and order, and each rewritten literal decodes to exactly the
cached translation, the original bytes stay. Rewriting one literal, not the
command that contains it, is also what makes injecting twice change no byte.

Extraction reports, Activity, injection diagnostics and observer sightings
use the 355 index through the last 655 continuation as a single location.
Existing location overrides retain their individual line and byte offset so
saved reviews still resolve.

Within one joined Script command, a string may reach a display argument
through a declared local, a later assignment to that local, or a chain of
local copies and simple `+` concatenations. The analysis considers every branch
together. It requires every use to stay in this chain or reach a proven display
argument. Comparisons, lookup keys, dynamic evaluation, shadowed bindings,
unknown calls and unproven storage in game state prevent the rewrite.
The engine's message text, speaker name and first choice array are display
arguments. Plugin-specific calls still require a display sink.

What the engine cannot know is which of a *game's own* functions its authors
used as a text sink, so those are configured, not assumed: `display_sinks` in
`config.json`, or a per-game `rpgmrt-text-policy.json` that records who proved
what. Plugin commands have a table of their own: the dispatch name (element 0)
is never text, the text elements of the commands in the stock table were read
out of plugin bodies shipping in the game (TestPopupSpriteMessage's popup text
is `args[5]`), and a `plugin_commands` row in either file
(`{"command": "…", "display_args": [i]}`) registers a command the table has not
heard of — never reopening a stock command's proven-logic siblings. Popup
labels the game routes through a variable (`Control Variables` Script operand
→ `\v[id]`) become text by listing the id in `display_variables`, and only
operands that are exactly one string literal are ever rewritten.
`rpgmrt literals <game>` is the document you write them from — every sink
in the game, its tier, its count and an example of what it receives.

## Text stored in game variables

The scan checks event command lists, including map page conditions, and
enabled plugin code for variable uses before classifying Script literals.
A decimal variable ID needs a display read, such as a `\V[id]` escape in a
message, choice or name field or a getter forwarded to a proven display
argument. A numeric setter, conditional branch, arithmetic operand, table
lookup or unresolved read vetoes automatic extraction. The scan uses
`Game_Interpreter.command111` and `command122` to distinguish event
comparisons, numeric operations and string operands in MV and MZ.

`$gameVariables.setValue(id, text)` and exact forwarding wrappers can supply
the text. The supported ID expressions are decimal IDs, conditional
branches with finite ID sets, and a local for-of loop over a table of numeric
records that cannot escape. Every possible ID must pass the same checks.
Dynamic accesses, unresolved aliases and overrides of the variable accessor
prevent automatic proof. The existing explicit `display_variables` policy
still applies to single-literal Control Variables operands when the scan finds
no concrete conflicting use.

New policy files can declare `"policy_version": 1` at the top level. RPGMrt
reads unstamped policies as v1. A newer version stops scanning or injection
with an error so the policy's sink rules cannot be bypassed.

```
Literals inside Script commands: 1434 seen · 1424 a proven display sink takes · 10 refused
  translate  battlemanager._logwindow.push              1207  てすとてすとてすと…！
  translate  this.plugincommand psm_show_popup arg[5]    217  +テスト弱点A
  never      $gamevariables.setvalue                      10  テストトークンA
```

## Plugin source files

With `translate_plugin_sources: true`, RPGMrt also scans literals in
`js/plugins/*.js` and registered plugin files in subdirectories. Plugin code
uses the same display sink classifier and literal escaping as Script commands.
The entire file must keep its JavaScript skeleton, literal order and expected
decoded values before RPGMrt atomically publishes the rewritten file in the
working copy. A refused file keeps the original bytes.

The setting defaults to false. A plugin can override engine methods or use a
displayed phrase as a token in code the classifier cannot resolve, so enabling
this setting changes the working copy's executable code. Rebuilding the copy
with this setting off returns its plugin files to their shipped versions.

This rests on a survey of where player text actually lives in
real games: the measured cost of deciding by shape (~30% of those literals must
never be touched), and the parts still open.
