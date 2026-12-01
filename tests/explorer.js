// Synthetic MV/MZ scene, window, transfer, event and interpreter interfaces.
"use strict";
const assert = require("node:assert/strict");
const {readFileSync} = require("node:fs");
const {runInNewContext} = require("node:vm");
const explorerPath = require.resolve("../assets/RPGMrtExplorer.js");
const makeDriver = require(explorerPath);

function fixture(seed = 7, steps = 20, budgets = {}) {
    let clock = 0;
    const records = [];
    const transfers = [];
    const menu = [];
    const common = [];
    const stuckList = [{code: 112}, {code: 413}];
    const ordinaryList = [{code: 101}, {code: 0}];
    const commonList = [{code: 101}, {code: 0}];
    let map = 1;
    let pending = 0;
    let chosen;
    let running = false;
    let starting = null;
    const interpreter = {
        _list: null,
        _index: 0,
        currentCommand() { return this._list?.[this._index]; },
        clear() { this._list = null; running = false; },
        setup(list) { this._list = list; this._index = 0; running = true; },
        setupReservedCommonEvent() {
            if (common.shift() === 5) this.setup(commonList);
        },
    };
    function event(id, list) {
        return {
            _pageIndex: 0,
            eventId: () => id,
            event: () => global.$dataMap?.events[id],
            page: () => ({}),
            list: () => list,
            start() { starting = this; },
            clearStartingFlag() { if (starting === this) starting = null; },
        };
    }
    const maps = [[event(1, stuckList), event(2, ordinaryList)], []];
    global.window = global;
    global.Scene_Map = class Scene_Map {
        isStarted() { return true; }
        callMenu() { SceneManager.push(Scene_Menu); }
    };
    global.Scene_Title = class Scene_Title {
        constructor() {
            this._commandWindow = {
                _list: [{enabled: true, symbol: "start_game"}],
                isHandled: () => true,
                select: i => assert.equal(i, 0),
                callHandler(symbol) {
                    assert.equal(symbol, "start_game");
                    SceneManager.goto(Scene_Map);
                },
            };
        }
        isStarted() { return true; }
        commandNewGame() { assert.fail("custom title handler should win"); }
    };
    class CustomScene {
        isStarted() { return true; }
    }
    global.Scene_Menu = class Scene_Menu {
        constructor() {
            this._commandWindow = {
                _list: [{symbol: "custom", enabled: true}],
                _handlers: {custom: this.openCustom.bind(this)},
                callHandler(name) { this._handlers[name](); },
                select: index => assert.equal(index, 0),
            };
        }
        isStarted() { return true; }
        openCustom() { SceneManager.push(CustomScene); }
    };
    global.SceneManager = {
        _scene: new Scene_Title(),
        _stack: [],
        isSceneChanging() { return !!this._next; },
        goto(scene) { this._next = scene; },
        changeScene() {
            if (this._next) {
                this._scene = new this._next();
                this._next = null;
            }
        },
        push(scene) {
            this._stack.push(this._scene.constructor);
            menu.push(scene.name);
            this.goto(scene);
        },
        pop() { this.goto(this._stack.pop()); },
        clearStack() { this._stack.length = 0; },
    };
    global.$dataMapInfos = [null, {id: 1}, {id: 2}];
    global.$dataCommonEvents = [null, {id: 5, list: commonList}];
    global.$gameParty = {members: () => []};
    global.$gameMap = {
        _interpreter: interpreter,
        mapId: () => map,
        events: () => maps[map - 1],
        event: id => maps[map - 1].filter(event => event.eventId() === id)[0],
        isEventRunning: () => running,
        setupStartingMapEvent() {
            if (starting) {
                interpreter.setup(starting.list());
                starting.clearStartingFlag();
            }
        },
    };
    global.$gamePlayer = {
        isTransferring: () => pending !== 0,
        clearTransferInfo() { pending = 0; },
        reserveTransfer(id) { pending = id; transfers.push(id); },
    };
    global.$gameMessage = {isBusy: () => false, clear() {}};
    global.$gameVariables = {value: () => 0};
    global.$gameTemp = {
        reserveCommonEvent(id) { common.push(id); },
        isCommonEventReserved: () => common.length > 0,
        retrieveCommonEvent() { return common.shift(); },
    };
    let flushed = 0;
    global.RPGMrtObserve = {flush(force) { assert.equal(force, true); flushed++; }};
    const run = makeDriver(
        {seed, steps, totalMs: 16_000, mapMs: 4000, eventMs: 3000, stallMs: 1000, bootMs: 4000, ...budgets},
        (kind, message, context) => records.push({kind, message, context}),
        () => clock,
    );
    return {
        run, records, transfers, menu, interpreter, stuckList, maps, event, ordinaryList,
        flushes: () => flushed,
        choice: () => chosen,
        advance(ms, tick = true) {
            clock += ms;
            if (tick) {
                run.step();
                SceneManager.changeScene();
            }
        },
        chooseWindow() {
            SceneManager._scene._choiceListWindow = {
                active: true,
                isOpen: () => true,
                maxItems: () => 4,
                select(index) { chosen = index; },
                processOk() { this.active = false; },
            };
        },
        frame() {
            if (pending) {
                map = pending;
                pending = 0;
                SceneManager.goto(Scene_Map);
            }
            SceneManager.changeScene();
            if (running && run.observeCommand(interpreter) && interpreter._list !== stuckList) {
                interpreter._index++;
                if (!interpreter.currentCommand()) interpreter.clear();
            }
            clock += 110;
            run.step();
        },
    };
}

