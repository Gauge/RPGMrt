// A dialogue plugin that took over Game_Interpreter.prototype.command101
// checks, when the game objects are created, that the engine still runs
// its own function, and alerts when it does not. RPGMrt replaces no
// interpreter command: in every mode the plugin finds its own function,
// and draw-time still answers a message and its choices by the location
// the running interpreter shows (the map's, the troop's, a common event's
// or a child interpreter's). Synthetic text only.
"use strict";
const assert = require("node:assert/strict");
const path = require("node:path");

globalThis.__rpgmrtLoadTimeTest = true;
const LT = require(path.join(__dirname, "..", "assets", "RPGMrtLoadTime.js"));

const sourceRanges = [[0x3041, 0x3096], [0x30a1, 0x30fa], [0x4e00, 0x9fff]];
const line = (text) => ({ code: 401, indent: 0, parameters: [text] });
const say = () => ({ code: 101, indent: 0, parameters: ["", 0, 0, 2, ""] });
const ask = (choices) => ({ code: 102, indent: 0, parameters: [choices, 1, 0, 2, 0] });
const end = () => ({ code: 0, indent: 0, parameters: [] });
// Two events show the same block and choices; their answers differ, so
// only the location tells them apart.
const original = () => ({
    displayName: "",
    events: [null,
        { pages: [{ list: [say(), line("ようこそ。"), ask(["はい", "いいえ"]), end()] }] },
        { pages: [{ list: [say(), line("ようこそ。"), ask(["はい", "いいえ"]), end()] }] },
        { pages: [{ list: [{ code: 105, indent: 0, parameters: [2, false] },
            { code: 405, indent: 0, parameters: ["遠い昔。"] }, end()] }] },
    ],
});
const listOf = (map, event) => map.events[event].pages[0].list;
const replaceBlock = (event, text, choices) => ({
    op: "splice", at: `/events/${event}/pages/0/list`, index: 0, remove: 3,
    was: LT.wasHash(listOf(original(), event)), insert: [say(), line(text), ask(choices)],
});
const translation = () => ({
    v: 1,
    files: {
        "data/Map001.json": [
            replaceBlock(1, "Welcome.", ["Yes", "No"]),
            replaceBlock(2, "Welcome back.", ["Sure", "Nope"]),
            { op: "set", at: "/events/3/pages/0/list/1/parameters/0", was: LT.wasHash("遠い昔。"), to: "Long ago." },
        ],
    },
    labels: {},
});
const files = { "data/Map001.json": JSON.stringify(original()) };

function makeEngine(kind) {
    const g = { alerts: [] };
    g.alert = (text) => g.alerts.push(String(text));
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
        createGameObjects() {},
    };
    class Game_Message {
        constructor() { this.clear(); }
        clear() { this._texts = []; this._choices = []; this._speakerName = ""; }
        add(text) { this._texts.push(text); }
        setChoices(choices) { this._choices = choices; }
        speakerName() { return this._speakerName; }
        choices() { return this._choices; }
        allText() { return this._texts.join("\n"); }
    }
    // The engine's interpreter: a command runs, then the index moves past
    // it (MZ passes the parameters; MV reads `_params`).
    class Game_Interpreter {
        setup(list) { this._list = list; this._index = 0; this._childInterpreter = null; }
        currentCommand() { return this._list[this._index]; }
        nextEventCode() { const next = this._list[this._index + 1]; return next ? next.code : 0; }
        executeCommand() {
            const command = this.currentCommand();
            this._params = command.parameters;
            const method = this["command" + command.code];
            const result = method ? (kind === "MZ" ? method.call(this, command.parameters) : method.call(this)) : true;
            this._index++;
            return result;
        }
        command101() {
            while (this.nextEventCode() === 401) {
                this._index++;
                g.$gameMessage.add(this.currentCommand().parameters[0]);
            }
            if (this.nextEventCode() === 102) {
                this._index++;
                this.setupChoices(this.currentCommand().parameters);
            }
            return true;
        }
        command102(params) { this.setupChoices(kind === "MZ" ? params : this._params); return true; }
        setupChoices(params) { g.$gameMessage.setChoices(params[0].slice()); }
        command105() {
            while (this.nextEventCode() === 405) {
                this._index++;
                g.$gameMessage.add(this.currentCommand().parameters[0]);
            }
            return true;
        }
    }
    class Bitmap {
        constructor() { this.drawn = []; }
        drawText(text) { this.drawn.push(text); }
    }
    class Window_Base {
        constructor() { this.contents = new Bitmap(); }
        convertEscapeCharacters(text) { return text.replace(/\\/g, "\x1b"); }
        drawText(text) { this.contents.drawText(text); }
        drawTextEx(text) { this.contents.drawText(this.convertEscapeCharacters(text)); }
    }
    class Window_Message extends Window_Base {
        startMessage() { this.shown = this.convertEscapeCharacters(g.$gameMessage.allText()); }
    }
    class Window_ScrollText extends Window_Base {
        startMessage() { this.shown = this.convertEscapeCharacters(g.$gameMessage.allText()); }
    }
    class Window_ChoiceList extends Window_Base {
        start() {
            this.items = g.$gameMessage.choices().slice();
            this.items.forEach((_, index) => this.drawItem(index));
        }
        drawItem(index) { this.drawTextEx(this.items[index]); }
    }
    Object.assign(g, { Game_Message, Game_Interpreter, Bitmap, Window_Base, Window_Message, Window_ScrollText,
                       Window_ChoiceList });
    g.$gameMessage = new Game_Message();
    return g;
}

