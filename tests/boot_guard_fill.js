// Synthetic NW.js window for the gamescope fill flag in the boot guard.
"use strict";
const assert = require("node:assert/strict");
const path = require("node:path");
const events = {};
const calls = [];
const gameWindow = {
    isFullscreen: false,
    window: {},
    on(name, fn) { events[name] = fn; },
    enterFullscreen() { calls.push("enter"); this.isFullscreen = true; },
};
global.nw = {Window: {get() { return gameWindow; }}};
global.window = {addEventListener() {}, removeEventListener() {}};
global.document = {};
for (const name of ["Graphics", "DataManager", "ImageManager", "FontManager", "Html", "WebAudio"]) {
    global[name] = {};
}
global.Bitmap = class Bitmap {};
global.WebAudio = class WebAudio {};
global.XMLHttpRequest = class XMLHttpRequest {};
global.SceneManager = {onSceneStart() {}};
require(path.resolve(process.argv[2]));
const fill = process.env.RPGMRT_GAMESCOPE_FILL === "1";
assert.deepEqual(calls, fill ? ["enter"] : []);
assert.equal(typeof events.resize, fill ? "function" : "undefined");
if (fill) {
    // The engine's boot resize leaves fullscreen; the guard restores it once.
    gameWindow.isFullscreen = false;
    events.resize();
    events.resize();
    setTimeout(() => {
        assert.deepEqual(calls, ["enter", "enter"]);
        // A resize that keeps fullscreen does not ask again.
        events.resize();
        setTimeout(() => {
            assert.deepEqual(calls, ["enter", "enter"]);
            process.exit(0);
        }, 400);
    }, 400);
}
