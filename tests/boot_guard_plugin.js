// A game plugin exercised through the actual installed boot guard.
"use strict";
const assert = require("node:assert/strict");

module.exports = function () {
    assert.equal(window.alert("Message #1?\nSecond line"), undefined);
    assert.equal(window.confirm("Keep playing?"), true);
    assert.equal(window.confirm("Erase the save?"), false);
    assert.equal(window.prompt("Player name?", "Synthetic answer"), "Synthetic answer");
    assert.equal(window.prompt("Cancel?", null), null);
    nw.Window.get().window.alert("NW message");
    for (let attempt = 0; attempt < 8; attempt++) console.error("Same error", 42);
    console.warn("Plugin warning");
    assert.ok(Number.isNaN(Graphics._makeErrorHtml()));
    const text = "Full first line?\nSecond line with # punctuation";
    assert.equal(Graphics.printError("TypeError", text), "TypeError" + text);
    assert.equal(Graphics._makeErrorHtml("TypeError", "Direct screen"), "TypeErrorDirect screen");
};

module.exports.fatal = function () {
    throw new Error("Uncaught plugin exception");
};
