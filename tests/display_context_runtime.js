// The game's own code reads original text in both runtime modes. RPGMrt
// changes text only while it is prepared or drawn for the screen; a plugin
// that resolves escape codes at boot (directly through
// Window_Base.prototype.convertEscapeCharacters, or through a helper that
// converts with a window of its own) and compares the result with a fixed
// value gets exactly what the engine returns. The same strings drawn in a
// window come out translated. A plugin that converts an item name while a
// list is drawn and writes it back into the database keeps the original.
// Synthetic text only.
"use strict";
const assert = require("node:assert/strict");
const path = require("node:path");

globalThis.__rpgmrtLoadTimeTest = true;
const LT = require(path.join(__dirname, "..", "assets", "RPGMrtLoadTime.js"));

const sourceRanges = [[0x3041, 0x3096], [0x30a1, 0x30fa], [0x4e00, 0x9fff]];
const line = (text) => ({ code: 401, indent: 0, parameters: [text] });
const map = () => ({
    displayName: "",
    events: [null, { pages: [{ list: [{ code: 101, indent: 0, parameters: ["", 0, 0, 2, ""] },
        line("\\N[1]：ようこそ。"), { code: 0, indent: 0, parameters: [] }] }] }],
});
const items = [null, { id: 1, name: "ポーション", description: "体力を回復する", note: "" }];
const files = { "data/Map001.json": JSON.stringify(map()), "data/Items.json": JSON.stringify(items) };
const translation = () => ({
    v: 1,
    files: {
        "data/Map001.json": [{ op: "set", at: "/events/1/pages/0/list/1/parameters/0",
                               was: LT.wasHash("\\N[1]：ようこそ。"), to: "\\N[1]: Welcome." }],
        "data/Items.json": [{ op: "set", at: "/1/description", was: LT.wasHash("体力を回復する"),
                              to: "Restores health." }],
    },
    labels: {
        "ハロルド": { to: "Harold", where: ["Actors.json:/1/name"] },
        "ポーション": { to: "Potion", where: ["Items.json:/1/name"] },
        "所持数": { to: "Owned", where: ["System.json:/terms/messages/possession"] },
    },
});

// An engine shaped like MV or MZ: MV converts in drawTextEx and
// Window_Message.startMessage; MZ converts in createTextState.
function makeEngine(kind) {
    const g = {};
    const drawn = [];
    const actors = { 1: "ハロルド" };
    g.PluginManager = { _parameters: {} };
    g.DataManager = {
        loadDataFile(name, src) {
            if (kind === "MZ") {
                this.onXhrLoad({ status: 200, responseText: files["data/" + src] }, name, src);
            } else {
                g[name] = JSON.parse(files["data/" + src]);
                this.onLoad(g[name]);
            }
        },
        onXhrLoad(xhr, name) { g[name] = JSON.parse(xhr.responseText); this.onLoad(g[name]); },
        onLoad() {},
    };
    class Game_Message {
        constructor() { this.clear(); }
        clear() { this._texts = []; this._choices = []; this._speakerName = ""; }
        add(text) { this._texts.push(text); }
        speakerName() { return this._speakerName; }
        choices() { return this._choices; }
        allText() { return this._texts.join("\n"); }
    }
    class Game_Interpreter {
        setup(list) { this._list = list; this._index = 0; }
        command101() {
            while (this._list[this._index + 1] && this._list[this._index + 1].code === 401) {
                this._index++;
                g.$gameMessage.add(this._list[this._index].parameters[0]);
            }
            return true;
        }
    }
    class Bitmap { drawText(text) { drawn.push(text); } }
    class Window_Base {
        constructor() { this.contents = new Bitmap(); }
        convertEscapeCharacters(text) {
            text = text.replace(/\\/g, "\x1b").replace(/\x1b\x1b/g, "\\");
            return text.replace(/\x1bN\[(\d+)\]/gi, (_, id) => actors[id] || "");
        }
        drawText(text) { this.contents.drawText(text); }
        drawItemName(item) { if (item) { this.drawText(item.name); } }
    }
    if (kind === "MZ") {
        Window_Base.prototype.createTextState = function (text) {
            return { text: this.convertEscapeCharacters(text), index: 0, drawn: "" };
        };
        Window_Base.prototype.processAllText = function (state) {
            state.drawn = state.text.replace(/\x1bC\[\d+\]/g, "");
            this.contents.drawText(state.drawn);
        };
        Window_Base.prototype.drawTextEx = function (text) {
            const state = this.createTextState(text);
            this.processAllText(state);
            return state.drawn.length;
        };
        Window_Base.prototype.textSizeEx = function (text) {
            return { width: this.createTextState(text).text.length };
        };
    } else {
        Window_Base.prototype.drawTextEx = function (text) {
            const converted = this.convertEscapeCharacters(text).replace(/\x1bC\[\d+\]/g, "");
            this.contents.drawText(converted);
            return converted.length;
        };
    }
    class Window_Message extends Window_Base {
        startItemChoice(items) { new Window_ItemList(items).refresh(); }
        startMessage() {
            this.shown = kind === "MZ" ? this.createTextState(g.$gameMessage.allText()).text :
                this.convertEscapeCharacters(g.$gameMessage.allText());
        }
    }
    class Window_Help extends Window_Base {
        setText(text) { if (this._text !== text) { this._text = text; this.refresh(); } }
        refresh() { this.drawTextEx(this._text); }
    }
    class Window_BattleLog extends Window_Base {
        constructor() { super(); this._lines = []; }
        addText(text) { this._lines.push(text); this.refresh(); }
        refresh() { this._lines.forEach((_, i) => this.drawLineText(i)); }
        drawLineText(index) { this.drawTextEx(this._lines[index]); }
    }
    class Window_ItemList extends Window_Base {
        constructor(items) { super(); this._data = items; }
        drawItem(index) { this.drawItemName(this._data[index]); }
        refresh() { this._data.forEach((_, i) => this.drawItem(i)); }
    }
    // The engine boots, then the plugins aliased onto its start run.
    class Scene_Boot { start() { this.started = true; } }
    Object.assign(g, { Game_Message, Game_Interpreter, Bitmap, Window_Base, Window_Message, Window_Help,
                       Window_BattleLog, Window_ItemList, Scene_Boot });
    g.$gameMessage = new Game_Message();
    return { g, drawn };
}

