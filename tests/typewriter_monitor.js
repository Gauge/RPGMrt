// A window that redraws a growing bracketed string, one step per monitor
// poll, the way a plugin types a log line out inside a fixed frame. The
// monitor writes its snapshots to rpgmrt-observe.jsonl in the working
// folder; the Rust side replays them into Auto fix.
//
// Usage: node typewriter_monitor.js <RPGMrtObserve.js> <JSON {frame, text}>
"use strict";
const fs = require("node:fs");
const vm = require("node:vm");
const [observer, spec] = process.argv.slice(2);
const { frame, text, testRotation } = JSON.parse(spec);
fs.writeFileSync(".rpgmrt-observe-active", "fixture");
global.PluginManager = { parameters: () => ({}) };
global.setInterval = () => 0;
const retries = [];
const tempNames = [];
const sharingErrors = ["EPERM", "EBUSY", "EACCES", "EPERM", "EACCES"];
let renames = 0;
global.setTimeout = (fn, delay) => {
    if (testRotation && (delay === 15 || delay === 30)) retries.push(fn);
    else fn();
};
global.Bitmap = function () { this.fontSize = 20; };
Bitmap.prototype.drawText = function () {};
Bitmap.prototype.clear = function () {};
class Window_Log {
    constructor() {
        this.visible = true;
        this.openness = 255;
        this.contents = new Bitmap();
    }
}
const log = new Window_Log();
global.SceneManager = { _scene: { constructor: { name: "Scene_Map" }, children: [log] } };
global.$gameMap = { mapId: () => 1 };
global.document = { addEventListener() {}, removeEventListener() {} };
global.require = name => testRotation && name === "fs" ? {
    ...fs,
    openSync(file, flags) {
        if (flags === "wx" && file.startsWith("rpgmrt-observe.jsonl.tmp-")) {
            tempNames.push(file);
            if (tempNames.length === 1) throw Object.assign(new Error("stale temp"), { code: "EEXIST" });
        }
        return fs.openSync(file, flags);
    },
    renameSync(from, to) {
        renames++;
        if (sharingErrors.length) throw Object.assign(new Error("sharing violation"), { code: sharingErrors.shift() });
        return fs.renameSync(from, to);
    },
} : require(name);
vm.runInThisContext(fs.readFileSync(observer, "utf8"));
const chars = Array.from(text);
for (let n = 1; n <= chars.length; n++) {
    log.contents.clear();
    log.contents.drawText(frame[0] + chars.slice(0, n).join("") + frame[1], 0, 0);
    RPGMrtObserve.flush(true);
    if (n % 2 === 0) while (retries.length) retries.shift()();
}
while (retries.length) retries.shift()();
if (testRotation) console.log(JSON.stringify({ tempNames, renames }));
fs.unlinkSync(".rpgmrt-observe-active");