{
    const f = fixture();
    assert.equal(f.run.observeCommand({
        currentCommand() { assert.fail("no inspection outside an active operation"); },
    }), true);
    const message = {pause: false};
    assert.equal(f.run.advanceMessage(message), false);
    message.pause = true;
    assert.equal(f.run.advanceMessage(message), false);
    f.advance(219, false);
    assert.equal(f.run.advanceMessage(message), false);
    f.advance(1, false);
    assert.equal(f.run.advanceMessage(message), true);
    assert.equal(f.flushes(), 1, "monitor flushes the page before the engine clears it");
    f.advance(300); // Dispatch the custom title command.
    f.chooseWindow();
    f.advance(230);
    assert.equal(f.choice(), 0, "seed controls the actual engine choice index");
}

{
    const first = fixture().run;
    const choices = Array.from({length: 12}, () => first.choose(2));
    const second = fixture().run;
    assert.deepEqual(choices, Array.from({length: 12}, () => second.choose(2)));
    assert.equal(new Set(choices).size, 2, "visits sample more than one branch");
}

for (const [cap, reason] of [[20, "Interpreter stalled"], [3, "Interpreter step cap"]]) {
    const f = fixture(7, cap);
    for (let i = 0; i < 100 && f.run.running(); i++) f.frame();
    assert.ok(f.records.some(row => row.kind === "explore-common" && row.context.common === 5));
    assert.ok(f.records.some(row => row.kind === "explore-map" && row.context.map === 2));
    assert.ok(f.records.some(row => row.kind === "explore-error" && row.message === reason &&
        row.context.event === 1));
    assert.ok(f.records.some(row => row.kind === "explore-event" && row.context.event === 2));
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "completed"));
    assert.deepEqual(f.transfers, [2]);
    assert.deepEqual(f.menu, ["Scene_Menu", "CustomScene"]);
}

{
    const f = fixture();
    const nativeFind = Array.prototype.find;
    const nativeAssign = Object.assign;
    try {
        Array.prototype.find = undefined;
        Object.assign = undefined;
        for (let i = 0; i < 100 && f.run.running(); i++) f.frame();
    } finally {
        Array.prototype.find = nativeFind;
        Object.assign = nativeAssign;
    }
    assert.ok(f.records.some(row => row.kind === "explore-title"));
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2));
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "completed"));
}

