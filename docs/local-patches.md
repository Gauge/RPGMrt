# Local patches

Local patches are JavaScript plugins you supply for your own RPG Maker MV or
MZ working copies. They can change game behaviour and run with the same
access as the game's plugins. Review the scripts you run and take
responsibility for their effects. RPGMrt ships no game-specific patches.

Use the original game folder in these commands:

```sh
rpgmrt patches /path/to/game --list
rpgmrt patches /path/to/game --add /path/to/mine.js
rpgmrt patches /path/to/game --enable
rpgmrt patches /path/to/game --disable
rpgmrt patches /path/to/game --remove mine.js
```

Patches are off by default. Adding a file validates its JavaScript syntax
and puts it at the end of the load order. Use a portable file name ending
in `.js`. The switch applies to all target-language copies of that original
game. Disabling patches takes effect the next time you inject or play. It
keeps your registered files. Removing a file archives the stored copy in a
`.removed-*` subdirectory.

The patch store is `<app dir>/patches/<game key>/`. The key is the same
canonical original-path key used by cache overrides and observer coverage.
`--list` prints the exact store path, enabled state and load order. The
optional `patches.json` manifest contains `version: 1`, an `enabled`
boolean and the ordered `files` array. The CLI manages the manifest and
the scripts in the store. Translation packs do not carry local patches.

Inject and Play copy enabled scripts into the working copy's plugin
directory using the reserved `RPGMrtLocal_` prefix. They run in the listed
order after the game and RPGMrt plugins, with the boot guard already active.
In MV 1.6.1 and MZ 1.0.0 and 1.3.3, `PluginManager.setup` walks the list
in order and `PluginManager.loadScript` queues scripts with `async = false`.
The original game folder is untouched. If a stored script is missing or
fails validation, Activity shows the file and the error and Play continues.
The game page's Details box shows the registered count while patches are
enabled, and Activity lists the files installed on each Inject and Play.
