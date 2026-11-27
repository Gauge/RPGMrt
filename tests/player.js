// The diagnostics play driver's pure pieces: target selection, the map
// graph, stuck escalation and checkpoint round trips.
"use strict";
const assert = require("node:assert/strict");
const P = require("../assets/RPGMrtPlayer.js");

// -- Pages that do something --
assert.equal(P.meaningful([{code: 108}, {code: 408}, {code: 0}]), false);
assert.equal(P.meaningful([{code: 108, parameters: ["note"]}, {code: 0}]), false);
assert.equal(P.meaningful([{code: 0}]), false);
assert.equal(P.meaningful(null), false);
assert.equal(P.meaningful([{code: 101}, {code: 401}, {code: 0}]), true);

// -- Transfer commands --
{
    const list = [
        {code: 201, parameters: [0, 4, 10, 11, 2, 0]},
        {code: 122, parameters: [5, 5, 0, 0, 7]},
        {code: 122, parameters: [6, 7, 0, 0, 3]},
        {code: 201, parameters: [1, 5, 6, 7, 2, 0]},
        {code: 201, parameters: [1, 8, 9, 10, 2, 0]},
        {code: 0, parameters: []},
    ];
    const found = P.transfersIn(list);
    assert.deepEqual(found[0], {to: 4, x: 10, y: 11, vars: null});
    // Resolved from constant Control Variables earlier in the list.
    assert.deepEqual(found[1], {to: 7, x: 3, y: 3, vars: null});
    // Unknown until run time.
    assert.deepEqual(found[2], {to: 0, x: null, y: null, vars: [8, 9, 10]});
    const values = {8: 12, 9: 1, 10: 2};
    assert.deepEqual(P.resolveTransfer(found[2], id => values[id]), {to: 12, x: 1, y: 2, vars: [8, 9, 10]});
    assert.equal(P.resolveTransfer(found[2], () => 0).to, 0);
    // A non-constant set clears an earlier constant.
    const cleared = P.transfersIn([
        {code: 122, parameters: [5, 5, 0, 0, 7]},
        {code: 122, parameters: [5, 5, 0, 1, 3]},
        {code: 201, parameters: [1, 5, 5, 5, 2, 0]},
    ]);
    assert.deepEqual(cleared[0].vars, [5, 5, 5]);
}

// -- The map graph --
function door(id, x, y, to, tx, ty) {
    return {id, x, y, pages: [{list: [{code: 201, parameters: [0, to, tx, ty, 2, 0]}, {code: 0}]}]};
}
const maps = {
    1: {events: [null, door(1, 5, 0, 2, 5, 9)]},
    2: {events: [null, door(1, 5, 10, 1, 5, 1), door(2, 0, 5, 3, 9, 5)]},
    3: {events: [null, door(1, 10, 5, 2, 1, 5)]},
    4: {events: []},
};
const commons = [null, {id: 1, list: [{code: 201, parameters: [0, 4, 2, 2, 2, 0]}]}];
const graph = P.buildGraph(maps, commons);
{
    assert.equal(graph.maps, 4);
    assert.deepEqual(graph.edges[1].map(e => e.to), [2]);
    assert.deepEqual(graph.edges[2].map(e => e.to).sort(), [1, 3]);
    assert.equal(graph.edges[2][1].event, 2);
    assert.deepEqual(graph.entrances[3], [{x: 9, y: 5, from: 2}]);
    // A common event's transfer is an entrance with no edge.
    assert.deepEqual(graph.entrances[4], [{x: 2, y: 2, from: 0}]);
    assert.deepEqual(graph.edges[4], []);
    // Nearest wanted map: map 3 is two hops from map 1.
    const near = P.graphDistance(graph, 1, m => (m === 3 ? 0 : null));
    assert.deepEqual(near, {map: 3, dist: 2, rank: 0});
    // A blocked map cuts the path.
    assert.equal(P.graphDistance(graph, 1, m => (m === 3 ? 0 : null), m => m === 2), null);
    // Among equal distances the smaller rank wins.
    const ranked = P.graphDistance(graph, 2, m => ({1: 1, 3: 0})[m] ?? null);
    assert.equal(ranked.map, 3);
    // Unreachable map 4 (common-event only).
    assert.equal(P.graphDistance(graph, 1, m => (m === 4 ? 0 : null)), null);
}

// -- Walking distances on one map --
{
    // 5x3, a wall at column 2 except the bottom row.
    const wall = {"2,0": true, "2,1": true};
    const step = (x, y, d) => {
        const nx = x + (d === 6 ? 1 : d === 4 ? -1 : 0);
        const ny = y + (d === 2 ? 1 : d === 8 ? -1 : 0);
        if (nx < 0 || ny < 0 || nx >= 5 || ny >= 3 || wall[nx + "," + ny]) return null;
        return [nx, ny];
    };
    const f = P.field(5, 3, 0, 0, step);
    const route = P.routeTo(f, 4, 0);
    assert.equal(route.length, 8);
    assert.deepEqual(route[route.length - 1], [4, 0]);
    assert.deepEqual(P.nearestGoal(f, [[4, 0], [1, 1], [2, 0]]), {x: 1, y: 1, dist: 2});
    assert.equal(P.routeTo(f, 2, 0), null);
    // Starting off the map gives no distances.
    assert.equal(P.nearestGoal(P.field(5, 3, -1, 0, step), [[0, 0]]), null);
}