{
    const f = fixture();
    f.stuckList[0] = {code: 201, parameters: [1, 3, 4, 5, 2, 0]};
    for (let i = 0; i < 100 && f.run.running(); i++) f.frame();
    assert.ok(f.records.some(row => row.kind === "explore-error" &&
        row.message === "Transfer target is unset or invalid in the sampled event state" &&
        row.context.event === 1));
    assert.ok(f.records.some(row => row.kind === "explore-event" && row.context.event === 2));
    assert.deepEqual(f.transfers, [2], "no transfer is reserved with the unset map ID");
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "completed"));
}

{
    const f = fixture();
    for (let i = 0; i < 80 && !f.records.some(row => row.kind === "explore-map-sweep"); i++) {
        f.frame();
    }
    f.run.update(() => { throw ["LoadError", "img/parallaxes/fixture.png"]; }, SceneManager, []);
    for (let i = 0; i < 80 && f.run.running(); i++) f.frame();
    assert.ok(f.records.some(row => row.message === "Engine resource stopped the map" && row.context.map === 1));
    assert.deepEqual(f.transfers, [2]);
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2));
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "completed"));
}

for (const failure of [["LoadError", "data/Map001.json"], new Error("An event transfer stopped")]) {
    const f = fixture();
    f.advance(300);
    f.advance(230);
    SceneManager._scene._transfer = true;
    SceneManager._scene._mapLoaded = false;
    const requests = [];
    global.DataManager = {loadMapData: id => requests.push(id)};
    const goto = SceneManager.goto;
    SceneManager.goto = () => assert.fail("an unfinished map has no windows to stop");
    f.run.update(() => { throw failure; }, SceneManager, []);
    SceneManager.goto = goto;
    assert.deepEqual(requests, [2]);
    assert.deepEqual(f.transfers, [2]);
    assert.ok(f.records.some(row => row.message === "Engine resource stopped the map"));
}

// A map scene loading its own map (no transfer) has no windows either.
// Recovery loads the next map into it instead of leaving it, and so does
// the recovery deadline when that load stalls too.
{
    const f = fixture();
    f.advance(300);
    f.advance(230);
    const scene = SceneManager._scene;
    scene._transfer = false;
    scene._mapLoaded = false;
    const requests = [];
    global.DataManager = {loadMapData: id => requests.push(id)};
    const goto = SceneManager.goto;
    SceneManager.goto = () => assert.fail("an unfinished map has no windows to stop");
    f.run.update(() => { throw ["LoadError", "data/Map001.json"]; }, SceneManager, []);
    assert.deepEqual(requests, [2]);
    assert.equal(scene._transfer, true, "the loaded map is entered as a transfer");
    // An unloaded scene without a reserved transfer is left to load its own map.
    f.run.update(() => { throw new Error("An event transfer stopped"); }, SceneManager, []);
    f.advance(3000, false);
    f.run.update(() => {}, SceneManager, []);
    SceneManager.goto = goto;
    assert.ok(requests.length >= 1 && requests.every(id => typeof id === "number"), JSON.stringify(requests));
    assert.ok(f.records.some(row => row.message === "Engine resource stopped the map"));
}

{
    const f = fixture(7, 20, {mapMs: 1500});
    for (let i = 0; i < 60 && !f.records.some(row => row.kind === "explore-event"); i++) {
        f.frame();
    }
    SceneManager._scene._transfer = true;
    SceneManager._scene._mapLoaded = false;
    const requests = [];
    global.DataManager = {loadMapData: id => requests.push(id)};
    f.advance(1500);
    assert.deepEqual(requests, [], "the map sweep deadline must not replace an in-flight event map load");
    assert.deepEqual(f.transfers, []);
    f.advance(1500);
    assert.deepEqual(requests, [2], "the event deadline still bounds the load");
}

