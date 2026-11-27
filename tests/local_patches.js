// Load enabled plugins in the order the generated MV/MZ list specifies.
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const listeners = {};
const context = vm.createContext({
    require, process, console, document: {}, SceneManager: {}, Graphics: {},
    Bitmap: class {}, WebAudio: class {}, DataManager: {},
    addEventListener(name, handler) { listeners[name] = handler; },
});
vm.runInContext("window = globalThis", context);
vm.runInContext(fs.readFileSync("js/plugins.js", "utf8"), context);
for (const plugin of context.$plugins) {
    assert.equal(typeof plugin.description, "string");
    if (plugin.status) {
        const filename = `js/plugins/${plugin.name}.js`;
        vm.runInContext(fs.readFileSync(filename, "utf8"), context, {filename});
    }
}
assert.equal(context.fixture.label, "pinned");
assert.equal(Object.getOwnPropertyDescriptor(context.fixture, "label").writable, false);
assert.equal(context.patchSawPinnedLabel, true);

let error;
try {
    context.simulatePatchFailure();
} catch (caught) {
    error = caught;
}
assert.ok(error, "the second patch should supply a synthetic runtime error");
listeners.unhandledrejection({reason: error});
const records = fs.readFileSync("rpgmrt-game-errors.jsonl", "utf8")
    .trim().split("\n").map(line => JSON.parse(line));
assert.ok(records.some(record => record.kind === "guard"));
assert.ok(records.some(record => record.kind === "error" &&
    record.path.startsWith("js/plugins/RPGMrtLocal_ASecond.js:")));
