// Draw-time translation ("translate on screen only"): nothing the game holds
// changes (data objects, plugin parameters, plugin text files), and every
// answer is applied where text reaches the screen: messages by the location
// the running interpreter shows, choices, the name box, scrolling text, help text,
// battle log templates with their label slots, plain draws, canvas text, and
// live answers. An original with different answers by location is drawn by
// location and otherwise with its most common answer, and is logged.
"use strict";
const assert = require("node:assert/strict");
const path = require("node:path");

globalThis.__rpgmrtLoadTimeTest = true;
const LT = require(path.join(__dirname, "..", "assets", "RPGMrtLoadTime.js"));

const sourceRanges = [[0x3041, 0x3096], [0x30a1, 0x30fa], [0x4e00, 0x9fff]];
const line = (text) => ({ code: 401, indent: 0, parameters: [text] });
const say = (speaker) => ({ code: 101, indent: 0, parameters: ["", 0, 0, 2, speaker] });
const end = () => ({ code: 0, indent: 0, parameters: [] });

// Two events show the same block; their answers differ.
const mapOriginal = () => ({
    displayName: "",
    events: [null,
        { pages: [{ list: [say("案内人"), line("ようこそ。"), line("北へ進め。"),
            { code: 102, indent: 0, parameters: [["はい", "いいえ"], 1, 0, 2, 0] },
            { code: 355, indent: 0, parameters: ["$gameVariables.setValue(1, '秘密の扉');"] },
            end()] }] },
        { pages: [{ list: [say(""), line("ようこそ。"), line("北へ進め。"), end()] }] },
        { pages: [{ list: [say(""), line("ようこそ。"), line("北へ進め。"), end()] }] },
        { pages: [{ list: [{ code: 105, indent: 0, parameters: [2, false] },
            { code: 405, indent: 0, parameters: ["遠い昔、"] }, { code: 405, indent: 0, parameters: ["王国があった。"] },
            end()] }] },
        { pages: [{ list: [say(""), line("おはよう。"),
            { code: 102, indent: 0, parameters: [["はい", "はい"], 1, 0, 2, 0] }, end()] }] },
    ],
});
const listOf = (map, event) => map.events[event].pages[0].list;
const blockOps = (event, lines) => {
    const list = listOf(mapOriginal(), event);
    return { op: "splice", at: `/events/${event}/pages/0/list`, index: 1, remove: 2,
             was: LT.wasHash(list), insert: lines.map(line) };
};
const items = [null,
    { id: 1, name: "ポーション", description: "体力を回復する", note: "<説明:小さな瓶>" },
    { id: 2, name: "エーテル", description: "魔力を回復する", note: "" }];
const skills = [null, { id: 1, name: "ファイア", message1: "は%1を唱えた！", message2: "", description: "" }];
const system = { gameTitle: "冒険", terms: { messages: { obtainItem: "%1を手に入れた！", possession: "所持数" },
                 commands: ["戦う"] } };
const csv = "id,text\n1,\"町に着いた\"\n";
const cellStart = csv.indexOf("\"町");
const cellEnd = csv.lastIndexOf("\"") + 1;