{
    const f = fixture();
    for (let i = 0; i < 60 && !f.records.some(row => row.kind === "explore-event"); i++) {
        f.frame();
    }
    assert.ok(SceneManager._scene instanceof Scene_Map);
    SceneManager._scene._mapLoaded = true;
    global.$dataMap = {events: [null, null]};
    $gamePlayer.direction = () => 2;
    let reloads = 0;
    $gamePlayer.requestMapReload = () => { reloads++; };
    f.run.update(() => { throw new TypeError("Missing fixture event page"); }, SceneManager, []);
    assert.equal(reloads, 1);
    assert.deepEqual(f.transfers, [1], "reconstruct runtime events even though the map ID is unchanged");
    $dataMap.events = [null, {}, {}];
    for (let i = 0; i < 80 && f.run.running(); i++) f.frame();
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2));
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "completed"));
    delete global.$dataMap;
}

{
    const f = fixture();
    f.advance(300);
    f.advance(230);
    SceneManager._stopped = true;
    SceneManager.resume = function () { this._stopped = false; };
    const resources = {_reloaders: [() => assert.fail("do not retry missing assets")]};
    let cleared = false;
    const graphics = {eraseLoadingError() { cleared = true; }};
    f.run.recoverMVImage("audio/bgm/missing.ogg", graphics, resources);
    assert.equal(SceneManager._stopped, true);
    f.run.recoverMVImage("img/faces/missing.png", graphics, resources);
    assert.equal(cleared, true);
    assert.equal(resources._reloaders.length, 0);
    assert.equal(SceneManager._stopped, false);
    assert.deepEqual(f.transfers, [2]);
    for (let i = 0; i < 80 && f.run.running(); i++) f.frame();
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2));
}

{
    const f = fixture();
    for (let i = 0; i < 15 && !(SceneManager._scene instanceof Scene_Menu); i++) f.frame();
    assert.ok(SceneManager._scene instanceof Scene_Menu);
    SceneManager._stopped = true;
    SceneManager.resume = function () { this._stopped = false; };
    const resources = {_reloaders: [() => assert.fail("do not retry missing assets")]};
    f.run.recoverMVImage("img/faces/missing.png", {eraseLoadingError() {}}, resources);
    assert.equal(SceneManager._stopped, false);
    assert.deepEqual(f.transfers, []);
    assert.ok(f.records.some(row => row.message === "Engine resource stopped the menu"));
    for (let i = 0; i < 80 && f.run.running(); i++) f.frame();
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 1));
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2));
    assert.deepEqual(f.menu, ["Scene_Menu"]);
}

{
    const f = fixture();
    f.advance(300);
    f.advance(230);
    let action = 0;
    let hp = 100;
    let finished = false;
    global.Scene_Battle = class Scene_Battle {
        constructor() {
            this._partyCommandWindow = {
                active: true,
                index: () => 0,
                maxItems: () => 1,
                processOk() { action++; this.active = false; },
            };
        }
        isStarted() { return true; }
    };
    global.$gameTroop = {_troopId: 3, aliveMembers: () => [{setHp(value) { hp = value; }}]};
    global.BattleManager = {checkBattleEnd() { finished = true; }};
    SceneManager.goto(Scene_Battle);
    SceneManager.changeScene();
    f.advance(230);
    assert.equal(action, 1);
    f.advance(500);
    assert.equal(hp, 0);
    assert.equal(finished, true);
    assert.ok(f.records.some(row => row.kind === "explore-battle" && row.context.troop === 3));
}

{
    class Game_Interpreter {
        constructor() { this._waitCount = 30; }
        updateWaitCount() {
            if (this._waitCount === 0) return false;
            this._waitCount--;
            return true;
        }
    }
    const fs = {existsSync: () => true, lstatSync: () => ({isFile: () => true}), appendFileSync() {}};
    runInNewContext(readFileSync(explorerPath, "utf8"), {
        SceneManager: {}, Game_Interpreter, Window_Message: class {}, Window_ScrollText: class {},
        require: name => name === "fs" ? fs : require(name),
        process: {cwd: () => "/fixture", env: {RPGMRT_EXPLORER: '{"stallMs":8000,"seed":1}'}},
        window: {addEventListener: (name, cb) => { assert.equal(name, "load"); cb(); }},
        setInterval() {},
    });
    const interpreter = new Game_Interpreter();
    for (let frame = 0; frame < 29; frame++) {
        assert.equal(interpreter.updateWaitCount(), true);
        assert.equal(interpreter._waitCount, 29 - frame, "the driver's wait preserves engine frames");
    }
    assert.equal(interpreter.updateWaitCount(), true);
    assert.equal(interpreter.updateWaitCount(), false);
}

