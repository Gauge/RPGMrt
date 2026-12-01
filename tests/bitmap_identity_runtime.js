// A game plugin that keeps Bitmap.prototype.drawText when it loads and
// compares it later (an integrity check) still finds the function it kept:
// the boot guard, first in the plugin list, replaces it once before the
// game's plugins load, and RPGMrt's later hooks join that replacement. In
// both runtime modes a label drawn on a bitmap is still swapped. When a game
// plugin wraps drawText after load, RPGMrt's hook goes on top of it, as
// before. Synthetic text only.
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

globalThis.__rpgmrtLoadTimeTest = true;
const LT = require(path.join(__dirname, "..", "assets", "RPGMrtLoadTime.js"));
const bootGuard = fs.readFileSync(path.join(__dirname, "../assets/RPGMrtBootGuard.js"), "utf8");
const sourceRanges = [[0x3041, 0x3096], [0x30a1, 0x30fa], [0x4e00, 0x9fff]];
const translation = () => ({ v: 1, files: {},
    labels: { "ハロルド": { to: "Harold", where: ["Actors.json:/1/name"] } } });

// MV and MZ both define Bitmap as a constructor function.
const engine = `
    var drawn = [];
    function Bitmap() {}
    Bitmap.prototype.drawText = function(text) { drawn.push(text); };
    function Window_Base() { this.contents = new Bitmap(); }
    Window_Base.prototype.drawText = function(text) { this.contents.drawText(text); };
    Window_Base.prototype.convertEscapeCharacters = function(text) { return text; };
`;
const integrityPlugin = `
    var integrity = { kept: Bitmap.prototype.drawText,
                      intact: function() { return Bitmap.prototype.drawText === this.kept; } };
`;
const wrappingPlugin = `
    var gameDraws = 0;
    var gameDraw = Bitmap.prototype.drawText;
    Bitmap.prototype.drawText = function() { gameDraws++; return gameDraw.apply(this, arguments); };
`;

for (const mode of ["load_time", "draw_time"]) {
    for (const [name, early, wraps] of [["boot guard first", true, false], ["game wrapper after load", true, true],
                                        ["no early script", false, false]]) {
        const at = `${mode} ${name}`;
        const g = vm.createContext({ console: { log() {}, warn() {}, error() {} } });
        vm.runInContext(engine, g);
        if (early) { vm.runInContext(bootGuard, g); }
        vm.runInContext(integrityPlugin, g);
        if (wraps) { vm.runInContext(wrappingPlugin, g); }
        const state = LT.installEarly(g, translation(), sourceRanges, () => {}, mode === "draw_time" ? {
            drawTime: true, read: () => null, schedule: () => {},
        } : {});
        state.late();
        // The integrity check: intact unless nothing ran before the game's plugins.
        assert.equal(vm.runInContext("integrity.intact()", g), early && !wraps, `${at}: identity`);
        vm.runInContext(`new Bitmap().drawText("ハロルド"); new Window_Base().drawText("ハロルド");`, g);
        assert.equal(vm.runInContext("JSON.stringify(drawn)", g), JSON.stringify(["Harold", "Harold"]), `${at}: labels swapped`);
        if (wraps) { assert.equal(vm.runInContext("gameDraws", g), 2, `${at}: the game's wrapper runs`); }
        // Installing again (a second entry) adds no second replacement.
        state.late();
        assert.equal(vm.runInContext("integrity.intact()", g), early && !wraps, `${at}: identity after late again`);
    }
}

// The shared replacement is the same function in every RPGMrt script.
const hubOf = (file) => {
    const text = fs.readFileSync(path.join(__dirname, "../assets", file), "utf8");
    const start = text.indexOf("function rpgmrtDrawTextHooks(Bitmap) {");
    assert.ok(start >= 0, file);
    const body = text.slice(start, text.indexOf("return hub;", start));
    return body.replace(/\s+/g, " ");
};
const scripts = ["RPGMrtBootGuard.js", "RPGMrtLoadTime.js", "TranslatorTextFit.js", "RPGMrtObserve.js"];
scripts.forEach((file) => assert.equal(hubOf(file), hubOf(scripts[0]), `${file}: same shared drawText hooks`));

console.log("bitmap identity fixtures ok");