const translation = () => ({
    v: 1,
    files: {
        "data/Map001.json": [
            // The first event: the speaker, the block re-wrapped onto three
            // lines, the choices and a string literal in a Script command.
            { op: "splice", at: "/events/1/pages/0/list", index: 0, remove: 5,
              was: LT.wasHash(listOf(mapOriginal(), 1)),
              insert: [say("Guide"), line("Welcome."), line("Head north,"), line("traveller."),
                       { code: 102, indent: 0, parameters: [["Yes, please", "No"], 1, 0, 2, 0] },
                       { code: 355, indent: 0, parameters: ["$gameVariables.setValue(1, 'Secret door');"] }] },
            blockOps(2, ["Welcome back.", "Go north."]),
            blockOps(3, ["Welcome back.", "Go north."]),
            { op: "splice", at: "/events/4/pages/0/list", index: 1, remove: 2,
              was: LT.wasHash(listOf(mapOriginal(), 4)),
              insert: [{ code: 405, indent: 0, parameters: ["Long ago"] },
                       { code: 405, indent: 0, parameters: ["there was a kingdom."] }] },
            { op: "splice", at: "/events/5/pages/0/list", index: 1, remove: 2,
              was: LT.wasHash(listOf(mapOriginal(), 5)),
              insert: [line("صباح الخير"),
                       { code: 102, indent: 0, parameters: [["First", "Second choice"], 1, 0, 2, 0] }] },
        ],
        "data/Items.json": [
            { op: "set", at: "/1/description", was: LT.wasHash("体力を回復する"), to: "Restores health." },
            { op: "set", at: "/1/note", was: LT.wasHash("<説明:小さな瓶>"), to: "<説明:A small bottle>" },
        ],
        "data/Skills.json": [
            { op: "set", at: "/1/message1", was: LT.wasHash("は%1を唱えた！"), to: " casts %1!" },
        ],
        "data/System.json": [
            { op: "set", at: "/terms/messages/obtainItem", was: LT.wasHash("%1を手に入れた！"), to: "Obtained %1!" },
            { op: "set", at: "/terms/messages/possession", was: LT.wasHash("所持数"), to: "Owned" },
        ],
        "data/text/places.csv": [
            { op: "cell", row: 1, col: 1, start: cellStart, end: cellEnd, bstart: 0, bend: 0,
              was: LT.wasHash(csv.slice(cellStart, cellEnd)), to: "\"Arrived in town\"" },
        ],
        "js/plugins.js": [
            { op: "param", plugin: "QuestLog", at: "/Title", was: LT.wasHash("冒険の記録をつける"),
              to: "Keep a record of the adventure" },
        ],
    },
    labels: {
        "ポーション": { to: "Potion", where: ["Items.json:/1/name"] },
        "ファイア": { to: "Fire", where: ["Skills.json:/1/name"] },
        "ハロルド": { to: "Harold", where: ["Actors.json:/1/name"] },
        "戦う": { to: "Fight", where: ["System.json:/terms/commands/0"] },
        "冒険": { to: "Adventure", where: ["System.json:/gameTitle"] },
    },
});

const files = {
    "data/Map001.json": JSON.stringify(mapOriginal()),
    "data/Items.json": JSON.stringify(items),
    "data/Skills.json": JSON.stringify(skills),
    "data/System.json": JSON.stringify(system),
    "data/text/places.csv": csv,
};