{
    const f = fixture();
    f.advance(2000);
    f.run.checkRenderer();
    f.run.checkRenderer();
    assert.equal(f.records.filter(row => row.kind === "explore-render-stalled").length, 1);
    f.run.update(() => {}, SceneManager, []);
    assert.equal(f.records.filter(row => row.kind === "explore-render-resumed").length, 1);
}

{
    const f = fixture();
    let deferred;
    f.advance(300, false);
    f.run.update(() => {}, SceneManager, [], render => { deferred = render; });
    assert.ok(SceneManager._scene instanceof Scene_Title);
    assert.equal(SceneManager.isSceneChanging(), false, "the current frame can still render the title");
    deferred();
    assert.equal(SceneManager.isSceneChanging(), true, "the next scene is requested after rendering");
}

{
    const f = fixture();
    let cleared = 0;
    $gameMessage.isBusy = () => f.menu.includes("CustomScene") &&
        SceneManager._scene instanceof Scene_Map && cleared === 0;
    $gameMessage.clear = () => { cleared++; };
    for (let frame = 0; frame < 24; frame++) f.frame();
    assert.equal(cleared, 0, "leave a live authored message its operation interval");
    assert.ok(!f.records.some(row => row.kind === "explore-common"));
    for (let frame = 0; frame < 50 && f.run.running(); frame++) f.frame();
    assert.ok(f.records.some(row => row.kind === "explore-error" && row.context.operation === "authored"),
        "a stuck authored message outside a driver operation has a bounded wait");
    assert.ok(f.records.some(row => row.kind === "explore-common"), "resume the sweep after recovery");
}

{
    const f = fixture();
    $gameMessage.isBusy = () => f.menu.includes("CustomScene") &&
        SceneManager._scene instanceof Scene_Map && $gameMap.mapId() === 1;
    for (let frame = 0; frame < 120 && f.run.running(); frame++) f.frame();
    assert.ok(f.records.some(row => row.message === "Authored map work did not settle"));
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2),
        "a permanently re-entering authored operation leaves later maps available");
}

{
    const f = fixture();
    class ReopeningScene { isStarted() { return true; } }
    const goto = SceneManager.goto;
    SceneManager.goto = function (scene) {
        const contentStarted = f.records.some(row => row.kind === "explore-common");
        goto.call(this, scene === Scene_Map && contentStarted && $gameMap.mapId() === 1 ?
            ReopeningScene : scene);
    };
    for (let frame = 0; frame < 80 && !f.records.some(row => row.kind === "explore-map-sweep"); frame++) f.frame();
    SceneManager.goto(ReopeningScene);
    SceneManager.changeScene();
    for (let frame = 0; frame < 80 && f.run.running(); frame++) f.frame();
    assert.ok(f.records.some(row => row.message === "Unexpected scene during content sweep"));
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2),
        "a recurring off-route scene leaves later maps available");
}

{
    const f = fixture();
    const transfer = {code: 201, parameters: [1, 4, 0, 0, 0, 0]};
    $gameMessage.isBusy = () => f.menu.includes("CustomScene") &&
        SceneManager._scene instanceof Scene_Map && $gameMap.mapId() === 1;
    for (let frame = 0; frame < 120 && f.run.running(); frame++) {
        f.frame();
        if ($gameMessage.isBusy()) {
            f.run.observeCommand({_list: [transfer], _index: 0, currentCommand: () => transfer});
        }
    }
    assert.ok(f.records.some(row => row.message.startsWith("Transfer target is unset")));
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2),
        "a recurring invalid authored transfer leaves later maps available");
}