// -- Target selection --
{
    const c = (key, kind, dist, extra = {}) => ({key, kind, dist, to: 0, done: false, failures: 0, ...extra});
    const list = [
        c("e-far", "event", 9),
        c("e-near", "event", 3),
        c("e-done", "event", 1, {done: true}),
        c("e-unreach", "event", -1),
        c("e-failed", "event", 1, {failures: 2}),
        c("x-new", "exit", 2, {to: 5}),
        c("x-old", "exit", 1, {to: 6}),
    ];
    const score = to => ({5: 0, 6: null})[to];
    // New events first, nearest by path.
    assert.equal(P.selectTarget(list, {map: 1, score}).key, "e-near");
    // Then exits ranked by where they lead.
    const exits = list.filter(t => t.kind === "exit" || t.done);
    assert.equal(P.selectTarget(exits, {map: 1, score}).key, "x-new");
    // An exit that leads nowhere useful, once used, is not taken again.
    assert.equal(P.selectTarget([c("x-old", "exit", 1, {to: 6, done: true})], {map: 1, score}), null);
    // An unused exit with an unknown target is still worth a walk.
    assert.equal(P.selectTarget([c("x-q", "exit", 4, {to: 0})], {map: 1, score}).key, "x-q");
    // Better graph score beats distance.
    const two = [c("x-a", "exit", 1, {to: 7}), c("x-b", "exit", 8, {to: 8})];
    assert.equal(P.selectTarget(two, {map: 1, score: to => ({7: 1010, 8: 20})[to]}).key, "x-b");
    // Stuck level: anything reachable not yet retried, new before done.
    const retried = {"e-near": true, "e-far": true};
    assert.equal(P.selectTarget(list, {level: 1, retried, map: 1, score}).key, "x-old");
    const onlyDone = [c("e-done", "event", 1, {done: true}), c("e-far", "event", 9)];
    assert.equal(P.selectTarget(onlyDone, {level: 1, retried: {}, map: 1, score}).key, "e-far");
    assert.equal(P.selectTarget(onlyDone, {level: 1, retried: {"e-far": true}, map: 1, score}).key, "e-done");
    assert.equal(P.selectTarget([], {map: 1}), null);
}

// -- Stuck escalation --
{
    const esc = P.escalation(90_000, 15_000);
    esc.progress(0);
    assert.equal(esc.tick(89_000, {retry: true, jump: true}), null);
    assert.equal(esc.tick(90_000, {retry: true, jump: true}), "retry");
    assert.equal(esc.level(), 1);
    // Retrying again does not reset it; next comes a jump.
    assert.equal(esc.tick(170_000, {retry: true, jump: true}), null);
    assert.equal(esc.tick(180_000, {retry: true, jump: true}), "jump");
    assert.equal(esc.level(), 2);
    // Progress after a jump starts over.
    esc.progress(181_000);
    assert.equal(esc.level(), 0);
    // Nothing to do at all: the idle limit applies, and no retry step.
    assert.equal(esc.tick(195_000, {idle: true, retry: false, jump: true}), null);
    assert.equal(esc.tick(196_000, {idle: true, retry: false, jump: true}), "jump");
    // A further jump while still stuck, then the sweep when none is left.
    assert.equal(esc.tick(211_000, {idle: true, retry: false, jump: true}), "jump");
    assert.equal(esc.tick(226_000, {idle: true, retry: false, jump: false}), "sweep");
    assert.equal(esc.level(), 3);
    // A sure sign (an autorun that never waits) escalates at once.
    const sure = P.escalation(90_000, 15_000);
    sure.progress(0);
    sure.expire();
    assert.equal(sure.tick(1000, {retry: false, jump: true}), "jump");
}

// -- Checkpoints from the engine's save contents --
{
    let state = {map: 3, x: 4, y: 5, switches: [false, true]};
    const engine = {
        json: JSON,
        data: {
            makeSaveContents: () => JSON.parse(JSON.stringify(state)),
            extractSaveContents: contents => { state = contents; },
        },
    };
    const persisted = [];
    const saves = P.checkpoints(engine, 3, entry => persisted.push(entry));
    const first = saves.save("map", {map: 3, x: 4, y: 5, at: 10});
    state.switches[1] = false;
    state.map = 9;
    saves.save("choice", {map: 9, x: 1, y: 1, at: 20});
    // Only map checkpoints go to the copy.
    assert.equal(persisted.length, 1);
    assert.equal(persisted[0], first);
    saves.restore(saves.latest(e => e.reason === "map"));
    assert.deepEqual(state, {map: 3, x: 4, y: 5, switches: [false, true]});
    // A persisted checkpoint survives a text round trip and restores.
    const copy = JSON.parse(JSON.stringify(persisted[0]));
    const fresh = P.checkpoints(engine, 3, null);
    state = {};
    fresh.add(copy);
    fresh.restore(fresh.latest());
    assert.equal(state.map, 3);
    // Only the newest `keep` stay in memory.
    for (let i = 0; i < 5; i++) saves.save("choice", {map: i, x: 0, y: 0, at: i});
    assert.equal(saves.size(), 3);
    assert.equal(saves.latest(e => e.reason === "map"), null);
}

// -- A different branch after a game over --
assert.equal(P.chooseAvoiding(1, 3, null), 1);
assert.equal(P.chooseAvoiding(1, 3, {1: true}), 2);
assert.equal(P.chooseAvoiding(2, 3, {2: true, 0: true}), 1);
assert.equal(P.chooseAvoiding(0, 2, {0: true, 1: true}), 0);

console.log("player.js: ok");