// A plugin loaded before RPGMrt's later entry: at Scene_Boot.start it
// resolves escape codes, directly and through a helper
// with a window of its own, and compares the results with fixed values.
function installBootPlugin(g) {
    const seen = {};
    const helper = {
        resolveCodes(text) {
            if (!this._window) { this._window = new g.Window_Base(); }
            return this._window.convertEscapeCharacters(text);
        },
    };
    // A plugin that resolves escape codes in an item's name as it is drawn
    // and keeps the result in the database object; event scripts later find
    // the item by its name.
    const drawItemName = g.Window_Base.prototype.drawItemName;
    g.Window_Base.prototype.drawItemName = function (item) {
        if (item) { item.name = this.convertEscapeCharacters(item.name); }
        drawItemName.call(this, item);
    };
    const start = g.Scene_Boot.prototype.start;
    g.Scene_Boot.prototype.start = function () {
        start.apply(this, arguments);
        const direct = (text) => g.Window_Base.prototype.convertEscapeCharacters.call(this, text);
        seen.directName = direct("\\N[1]");
        seen.helperName = helper.resolveCodes("\\N[1]");
        seen.directLine = direct("体力を回復する");
        seen.helperLine = helper.resolveCodes("体力を回復する");
        seen.helperTerm = helper.resolveCodes("所持数");
        seen.mixed = helper.resolveCodes("\\N[1]\n体力を回復する");
        // The plugin's own logic: a branch taken only on the original.
        seen.branch = seen.helperName === "ハロルド" && seen.directLine === "体力を回復する" &&
            seen.helperTerm === "所持数" ? "original" : "changed";
    };
    return seen;
}

function boot(kind, mode) {
    const engine = makeEngine(kind);
    const seen = installBootPlugin(engine.g);
    const queued = [];
    const state = LT.installEarly(engine.g, translation(), sourceRanges, () => {}, mode === "draw_time" ? {
        drawTime: true,
        read: (key) => (files[key] === undefined ? null : files[key]),
        schedule: (fn) => queued.push(fn),
    } : {});
    state.late();
    engine.g.DataManager.loadDataFile("$dataItems", "Items.json");
    engine.g.DataManager.loadDataFile("$dataMap", "Map001.json");
    while (queued.length) { queued.shift()(); }
    return { ...engine, seen };
}