// A sampled event that leads onto a map authored work blocks
// ends that map's sweep only. The sampled map's other events still run, and
// the blocked map gets one more visit in a later pass.
{
    const f = fixture(7, 20, {mapMs: 60_000, totalMs: 120_000});
    const door = f.event(1, f.ordinaryList);
    door.start = () => $gamePlayer.reserveTransfer(3);
    f.maps[0][0] = door;
    f.maps.push([]);
    global.$dataMapInfos = [null, {id: 1}, {id: 2}, {id: 3}];
    $gameMessage.isBusy = () => SceneManager._scene instanceof Scene_Map && $gameMap.mapId() === 3;
    for (let frame = 0; frame < 600 && f.run.running(); frame++) f.frame();
    const blocked = f.records.filter(row => row.message === "Authored map work did not settle");
    assert.ok(blocked.length >= 1 && blocked.every(row => row.context.map === 3));
    assert.ok(f.records.some(row => row.kind === "explore-event" && row.context.map === 1 &&
        row.context.event === 2), "the sampled map's sweep continues after the side trip");
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2));
    assert.ok(f.records.some(row => row.kind === "explore-pass" && row.context.pass === 2),
        "time is left, so the blocked map is visited again");
    assert.ok(f.records.some(row => row.kind === "explore-end"));
}

// A map whose sweep the map budget cut short resumes at its next
// event in a later pass instead of ending the run with time left.
{
    const f = fixture(7, 20, {mapMs: 2000, totalMs: 120_000});
    f.maps[0] = [f.event(1, f.stuckList), f.event(3, f.stuckList), f.event(2, f.ordinaryList)];
    for (let frame = 0; frame < 600 && f.run.running(); frame++) f.frame();
    const expired = f.records.findIndex(row => row.message === "Map budget expired");
    assert.ok(expired >= 0);
    assert.ok(!f.records.slice(0, expired).some(row => row.kind === "explore-event" && row.context.event === 2));
    const resumed = f.records.findIndex(row => row.kind === "explore-map-sweep" && row.context.map === 1 &&
        row.context.pass === 2);
    assert.ok(resumed > expired, "map 1 is swept again in pass 2");
    assert.ok(f.records.slice(resumed).some(row => row.kind === "explore-event" && row.context.event === 2));
    assert.ok(!f.records.slice(resumed).some(row => row.kind === "explore-event" && row.context.event === 1),
        "pass 2 resumes after the events already sampled");
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "completed"));
}

// A plugin title scene without a command window starts a new game directly.
for (const withWindow of [false, true]) {
    const f = fixture(7, 20, {bootMs: 60_000, totalMs: 120_000});
    let setups = 0;
    let faded = 0;
    global.DataManager = {setupNewGame() { setups++; }};
    class Scene_UskTitle {
        constructor() {
            // A command window without a new-game entry or handler.
            if (withWindow) this._commandWindow = {_list: [{enabled: true, symbol: "continue"}], isHandled: () => true};
        }
        isStarted() { return true; }
        fadeOutAll() { faded++; }
    }
    SceneManager._scene = new Scene_UskTitle();
    for (let i = 0; i < 60; i++) f.frame();
    assert.equal(setups, 0, "the hold leaves a splash scene time to change by itself");
    for (let i = 0; i < 300 && f.run.running(); i++) f.frame();
    assert.equal(setups, 1);
    assert.equal(faded, 1);
    const direct = f.records.filter(row => row.kind === "explore-title");
    assert.deepEqual(direct.map(row => [row.message, row.context.scene, row.context.why]),
        [["New game started directly", "Scene_UskTitle", withWindow ? "no-new-game-command" : "no-command-window"]]);
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2));
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "completed"));
    delete global.DataManager;
}