function makeEngine(kind) {
    const g = {};
    const drawn = [];
    const pluginParameters = { questlog: { Title: "冒険の記録をつける" } };
    g.PluginManager = { _parameters: pluginParameters };
    g.DataManager = {
        loadDataFile(name, src) {
            g[name] = null;
            if (kind === "MZ") {
                this.onXhrLoad({ status: 200, responseText: files["data/" + src] }, name, src);
            } else {
                g[name] = JSON.parse(files["data/" + src]);
                this.onLoad(g[name]);
            }
        },
        onXhrLoad(xhr, name) {
            g[name] = JSON.parse(xhr.responseText);
            this.onLoad(g[name]);
        },
        onLoad() {},
    };
    class Game_Message {
        constructor() { this.clear(); }
        clear() { this._texts = []; this._choices = []; this._speakerName = ""; }
        add(text) { this._texts.push(text); }
        setChoices(choices) { this._choices = choices; }
        setSpeakerName(name) { this._speakerName = name; }
        speakerName() { return this._speakerName; }
        choices() { return this._choices; }
        allText() { return this._texts.join("\n"); }
    }
    g.Game_Message = Game_Message;
    g.$gameMessage = new Game_Message();
    class Game_Interpreter {
        setup(list) { this._list = list; this._index = 0; }
        command101() {
            const params = this._list[this._index].parameters;
            g.$gameMessage.setSpeakerName(params[4] || "");
            while (this._list[this._index + 1] && this._list[this._index + 1].code === 401) {
                this._index++;
                g.$gameMessage.add(this._list[this._index].parameters[0]);
            }
            if (this._list[this._index + 1] && this._list[this._index + 1].code === 102) {
                this._index++;
                this.setupChoices(this._list[this._index].parameters);
            }
            return true;
        }
        setupChoices(params) { g.$gameMessage.setChoices(params[0].slice()); }
        command105() {
            while (this._list[this._index + 1] && this._list[this._index + 1].code === 405) {
                this._index++;
                g.$gameMessage.add(this._list[this._index].parameters[0]);
            }
            return true;
        }
    }
    g.Game_Interpreter = Game_Interpreter;
    const actors = { 1: "ハロルド" };
    class Bitmap { drawText(text) { drawn.push(text); } }
    g.Bitmap = Bitmap;
    class Window_Base {
        constructor() { this.contents = new Bitmap(); }
        convertEscapeCharacters(text) {
            return text.replace(/\\/g, "\x1b").replace(/\x1bN\[(\d+)\]/g, (_, id) => actors[id]);
        }
        drawText(text) { this.contents.drawText(text); }
        drawTextEx(text) { const converted = this.convertEscapeCharacters(text); this.contents.drawText(converted); }
        createTextState(text) {
            return { rtl: /[\u0600-\u06ff]/.test(text), text: this.convertEscapeCharacters(text) };
        }
        textSizeEx(text) { return { width: this.createTextState(text).text.length }; }
        textWidthEx(text) { return this.convertEscapeCharacters(text).length; }
    }
    class Window_NameBox extends Window_Base {
        setName(name) { this._name = name; }
        start() {
            this.width = kind === "MZ" ? this.textSizeEx(this._name).width : this.textWidthEx(this._name);
            this.drawTextEx(this._name);
        }
    }
    class Window_Message extends Window_Base {
        startMessage() {
            const text = g.$gameMessage.allText();
            this.textState = kind === "MZ" ? this.createTextState(text) : null;
            this.shown = this.textState ? this.textState.text : this.convertEscapeCharacters(text);
            this.nameBox = new Window_NameBox();
            this.nameBox.setName(g.$gameMessage.speakerName());
            this.nameBox.start();
        }
    }
    class Window_ScrollText extends Window_Base {
        startMessage() { this.shown = this.convertEscapeCharacters(g.$gameMessage.allText()); }
    }
    class Window_ChoiceList extends Window_Base {
        start() {
            this.width = this.maxChoiceWidth();
            this.makeCommandList();
            this.items.forEach((_, index) => this.drawItem(index));
        }
        maxChoiceWidth() {
            return Math.max(...g.$gameMessage.choices().map(choice =>
                kind === "MZ" ? this.textSizeEx(choice).width : this.textWidthEx(choice)));
        }
        makeCommandList() { this.items = g.$gameMessage.choices().slice(); }
        drawItem(index) { this.drawTextEx(this.items[index]); }
    }
    class Window_Help extends Window_Base {
        setText(text) { this._text = text; this.drawTextEx(text); }
    }
    class Window_BattleLog extends Window_Base {
        constructor() { super(); this._lines = []; }
        addText(text) { this._lines.push(text); this.drawTextEx(text); }
    }
    Object.assign(g, { Window_Base, Window_Message, Window_NameBox, Window_ScrollText, Window_ChoiceList, Window_Help,
                       Window_BattleLog });
    class Context { fillText(text) { drawn.push("canvas:" + text); } }
    g.CanvasRenderingContext2D = Context;
    return { g, drawn, pluginParameters };
}

function boot(kind) {
    const engine = makeEngine(kind);
    const { g } = engine;
    const reads = {};
    const messageStart = g.Window_Message.prototype.startMessage;
    g.Window_Message.prototype.startMessage = function () {
        reads.text = g.$gameMessage.allText();
        reads.speaker = g.$gameMessage.speakerName();
        return messageStart.apply(this, arguments);
    };
    const choicesStart = g.Window_ChoiceList.prototype.start;
    g.Window_ChoiceList.prototype.start = function () {
        reads.choices = g.$gameMessage.choices();
        return choicesStart.apply(this, arguments);
    };
    const getters = ["allText", "choices", "speakerName"].map(name => g.Game_Message.prototype[name]);
    const log = [];
    const queued = [];
    const state = LT.installEarly(engine.g, translation(), sourceRanges, (row) => log.push(row), {
        drawTime: true,
        read: (key) => (files[key] === undefined ? null : files[key]),
        schedule: (fn) => queued.push(fn),
    });
    state.late();
    const settle = () => { while (queued.length) { queued.shift()(); } };
    return { ...engine, log, state, settle, reads, getters };
}