for (const kind of ["MV", "MZ"]) {
    for (const mode of ["draw_time", "load_time"]) {
        const at = `${kind} ${mode}`;
        const { g, drawn, seen } = boot(kind, mode);
        new g.Scene_Boot().start();
        // ---- The plugin at boot gets what the engine returns ----
        assert.equal(seen.directName, "ハロルド", at);
        assert.equal(seen.helperName, "ハロルド", at);
        assert.equal(seen.directLine, "体力を回復する", at);
        assert.equal(seen.helperLine, "体力を回復する", at);
        assert.equal(seen.helperTerm, "所持数", at);
        assert.equal(seen.mixed, "ハロルド\n体力を回復する", at);
        assert.equal(seen.branch, "original", at);
        assert.equal(g.$gameMessage.allText(), "", at);
        assert.equal(drawn.length, 0, `${at}: nothing was drawn at boot`);

        // ---- The same strings drawn in a window come out translated ----
        const win = new g.Window_Base();
        win.drawTextEx("\\N[1]");
        win.drawTextEx("所持数");
        assert.deepEqual(drawn.slice(-2), ["Harold", "Owned"], at);
        if (mode === "draw_time") {
            win.drawTextEx("体力を回復する");
            assert.equal(drawn[drawn.length - 1], "Restores health.", at);
        }
        if (kind === "MZ") { assert.equal(win.textSizeEx("\\N[1]").width, "Harold".length, at); }
        // And still original when the game converts again after drawing.
        assert.equal(g.Window_Base.prototype.convertEscapeCharacters.call(win, "\\N[1]"), "ハロルド", at);

        // ---- Game_Message.allText(): original outside the message window ----
        g.$gameMessage.clear();
        const interpreter = new g.Game_Interpreter();
        g.$gameMap = { _interpreter: interpreter };
        interpreter.setup(g.$dataMap.events[1].pages[0].list);
        interpreter.command101();
        const inMemory = mode === "draw_time" ? "\\N[1]：ようこそ。" : "\\N[1]: Welcome.";
        // Draw-time memory keeps the original; load-time translated it as it
        // loaded, by design. Either way the read is the engine's own value.
        assert.equal(g.$gameMessage.allText(), inMemory, at);
        assert.equal(g.$gameMessage.allText(), g.$gameMessage._texts.join("\n"), at);
        const message = new g.Window_Message();
        message.startMessage();
        assert.equal(message.shown, "Harold: Welcome.", at);
        // A plugin reading the message while it is on screen still sees the engine's value.
        assert.equal(g.$gameMessage.allText(), inMemory, at);
        assert.equal(win.convertEscapeCharacters(g.$gameMessage.allText()),
            mode === "draw_time" ? "ハロルド：ようこそ。" : "ハロルド: Welcome.", at);

        // ---- Windows keep the text the game gave them ----
        const help = new g.Window_Help();
        help.setText(g.$dataItems[1].description);
        assert.equal(drawn[drawn.length - 1], "Restores health.", at);
        assert.equal(help._text, g.$dataItems[1].description, at);
        const log = new g.Window_BattleLog();
        log.addText("\\N[1]");
        assert.equal(drawn[drawn.length - 1], "Harold", at);
        assert.deepEqual(log._lines, ["\\N[1]"], at);
        // ---- A plugin keeping what it converts while a list is drawn ----
        new g.Window_ItemList([g.$dataItems[1]]).refresh();
        // The same list started by a message window (an item choice).
        new g.Window_Message().startItemChoice([g.$dataItems[1]]);
        assert.equal(drawn[drawn.length - 1], "Potion", `${at}: the item list is drawn translated`);
        assert.equal(g.$dataItems[1].name, "ポーション", `${at}: the name the plugin kept is the engine's`);
        assert.equal(g.$dataItems.findIndex((item) => item && item.name === "ポーション"), 1,
            `${at}: a lookup by the original name still finds the item`);
        // Data and labels in memory as the mode leaves them.
        assert.equal(g.$dataItems[1].name, "ポーション", at);
        assert.equal(g.$dataItems[1].description, mode === "draw_time" ? "体力を回復する" : "Restores health.", at);
    }
}

console.log("display context fixtures ok");