// A dialogue plugin loaded before RPGMrt: it owns the message command and
// checks the engine still runs it whenever the game objects are created
// (a new game and a loaded save).
function installDialoguePlugin(g) {
    const engineCommand = g.Game_Interpreter.prototype.command101;
    const own = function () { return engineCommand.apply(this, arguments); };
    g.Game_Interpreter.prototype.command101 = own;
    const plugin = { ownCommand101: own };
    const create = g.DataManager.createGameObjects;
    g.DataManager.createGameObjects = function () {
        create.apply(this, arguments);
        if (g.Game_Interpreter.prototype.command101 !== plugin.ownCommand101) {
            g.alert("the message command was replaced");
        }
    };
    return plugin;
}

function boot(kind, mode) {
    const g = makeEngine(kind);
    const plugin = installDialoguePlugin(g);
    const proto = g.Game_Interpreter.prototype;
    const before = { command101: proto.command101, command102: proto.command102, command105: proto.command105,
                     setupChoices: proto.setupChoices, executeCommand: proto.executeCommand };
    if (mode !== "injected") {
        const queued = [];
        const state = LT.installEarly(g, translation(), sourceRanges, () => {}, mode === "draw_time" ? {
            drawTime: true,
            read: (key) => (files[key] === undefined ? null : files[key]),
            schedule: (fn) => queued.push(fn),
        } : {});
        state.late();
        g.DataManager.loadDataFile("$dataMap", "Map001.json");
        while (queued.length) { queued.shift()(); }
    } else {
        g.DataManager.loadDataFile("$dataMap", "Map001.json");
    }
    return { g, plugin, before };
}

// Runs an interpreter's commands until it shows text, as the engine does.
function runUntilShown(g, interpreter) {
    g.$gameMessage.clear();
    while (interpreter._index < interpreter._list.length) {
        const code = interpreter.currentCommand().code;
        interpreter.executeCommand();
        if (code === 101 || code === 105 || code === 102) { return; }
    }
}

function show(g, interpreter) {
    runUntilShown(g, interpreter);
    const message = new g.Window_Message();
    message.startMessage();
    const choices = new g.Window_ChoiceList();
    choices.start();
    assert.deepEqual(choices.items, g.$gameMessage.choices());
    return { text: message.shown, choices: choices.contents.drawn };
}

for (const kind of ["MV", "MZ"]) {
    for (const mode of ["injected", "load_time", "draw_time"]) {
        const at = `${kind} ${mode}`;
        const { g, plugin, before } = boot(kind, mode);

        // ---- No alert: a new game and a loaded save ----
        g.DataManager.createGameObjects();
        g.DataManager.createGameObjects();
        assert.deepEqual(g.alerts, [], at);
        const proto = g.Game_Interpreter.prototype;
        assert.equal(proto.command101, plugin.ownCommand101, at);
        Object.keys(before).forEach((name) => assert.equal(proto[name], before[name], `${at}: ${name}`));
        if (mode !== "draw_time") { continue; }

        // ---- Draw-time answers by the running interpreter's location ----
        const mapInterpreter = new g.Game_Interpreter();
        g.$gameMap = { _interpreter: mapInterpreter, _commonEvents: [], _events: [] };
        mapInterpreter.setup(listOf(g.$dataMap, 1));
        assert.deepEqual(show(g, mapInterpreter), { text: "Welcome.", choices: ["Yes", "No"] }, at);
        mapInterpreter.setup(listOf(g.$dataMap, 2));
        assert.deepEqual(show(g, mapInterpreter), { text: "Welcome back.", choices: ["Sure", "Nope"] }, at);
        // The game's own reads see the original.
        assert.equal(g.$gameMessage.allText(), "ようこそ。", at);
        assert.deepEqual(g.$gameMessage.choices(), ["はい", "いいえ"], at);

        // A child interpreter (a called common event) shows the message.
        const child = new g.Game_Interpreter();
        child.setup(listOf(g.$dataMap, 1));
        mapInterpreter.setup([{ code: 117, indent: 0, parameters: [1] }, end()]);
        mapInterpreter._childInterpreter = child;
        assert.deepEqual(show(g, child), { text: "Welcome.", choices: ["Yes", "No"] }, at);

        // A parallel common event, and the troop's interpreter in battle.
        mapInterpreter.setup([end()]);
        const common = new g.Game_Interpreter();
        common.setup(listOf(g.$dataMap, 2));
        g.$gameMap._commonEvents = [null, { _interpreter: common }];
        assert.deepEqual(show(g, common), { text: "Welcome back.", choices: ["Sure", "Nope"] }, at);
        g.$gameMap._commonEvents = [];
        const troop = new g.Game_Interpreter();
        troop.setup(listOf(g.$dataMap, 1));
        g.$gameTroop = { _interpreter: troop };
        assert.deepEqual(show(g, troop), { text: "Welcome.", choices: ["Yes", "No"] }, at);
        g.$gameTroop = { _interpreter: null };

        // Choices shown on their own, after the message closed.
        mapInterpreter.setup(listOf(g.$dataMap, 2));
        mapInterpreter._index = 2;
        assert.deepEqual(show(g, mapInterpreter).choices, ["Sure", "Nope"], at);

        // Scrolling text.
        mapInterpreter.setup(listOf(g.$dataMap, 3));
        runUntilShown(g, mapInterpreter);
        const scroll = new g.Window_ScrollText();
        scroll.startMessage();
        assert.equal(scroll.shown, "Long ago.", at);

        // No running interpreter: the text still has an answer.
        g.$gameMap = undefined;
        g.$gameMessage.clear();
        g.$gameMessage.add("ようこそ。");
        const message = new g.Window_Message();
        message.startMessage();
        assert.ok(message.shown === "Welcome." || message.shown === "Welcome back.", at);

        // Still no alert after all that.
        g.DataManager.createGameObjects();
        assert.deepEqual(g.alerts, [], at);
    }
}

console.log("interpreter identity fixtures ok");