for (const kind of ["MV", "MZ"]) {
    const { g, drawn, pluginParameters, log, state, settle, reads, getters } = boot(kind);
    // ---- Nothing in memory changes ----
    g.DataManager.loadDataFile("$dataItems", "Items.json");
    g.DataManager.loadDataFile("$dataSkills", "Skills.json");
    g.DataManager.loadDataFile("$dataSystem", "System.json");
    g.DataManager.loadDataFile("$dataMap", "Map001.json");
    settle();
    assert.equal(JSON.stringify(g.$dataMap), files["data/Map001.json"], kind);
    assert.equal(JSON.stringify(g.$dataItems), files["data/Items.json"], kind);
    assert.equal(JSON.stringify(g.$dataSkills), files["data/Skills.json"], kind);
    assert.equal(JSON.stringify(g.$dataSystem), files["data/System.json"], kind);
    assert.deepEqual(pluginParameters, { questlog: { Title: "冒険の記録をつける" } }, kind);
    assert.deepEqual(log.filter((row) => row.kind === "mismatch"), [], kind);

    // ---- Messages, by the location the interpreter shows ----
    const message = new g.Window_Message();
    const choices = new g.Window_ChoiceList();
    const run = (event) => {
        g.$gameMessage.clear();
        const interpreter = new g.Game_Interpreter();
        g.$gameMap = { _interpreter: interpreter };
        interpreter.setup(listOf(g.$dataMap, event));
        interpreter.command101();
        message.startMessage();
        return message.shown;
    };
    assert.equal(run(1), "Welcome.\nHead north,\ntraveller.", kind);
    assert.equal(drawn.at(-1), "Guide", kind);
    assert.equal(message.nameBox.width, "Guide".length, kind);
    choices.start();
    assert.deepEqual(reads, {
        text: "ようこそ。\n北へ進め。", choices: ["はい", "いいえ"], speaker: "案内人",
    }, `${kind}: plugin aliases read authored message state during display`);
    assert.deepEqual(["allText", "choices", "speakerName"].map(name => g.Game_Message.prototype[name]),
        getters, `${kind}: engine getters retain their references`);
    assert.equal(reads.choices, g.$gameMessage.choices(), kind);
    assert.equal(message.nameBox._name, "案内人", kind);
    assert.deepEqual(choices.items, ["はい", "いいえ"], kind);
    assert.deepEqual(drawn.slice(-2), ["Yes, please", "No"], kind);
    assert.equal(choices.width, "Yes, please".length, kind);
    // The game's own reads outside the windows see the original.
    assert.equal(g.$gameMessage.allText(), "ようこそ。\n北へ進め。", kind);
    assert.deepEqual(g.$gameMessage.choices(), ["はい", "いいえ"], kind);
    assert.equal(g.$gameMessage.speakerName(), "案内人", kind);
    assert.equal(run(2), "Welcome back.\nGo north.", kind);
    // Without a location (a message a plugin adds), the most common answer.
    g.$gameMap = undefined;
    g.$gameMessage.clear();
    g.$gameMessage.add("ようこそ。");
    g.$gameMessage.add("北へ進め。");
    const unplaced = new g.Window_Message();
    unplaced.startMessage();
    assert.equal(unplaced.shown, "Welcome back.\nGo north.", kind);
    // Two blocks shown as one message: each block found.
    g.$gameMessage.clear();
    ["ようこそ。", "北へ進め。", "\\N[1]：遠い昔、"].forEach((text) => g.$gameMessage.add(text));
    unplaced.startMessage();
    assert.equal(unplaced.shown, "Welcome back.\nGo north.\nHarold：遠い昔、", kind);
    // The ambiguous block is in the local log, without its text.
    const ambiguous = log.filter((row) => row.kind === "ambiguous" && row.at === "/events/2/pages/0/list/0");
    assert.equal(ambiguous.length, 1, kind);
    assert.equal(ambiguous[0].file, "data/Map001.json", kind);
    assert.equal(ambiguous[0].answers, 2, kind);
    assert.equal(ambiguous[0].locations, 3, kind);
    assert.ok(!JSON.stringify(ambiguous).includes("ようこそ"), kind);

    // ---- Scrolling text ----
    g.$gameMessage.clear();
    const scroller = new g.Game_Interpreter();
    g.$gameMap = { _interpreter: scroller };
    scroller.setup(listOf(g.$dataMap, 4));
    scroller.command105();
    const scroll = new g.Window_ScrollText();
    scroll.startMessage();
    assert.equal(scroll.shown, "Long ago\nthere was a kingdom.", kind);

    // ---- Help, battle log templates, plain and canvas draws ----
    const help = new g.Window_Help();
    help.setText(g.$dataItems[1].description);
    assert.equal(drawn[drawn.length - 1], "Restores health.", kind);
    const battle = new g.Window_BattleLog();
    const obtain = g.$dataSystem.terms.messages.obtainItem.replace("%1", g.$dataItems[1].name);
    battle.addText(obtain);
    assert.equal(drawn[drawn.length - 1], "Obtained Potion!", kind);
    // MV prepends the subject to a skill's message.
    battle.addText("ハロルド" + g.$dataSkills[1].message1.replace("%1", g.$dataSkills[1].name));
    assert.equal(drawn[drawn.length - 1], "Harold casts Fire!", kind);
    // A slot that stays untranslated is not a match: the line is a miss.
    battle.addText("謎の男" + g.$dataSkills[1].message1.replace("%1", "ファイア"));
    assert.equal(drawn[drawn.length - 1], "謎の男はファイアを唱えた！", kind);
    const plain = new g.Window_Base();
    plain.drawText(g.$dataSystem.terms.messages.possession);
    plain.drawText(g.$dataSystem.terms.commands[0]);
    assert.deepEqual(drawn.slice(-2), ["Owned", "Fight"], kind);
    // A plugin parameter, a plugin text cell, a notetag value, a Script literal.
    plain.drawText("冒険の記録をつける");
    plain.drawText("町に着いた");
    plain.drawText("小さな瓶");
    plain.drawText("秘密の扉");
    assert.deepEqual(drawn.slice(-4), ["Keep a record of the adventure", "Arrived in town", "A small bottle",
                                       "Secret door"], kind);
    new g.CanvasRenderingContext2D().fillText("所持数", 0, 0);
    assert.equal(drawn[drawn.length - 1], "canvas:Owned", kind);
    // An unknown line is left as it is.
    plain.drawText("知らない文");
    assert.equal(drawn[drawn.length - 1], "知らない文", kind);
    const stats = state.display.stats();
    assert.equal(stats.blocks, 3, kind);
    assert.equal(stats.choices, 2, kind);
    assert.equal(stats.ambiguous, 2, kind);
    assert.equal(stats.pending, 0, kind);
    assert.equal(run(5), "صباح الخير", kind);
    if (kind === "MZ") assert.equal(message.textState.rtl, true, "MZ lays out the answer's direction");
    choices.start();
    assert.deepEqual(drawn.slice(-2), ["First", "Second choice"], kind);
    assert.equal(choices.width, "Second choice".length, kind);
    assert.deepEqual(choices.items, ["はい", "はい"], kind);
}