// A custom title that never reaches a map reports the scene and fails the title phase.
{
    const f = fixture(7, 20, {bootMs: 20_000, totalMs: 120_000});
    global.DataManager = {setupNewGame() {}};
    class Scene_Logo { isStarted() { return true; } }
    SceneManager._scene = new Scene_Logo();
    const goto = SceneManager.goto;
    SceneManager.goto = function (scene) { if (scene !== Scene_Map) goto.call(this, scene); };
    for (let i = 0; i < 300 && f.run.running(); i++) f.frame();
    SceneManager.goto = goto;
    const stuck = f.records.find(row => row.message === "First map did not start");
    assert.equal(stuck.context.scene, "Scene_Logo");
    assert.equal(stuck.context.direct, true);
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "title-failed"));
    delete global.DataManager;
}

// A restarted run starts directly on the map after the frozen one, without menus.
{
    const f = fixture(7, 20, {resume: {after: 1, skip: [], swept: 1, commons: [5], menus: {done: 3, total: 3}}});
    let setups = 0;
    global.DataManager = {setupNewGame() { setups++; }};
    for (let i = 0; i < 200 && f.run.running(); i++) f.frame();
    assert.equal(setups, 1);
    assert.deepEqual(f.transfers, [2]);
    assert.deepEqual(f.menu, [], "menus were covered before the freeze");
    assert.ok(!f.records.some(row => row.kind === "explore-common"), "the frozen common event is skipped");
    assert.ok(!f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 1));
    assert.ok(f.records.some(row => row.kind === "explore-map-sweep" && row.context.map === 2));
    assert.ok(f.records.some(row => row.kind === "explore-resume" && row.context.after === 1));
    assert.ok(f.records.some(row => row.kind === "explore-end" && row.message === "completed"));
    delete global.DataManager;
}

// Diagnostics cap the commands one interpreter runs inside one frame.
{
    const f = fixture(7, 20, {diagnostic: true, frameCommands: 5});
    $gameMap.event = id => ({_pageIndex: 2, eventId: () => id});
    const list = [{code: 112}, {code: 413}];
    const looping = {_list: list, _index: 0, _eventId: 12};
    const results = [];
    for (let i = 0; i < 8; i++) results.push(f.run.guardCommand(looping));
    assert.deepEqual(results, [true, true, true, true, true, false, false, false]);
    assert.equal(looping._index, list.length, "the loop's list is ended");
    const loops = f.records.filter(row => row.message === "Event loop never waits");
    assert.equal(loops.length, 1);
    assert.deepEqual([loops[0].context.map, loops[0].context.event, loops[0].context.page], [1, 12, 3]);
    f.run.update(() => {}, SceneManager, [], () => {});
    looping._index = 0;
    assert.equal(f.run.guardCommand(looping), true, "a new frame gets a fresh allowance");
    const play = fixture(7, 20, {frameCommands: 5});
    for (let i = 0; i < 50; i++) assert.equal(play.run.guardCommand(looping), true, "outside diagnostics the guard is off");
}

// Diagnostics record a heartbeat from the timer so the driver can see a blocked main loop.
{
    const f = fixture(7, 20, {diagnostic: true});
    f.run.heartbeat();
    f.advance(10_000, false);
    f.run.heartbeat();
    f.run.heartbeat();
    assert.equal(f.records.filter(row => row.kind === "explore-alive").length, 1);
}

// Diagnostics name a map before it loads, and a resumed start names its target.
{
    const f = fixture(7, 20, {diagnostic: true});
    $gamePlayer.newMapId = () => 5;
    $gamePlayer.reserveTransfer(5);
    f.run.mapLoading();
    assert.ok(f.records.some(row => row.kind === "explore-map-load" && row.context.map === 5));
    const play = fixture();
    play.run.mapLoading();
    assert.ok(!play.records.some(row => row.kind === "explore-map-load"));
    const resumed = fixture(7, 20, {resume: {after: 1, skip: []}});
    global.DataManager = {setupNewGame() {}};
    for (let i = 0; i < 10; i++) resumed.frame();
    assert.ok(resumed.records.some(row => row.kind === "explore-title" && row.context.map === 2));
    delete global.DataManager;
}