// ---- Live answers: a newer file is paired again; memory still original ----
{
    const { g, drawn, state, settle } = boot("MZ");
    g.DataManager.loadDataFile("$dataItems", "Items.json");
    g.DataManager.loadDataFile("$dataMap", "Map001.json");
    settle();
    const next = translation();
    next.live = { files: { "data/Items.json": [
        { op: "set", at: "/1/description", was: LT.wasHash("体力を回復する"), to: "Heals a little." },
        { op: "set", at: "/2/description", was: LT.wasHash("魔力を回復する"), to: "Restores mana." },
    ] }, labels: { "エーテル": { to: "Ether", where: ["Items.json:/2/name"] } } };
    const changed = state.update(next);
    settle();
    assert.equal(changed.ops, 1);
    assert.equal(changed.labels, 1);
    const plain = new g.Window_Base();
    plain.drawText(g.$dataItems[1].description);
    plain.drawText(g.$dataItems[2].description);
    plain.drawText(g.$dataItems[2].name);
    assert.deepEqual(drawn.slice(-3), ["Heals a little.", "Restores mana.", "Ether"]);
    assert.equal(JSON.stringify(g.$dataItems), files["data/Items.json"]);
    // The map's locations still answer after the refresh.
    g.$gameMessage.clear();
    const interpreter = new g.Game_Interpreter();
    g.$gameMap = { _interpreter: interpreter };
    interpreter.setup(listOf(g.$dataMap, 1));
    interpreter.command101();
    const message = new g.Window_Message();
    message.startMessage();
    assert.equal(message.shown, "Welcome.\nHead north,\ntraveller.");
}

// ---- Pieces ----
assert.deepEqual(LT.literalsOf("a('x\\'y', \"z\\n\") + `w`"), ["x'y", "z\n", "w"]);
assert.deepEqual(LT.unitsOf([say(""), line("a"), line("b"), end()]).map((unit) => [unit.code, unit.lines.length]),
    [[101, 2], [0, 0]]);

console.log("draw-time runtime fixtures ok");
