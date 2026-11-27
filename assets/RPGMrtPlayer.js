// RPGMrt internal MV/MZ playthrough driver (diagnostics `play` mode).
//
// The sweep driver in RPGMrtExplorer.js keeps the title, message, choice,
// menu, battle and recovery handling. This controller replaces its content
// sweep while the play budget lasts: it walks with the engine's own
// click-to-move (`$gameTemp.setDestination` and the player's pathfinding),
// starts events the way a player does (touch, bump or OK in front of them),
// lets autorun and parallel events run, and takes exits by walking into
// them. Afterwards the sweep runs on the maps play never reached.
var RPGMrtPlayer = (function () {
    "use strict";

    var DIRS = [2, 4, 6, 8];

    function pad3(n) {
        var text = String(n);
        while (text.length < 3) text = "0" + text;
        return text;
    }

    // ---- Pure helpers (tests/player.js) ----

    /** A page list does something besides comments and the end marker. */
    function meaningful(list) {
        if (!Array.isArray(list)) return false;
        for (var i = 0; i < list.length; i++) {
            var code = list[i] && list[i].code;
            if (code && code !== 108 && code !== 408) return true;
        }
        return false;
    }

    /**
     * Transfer Player (201) commands in one list. Variable designations are
     * resolved from constant Control Variables (122) earlier in the same
     * list; the rest keep their variable ids for resolving at run time.
     */
    function transfersIn(list) {
        var out = [];
        if (!Array.isArray(list)) return out;
        var constants = {};
        for (var i = 0; i < list.length; i++) {
            var command = list[i];
            if (!command || !Array.isArray(command.parameters)) continue;
            var p = command.parameters;
            if (command.code === 122) {
                for (var v = p[0]; v <= p[1]; v++) {
                    if (p[2] === 0 && p[3] === 0 && typeof p[4] === "number") constants[v] = p[4];
                    else delete constants[v];
                }
            } else if (command.code === 201) {
                if (p[0] === 0) {
                    out.push({ to: p[1], x: p[2], y: p[3], vars: null });
                } else {
                    var vars = [p[1], p[2], p[3]];
                    var known = vars.map(function (id) { return constants[id]; });
                    var resolved = known.every(function (n) { return typeof n === "number"; });
                    out.push({
                        to: resolved ? known[0] : 0, x: resolved ? known[1] : null,
                        y: resolved ? known[2] : null, vars: resolved ? null : vars
                    });
                }
            }
        }
        return out;
    }

    /** A transfer with its variables read now (0 when still unknown). */
    function resolveTransfer(transfer, value) {
        if (!transfer.vars) return transfer;
        var to = Number(value(transfer.vars[0]));
        return {
            to: Number.isInteger(to) && to > 0 ? to : 0,
            x: Number(value(transfer.vars[1])), y: Number(value(transfer.vars[2])), vars: transfer.vars
        };
    }

    /**
     * The map graph from transfer commands: edges leave a map from one of
     * its events, entrances are where a transfer puts the player.
     */
    function buildGraph(maps, commons) {
        var graph = { edges: {}, entrances: {}, maps: 0 };
        function entrance(to, x, y, from) {
            if (!(to > 0) || typeof x !== "number" || typeof y !== "number") return;
            var list = graph.entrances[to] || (graph.entrances[to] = []);
            if (!list.some(function (e) { return e.x === x && e.y === y; })) list.push({ x: x, y: y, from: from });
        }
        Object.keys(maps).forEach(function (key) {
            var id = Number(key);
            var data = maps[key];
            graph.maps++;
            var edges = graph.edges[id] || (graph.edges[id] = []);
            ((data && data.events) || []).forEach(function (event) {
                if (!event || !Array.isArray(event.pages)) return;
                event.pages.forEach(function (page, index) {
                    transfersIn(page && page.list).forEach(function (t) {
                        if (t.to > 0) {
                            edges.push({ to: t.to, x: t.x, y: t.y, event: event.id, page: index, ex: event.x, ey: event.y });
                        }
                        entrance(t.to, t.x, t.y, id);
                    });
                });
            });
        });
        (commons || []).forEach(function (common) {
            if (!common) return;
            transfersIn(common.list).forEach(function (t) { entrance(t.to, t.x, t.y, 0); });
        });
        return graph;
    }

    /**
     * Breadth-first distance in the map graph from `from` to the nearest
     * map `wanted` ranks (smaller rank first among equal distances).
     */
    function graphDistance(graph, from, wanted, blocked) {
        var seen = {};
        var queue = [[from, 0]];
        seen[from] = true;
        var best = null;
        while (queue.length) {
            var item = queue.shift();
            var map = item[0], dist = item[1];
            if (best && dist > best.dist) break;
            var rank = wanted(map);
            if (rank !== null && rank !== undefined && (!best || rank < best.rank)) {
                best = { map: map, dist: dist, rank: rank };
            }
            (graph.edges[map] || []).forEach(function (edge) {
                if (seen[edge.to] || (blocked && blocked(edge.to))) return;
                seen[edge.to] = true;
                queue.push([edge.to, dist + 1]);
            });
        }
        return best;
    }

    /**
     * Distances over one map from the player. `step(x, y, d)` returns the
     * neighbouring tile the player could step onto, or null.
     */
    function field(width, height, sx, sy, step, limit) {
        var size = width * height;
        // Early MV runtimes lack TypedArray.fill.
        var dist = new Int32Array(size);
        var from = new Int32Array(size);
        for (var n = 0; n < size; n++) dist[n] = from[n] = -1;
        var queue = new Int32Array(size);
        var head = 0, tail = 0;
        if (sx < 0 || sy < 0 || sx >= width || sy >= height) return { dist: dist, from: from, width: width };
        var start = sy * width + sx;
        dist[start] = 0;
        queue[tail++] = start;
        limit = limit || size;
        while (head < tail && head < limit) {
            var at = queue[head++];
            var x = at % width, y = (at - x) / width;
            for (var i = 0; i < 4; i++) {
                var next = step(x, y, DIRS[i]);
                if (!next) continue;
                var index = next[1] * width + next[0];
                if (index < 0 || index >= size || dist[index] >= 0) continue;
                dist[index] = dist[at] + 1;
                from[index] = at;
                queue[tail++] = index;
            }
        }
        return { dist: dist, from: from, width: width };
    }

    function distanceTo(f, x, y) {
        if (x < 0 || y < 0 || x >= f.width) return -1;
        var index = y * f.width + x;
        return index < f.dist.length ? f.dist[index] : -1;
    }

    /** The tiles from the player (exclusive) to (x, y), or null. */
    function routeTo(f, x, y) {
        if (distanceTo(f, x, y) < 0) return null;
        var path = [];
        var at = y * f.width + x;
        while (f.dist[at] > 0) {
            path.unshift([at % f.width, Math.floor(at / f.width)]);
            at = f.from[at];
        }
        return path;
    }

    /** The goal tile of a target with the smallest distance. */
    function nearestGoal(f, goals) {
        var best = null;
        goals.forEach(function (goal) {
            var d = distanceTo(f, goal[0], goal[1]);
            if (d >= 0 && (!best || d < best.dist)) best = { x: goal[0], y: goal[1], dist: d };
        });
        return best;
    }

    /**
     * Choose what to walk to next. Candidates are events on this map:
     * {key, kind: "event"|"exit", to, dist (-1 unreachable), done, failures}.
     * Level 0: new events nearest first, then exits by the map graph's
     * score (`score(to)`, null when the exit leads nowhere useful). Level 1
     * (stuck): every reachable target not yet retried, new ones first.
     */
    function selectTarget(candidates, options) {
        var level = options.level || 0;
        var retried = options.retried || {};
        var reachable = candidates.filter(function (c) { return c.dist >= 0 && (c.failures || 0) < 2; });
        function nearest(list, key) {
            var best = null;
            list.forEach(function (c) {
                var k = key(c);
                if (k === null) return;
                if (!best || k < best.k || (k === best.k && c.dist < best.c.dist)) best = { c: c, k: k };
            });
            return best ? best.c : null;
        }
        if (level >= 1) {
            return nearest(reachable.filter(function (c) { return !retried[c.key]; }), function (c) {
                return c.done ? 1 : 0;
            });
        }
        var fresh = nearest(reachable.filter(function (c) { return c.kind === "event" && !c.done; }),
            function () { return 0; });
        if (fresh) return fresh;
        return nearest(reachable.filter(function (c) { return c.kind === "exit"; }), function (c) {
            if (c.to > 0 && c.to !== options.map) {
                var s = options.score ? options.score(c.to) : null;
                if (s !== null && s !== undefined) return s;
            }
            // An exit not used yet whose target is unknown (or inside this map).
            return c.done ? null : 500;
        });
    }

    /**
     * Stuck escalation (plan §3.3 steps 1 and 3): after `stuckMs` with no
     * progress (`idleMs` when there is nothing to do at all), first retry
     * the remaining reachable targets, then jump to an unvisited map, then
     * hand over to the sweep.
     */
    function escalation(stuckMs, idleMs) {
        var level = 0;
        var since = null;
        return {
            level: function () { return level; },
            progress: function (now) { level = 0; since = now; },
            // A sure sign of being stuck: escalate on the next tick.
            expire: function () { since = -Infinity; },
            tick: function (now, state) {
                if (since === null) since = now;
                var limit = state.idle ? Math.min(idleMs, stuckMs) : stuckMs;
                if (now - since < limit) return null;
                since = now;
                if (level === 0 && state.retry) {
                    level = 1;
                    return "retry";
                }
                if (level <= 2 && state.jump) {
                    level = 2;
                    return "jump";
                }
                level = 3;
                return "sweep";
            }
        };
    }

    /**
     * Checkpoints from the engine's own save contents, kept in memory (the
     * latest `keep`) and passed to `persist` for the disposable copy.
     */
    function checkpoints(engine, keep, persist) {
        var list = [];
        return {
            save: function (reason, place) {
                var contents = engine.json.stringify(engine.data.makeSaveContents());
                var entry = { reason: reason, map: place.map, x: place.x, y: place.y, at: place.at, contents: contents };
                list.push(entry);
                if (list.length > keep) list.shift();
                if (persist && reason === "map") persist(entry);
                return entry;
            },
            latest: function (accept) {
                for (var i = list.length - 1; i >= 0; i--) {
                    if (!accept || accept(list[i])) return list[i];
                }
                return null;
            },
            add: function (entry) { if (entry && entry.contents) list.push(entry); },
            restore: function (entry) { engine.data.extractSaveContents(engine.json.parse(entry.contents)); },
            size: function () { return list.length; }
        };
    }

    /**
     * The seeded pick unless an earlier pass took it to a game over; then
     * the next branch not tried (the seeded one when all were).
     */
    function chooseAvoiding(index, count, avoided) {
        if (!avoided || !avoided[index]) return index;
        for (var step = 1; step < count; step++) {
            var next = (index + step) % count;
            if (!avoided[next]) return next;
        }
        return index;
    }

    // ---- The in-game controller ----

    function controller(config, api, store) {
        var stuckMs = config.stuckMs || 60000;
        var idleMs = config.idleMs || 15000;
        // The driver names the share: play alone takes the whole run,
        // play-then-sweep the first half.
        var playMs = Math.floor(config.totalMs *
            (typeof config.playShare === "number" ? config.playShare : 0.5));
        var started = api.clock();
        var playing = true;
        var context = "play";
        var visited = {};
        var interacted = {};
        var failures = {};
        var retried = {};
        var skipEvents = {};
        var blockedMaps = {};
        var seenCommons = {};
        var messages = {};
        var current = { map: 0 };
        var target = null;
        var menusDone = false;
        var switchVersion = 0;
        var esc = escalation(stuckMs, idleMs);
        var lastProgressAt = started;
        var pressedOk = false;
        var pressedDir = null;
        var lastPressAt = 0;
        var useKeys = false;
        var other = null;
        var restores = 0;
        var graph = { edges: {}, entrances: {}, maps: 0 };
        var mapData = {};
        var commonLists = typeof Map === "function" ? new Map() : null;
        var lastList = null;
        // Choices that led to a game over or the title, by place: the next
        // pass picks another branch.
        var avoid = {};
        var branched = {};
        var choiceRepeats = {};
        var failing = null;
        var lastChoice = null;
        var pathBlocked = 0;
        var store_ = store || null;
        var saves = checkpoints({
            data: typeof DataManager !== "undefined" ? DataManager : null,
            json: typeof JsonEx !== "undefined" ? JsonEx : JSON
        }, 12, function (entry) { persist(entry); });

        function now() { return api.clock(); }

        function place() {
            return { map: $gameMap.mapId(), x: $gamePlayer.x, y: $gamePlayer.y, at: Math.round(now() - started) };
        }

        function setContext(next) {
            if (next === context) return;
            api.draw();
            context = next;
            if (typeof window !== "undefined") window.RPGMrtExploreContext = next;
            api.record("explore-context", next, { map: $gameMap ? $gameMap.mapId() : 0 });
        }

        // The play phase's own progress, over the game's whole map list.
        // A jumped-to map carries the "jump" label, so it does not count
        // here, as in the report's maps_in_play.
        function playProgress() {
            if (!api.playProgress) return;
            var inPlay = 0;
            Object.keys(visited).forEach(function (id) {
                if (visited[id].ctx === "play") inPlay++;
            });
            var total = typeof $dataMapInfos === "undefined" ? inPlay
                : $dataMapInfos.filter(Boolean).length;
            api.playProgress(inPlay, total);
        }

        function progress() {
            lastProgressAt = now();
            esc.progress(lastProgressAt);
            retried = {};
            choiceRepeats = {};
        }

        function persist(entry) {
            if (!store_) return;
            try {
                store_.write(JSON.stringify({
                    v: 1, checkpoint: entry, visited: Object.keys(visited).map(Number),
                    interacted: Object.keys(interacted), blocked: Object.keys(blockedMaps).map(Number),
                    skip: Object.keys(skipEvents), commons: Object.keys(seenCommons).map(Number),
                    context: context, menus: menusDone
                }));
            } catch (error) {
                api.record("explore-error", "Checkpoint could not be written", {
                    map: entry.map, stack: String(error && error.stack || error).slice(0, 2048)
                });
            }
        }

        function loadGraph() {
            if (typeof XMLHttpRequest === "undefined" || typeof $dataMapInfos === "undefined") return;
            var ids = $dataMapInfos.filter(Boolean).map(function (info) { return info.id; });
            var pending = ids.slice();
            var active = 0, failed = 0;
            function done() {
                graph = buildGraph(mapData, typeof $dataCommonEvents !== "undefined" ? $dataCommonEvents : []);
                if (!pending.length && !active) {
                    var edges = 0, entrances = 0;
                    Object.keys(graph.edges).forEach(function (k) { edges += graph.edges[k].length; });
                    Object.keys(graph.entrances).forEach(function (k) { entrances += graph.entrances[k].length; });
                    api.record("explore-graph", "Map graph built", {
                        maps: graph.maps, edges: edges, entrances: entrances, failed: failed
                    });
                }
            }
            function next() {
                while (active < 4 && pending.length) {
                    var id = pending.shift();
                    active++;
                    (function (id) {
                        var xhr = new XMLHttpRequest();
                        xhr.open("GET", "data/Map" + pad3(id) + ".json");
                        if (xhr.overrideMimeType) xhr.overrideMimeType("application/json");
                        xhr.onload = function () {
                            try {
                                var data = JSON.parse(xhr.responseText);
                                // Keep only what the graph reads.
                                mapData[id] = { events: (data.events || []).map(function (e) {
                                    return e && { id: e.id, x: e.x, y: e.y, pages: (e.pages || []).map(function (p) {
                                        return { list: (p && p.list || []).filter(function (c) {
                                            return c && (c.code === 201 || c.code === 122);
                                        }) };
                                    }) };
                                }) };
                            } catch (error) { failed++; }
                            finish();
                        };
                        xhr.onerror = function () { failed++; finish(); };
                        function finish() {
                            active--;
                            if (!pending.length && !active) done();
                            else next();
                        }
                        xhr.send();
                    }(id));
                }
            }
            next();
        }

        function begin(map, resume) {
            if (typeof window !== "undefined") window.RPGMrtExploreContext = context;
            api.record("explore-context", context, { map: map });
            if (typeof ConfigManager !== "undefined") ConfigManager.alwaysDash = true;
            if (commonLists && typeof $dataCommonEvents !== "undefined") {
                $dataCommonEvents.forEach(function (common) {
                    if (common && Array.isArray(common.list)) commonLists.set(common.list, common.id);
                });
            }
            loadGraph();
            if (resume) api.record("explore-resume", "Run resumed from a checkpoint", { map: map, checkpoint: true });
            progress();
        }

        // -- Input through the engine's own state --
        function releaseKeys() {
            if (typeof Input === "undefined" || !Input._currentState) return;
            if (pressedOk) Input._currentState.ok = false;
            if (pressedDir) Input._currentState[pressedDir] = false;
            pressedOk = false;
            pressedDir = null;
        }

        function pressOk() {
            if (typeof Input === "undefined" || !Input._currentState) return;
            Input._currentState.ok = true;
            pressedOk = true;
            lastPressAt = now();
        }

        function pressDir(d) {
            if (typeof Input === "undefined" || !Input._currentState) return;
            var name = { 2: "down", 4: "left", 6: "right", 8: "up" }[d];
            Input._currentState[name] = true;
            pressedDir = name;
        }

        // -- Map reading --
        function stepper() {
            var block = {};
            $gameMap.events().forEach(function (event) {
                if (event && !event.isThrough() && event.isNormalPriority && event.isNormalPriority()) {
                    block[event.x + "," + event.y] = true;
                }
            });
            var through = $gamePlayer.isThrough && $gamePlayer.isThrough();
            return function (x, y, d) {
                var x2 = $gameMap.roundXWithDirection(x, d);
                var y2 = $gameMap.roundYWithDirection(y, d);
                if (!$gameMap.isValid(x2, y2)) return null;
                if (through) return [x2, y2];
                if (!$gamePlayer.isMapPassable(x, y, d) || block[x2 + "," + y2]) return null;
                return [x2, y2];
            };
        }

        function playerField() {
            // Pixel-movement plugins keep fractional positions.
            return field($gameMap.width(), $gameMap.height(), Math.round($gamePlayer.x), Math.round($gamePlayer.y),
                stepper(), 60000);
        }

        function goalsFor(event) {
            var normal = event.isNormalPriority && event.isNormalPriority() && !event.isThrough();
            if (!normal) return [[event.x, event.y]];
            var goals = [];
            DIRS.forEach(function (d) {
                var x = $gameMap.roundXWithDirection(event.x, d);
                var y = $gameMap.roundYWithDirection(event.y, d);
                if (!$gameMap.isValid(x, y)) return;
                if ($gameMap.isCounter && $gameMap.isCounter(x, y)) {
                    var x2 = $gameMap.roundXWithDirection(x, d), y2 = $gameMap.roundYWithDirection(y, d);
                    if ($gameMap.isValid(x2, y2)) goals.push([x2, y2]);
                } else {
                    goals.push([x, y]);
                }
            });
            return goals;
        }

        function eventKey(map, event) {
            return map + ":" + event.eventId() + ":" + (event._pageIndex + 1);
        }

        function wanted(map) {
            if (blockedMaps[map]) return null;
            var info = visited[map];
            if (!info) return 0;
            if (info.remaining > 0) return 0;
            if (info.version < switchVersion && !info.rechecked) return 1;
            return null;
        }

        function score(to) {
            var here = $gameMap.mapId();
            var found = graphDistance(graph, to, function (id) { return id === here ? null : wanted(id); },
                function (id) { return !!blockedMaps[id]; });
            if (!found) return visited[to] ? null : 400;
            return found.rank * 1000 + found.dist * 10;
        }

        function candidates(f) {
            var map = $gameMap.mapId();
            var out = [];
            $gameMap.events().forEach(function (event) {
                if (!event || event._erased || !event.page || !event.page()) return;
                var list = event.list();
                var trigger = event._trigger;
                if (!meaningful(list) || trigger === 3 || trigger === 4) return;
                if (skipEvents[map + ":" + event.eventId()]) return;
                var key = eventKey(map, event);
                var exits = transfersIn(list).map(function (t) {
                    return resolveTransfer(t, function (id) { return $gameVariables.value(id); });
                });
                var goal = nearestGoal(f, goalsFor(event));
                out.push({
                    key: key, id: event.eventId(), kind: exits.length ? "exit" : "event",
                    to: exits.length ? exits[0].to : 0, dist: goal ? goal.dist : -1,
                    done: !!interacted[key], failures: failures[key] || 0
                });
            });
            return out;
        }

        // -- Checkpoints and recovery --
        function checkpoint(reason) {
            if (!saves || typeof DataManager === "undefined" || !DataManager.makeSaveContents) return;
            try {
                // As DataManager.saveGame does: the system keeps the music
                // and frame count that onAfterLoad plays back. The save
                // count stays as the game had it.
                if ($gameSystem && $gameSystem.onBeforeSave) {
                    var count = $gameSystem._saveCount;
                    $gameSystem.onBeforeSave();
                    $gameSystem._saveCount = count;
                }
                saves.save(reason, place());
                api.record("explore-checkpoint", reason, { map: $gameMap.mapId(), x: $gamePlayer.x, y: $gamePlayer.y });
            } catch (error) {
                api.record("explore-error", "Checkpoint failed", {
                    map: $gameMap.mapId(), stack: String(error && error.stack || error).slice(0, 2048)
                });
            }
        }

        // The saved state goes in when the next map scene is created, as a
        // loaded save does: the scene on screen keeps the state its sprites
        // were built from until it is gone.
        var pendingRestore = null;

        function applyRestore() {
            var entry = pendingRestore;
            if (!entry) return;
            pendingRestore = null;
            saves.restore(entry);
            try {
                if ($gameSystem && $gameSystem.onAfterLoad) $gameSystem.onAfterLoad();
            } catch (error) {
                // Older checkpoints may lack the saved music; play goes on.
            }
            $gamePlayer.reserveTransfer($gameMap.mapId(), $gamePlayer.x, $gamePlayer.y, $gamePlayer.direction(), 0);
            if ($gamePlayer.requestMapReload) $gamePlayer.requestMapReload();
        }

        function restore(entry, why) {
            api.clearMapWork();
            pendingRestore = entry;
            SceneManager.clearStack();
            SceneManager.goto(Scene_Map);
            target = null;
            current = { map: 0 };
            restores++;
            api.record("explore-restore", why, { map: entry.map, x: entry.x, y: entry.y, checkpoint: entry.reason });
        }

        function restoreLatest(why, accept) {
            var entry = saves.latest(function (e) { return e.reason === "map" && (!accept || accept(e)); });
            if (!entry || restores > 20) return false;
            try {
                restore(entry, why);
                return true;
            } catch (error) {
                api.record("explore-error", "Checkpoint restore failed", {
                    map: entry.map, stack: String(error && error.stack || error).slice(0, 2048)
                });
                return false;
            }
        }

        // -- Stuck handling --
        function stuck(reason, step) {
            var fields = { map: $gameMap.mapId(), x: $gamePlayer.x, y: $gamePlayer.y, operation: step, ctx: context };
            api.record("explore-stuck", reason, fields);
        }

        function jumpTarget() {
            var map = $gameMap.mapId();
            var best = null;
            Object.keys(graph.entrances).forEach(function (key) {
                var id = Number(key);
                if (visited[id] || blockedMaps[id] || jumped[id] || id === map) return;
                if (typeof $dataMapInfos !== "undefined" && !$dataMapInfos[id]) return;
                var entrance = graph.entrances[key][0];
                var near = graphDistance(graph, map, function (m) { return m === id ? 0 : null; });
                var d = near ? near.dist : 1000;
                if (!best || d < best.d || (d === best.d && id < best.to)) {
                    best = { to: id, x: entrance.x, y: entrance.y, d: d };
                }
            });
            return best;
        }

        // One jump per map: a jump that never arrives is not retried.
        var jumped = {};

        function jump(found) {
            jumped[found.to] = true;
            api.clearMapWork();
            setContext("jump");
            api.record("explore-jump", "Jumped to an unvisited map", {
                map: $gameMap.mapId(), to: found.to, x: found.x, y: found.y
            });
            target = null;
            $gamePlayer.reserveTransfer(found.to, found.x, found.y, 2, 0);
            SceneManager.clearStack();
            if (!(SceneManager._scene instanceof Scene_Map)) SceneManager.goto(Scene_Map);
        }

        function endPlay(why) {
            if (!playing) return;
            playing = false;
            releaseKeys();
            if ($gameTemp && $gameTemp.clearDestination) $gameTemp.clearDestination();
            var reached = {};
            Object.keys(visited).forEach(function (id) { reached[id] = true; });
            var maps = typeof $dataMapInfos === "undefined" ? [] : $dataMapInfos.filter(Boolean)
                .map(function (info) { return info.id; })
                .filter(function (id) { return !reached[id]; });
            var commons = typeof $dataCommonEvents === "undefined" ? [] : $dataCommonEvents.filter(function (c) {
                return c && !seenCommons[c.id];
            });
            api.record("explore-play-end", why, {
                maps: Object.keys(visited).length, events: Object.keys(interacted).length,
                unreached: maps.length, path_blocked: pathBlocked
            });
            if (!api.sweepAfter) {
                // "--driver play" has no out-of-context fallback: with play
                // over there is nothing left to do, so end the run.
                api.finish("play-blocked");
                return;
            }
            setContext("sweep");
            api.startSweep(maps, commons);
        }

        // Plan §3.3 step 2: a choice led here and play cannot go on, so
        // restore the checkpoint before it and take another branch.
        function branch(reason) {
            if (!lastChoice || branched[lastChoice.key + "#" + lastChoice.index]) return false;
            branched[lastChoice.key + "#" + lastChoice.index] = true;
            var map = $gameMap.mapId();
            var choice = lastChoice;
            (avoid[choice.key] || (avoid[choice.key] = {}))[choice.index] = true;
            lastChoice = null;
            stuck(reason, "branch");
            return restoreLatest("Another branch", function (entry) { return entry.map !== map || entry.at < choice.at; });
        }

        function escalate(t, state) {
            var action = esc.tick(t, state);
            if (!action) return;
            var reason = state.waiting ? "Waiting on an unknown condition" :
                state.blocked ? "Path blocked" : "No reachable targets";
            if (action !== "retry" && branch(reason)) {
                progress();
                return;
            }
            if (action === "retry") {
                stuck(reason, "retry");
                retried = {};
                target = null;
                return;
            }
            var found = action === "jump" ? jumpTarget() : null;
            if (found) {
                stuck(reason, "jump");
                jump(found);
                return;
            }
            stuck(reason, "sweep");
            endPlay("stuck");
        }

        // -- Walking to a target --
        function fail(why) {
            if (!target) return;
            failures[target.key] = (failures[target.key] || 0) + 1;
            if (why === "blocked") pathBlocked++;
            var event = $gameMap.event(target.id);
            api.record("explore-target", "Target not reached", {
                map: $gameMap.mapId(), event: target.id, why: why, x: $gamePlayer.x, y: $gamePlayer.y,
                dir: $gamePlayer.direction(), ex: event ? event.x : null, ey: event ? event.y : null,
                page: event ? event._pageIndex + 1 : null, trigger: event ? event._trigger : null,
                presses: target.presses || 0, keys: useKeys
            });
            target = null;
            if ($gameTemp.clearDestination) $gameTemp.clearDestination();
        }

        function moveTowards(x, y) {
            if (useKeys) {
                var dx = $gameMap.deltaX ? $gameMap.deltaX(x, $gamePlayer.x) : x - $gamePlayer.x;
                var dy = $gameMap.deltaY ? $gameMap.deltaY(y, $gamePlayer.y) : y - $gamePlayer.y;
                if (!$gamePlayer.isMoving()) {
                    pressDir(Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? 6 : 4) : (dy > 0 ? 2 : 8));
                }
            } else {
                $gameTemp.setDestination(x, y);
            }
        }

        function pursue(t) {
            var event = $gameMap.event(target.id);
            if (!event || event._erased || !event.page()) {
                target = null;
                return;
            }
            var px = Math.round($gamePlayer.x), py = Math.round($gamePlayer.y);
            if (px !== target.px || py !== target.py) {
                target.px = px;
                target.py = py;
                target.movedAt = t;
                target.everMoved = true;
            }
            if (t - target.at > target.limit) {
                fail("timeout");
                return;
            }
            var goals = goalsFor(event);
            var atGoal = goals.some(function (g) { return g[0] === px && g[1] === py; });
            if (atGoal) {
                if (!target.goalAt) target.goalAt = t;
                if ($gameTemp.clearDestination) $gameTemp.clearDestination();
                var normal = event.isNormalPriority && event.isNormalPriority() && !event.isThrough();
                var d = $gamePlayer.direction();
                var fx = $gameMap.roundXWithDirection(px, d), fy = $gameMap.roundYWithDirection(py, d);
                var facing = fx === event.x && fy === event.y;
                if (!facing && $gameMap.isCounter && $gameMap.isCounter(fx, fy)) {
                    facing = $gameMap.roundXWithDirection(fx, d) === event.x &&
                        $gameMap.roundYWithDirection(fy, d) === event.y;
                }
                if (normal && !facing) {
                    // Tap the direction key towards it: against a blocked
                    // tile the engine turns the player in place.
                    pressDir(direction(px, py, event.x, event.y));
                    if (t - target.goalAt > 1500) {
                        $gamePlayer.setDirection(direction(px, py, event.x, event.y));
                    }
                } else if (t - lastPressAt > 500) {
                    pressOk();
                    target.presses = (target.presses || 0) + 1;
                }
                if (t - target.goalAt > 3000) fail("no-start");
                return;
            }
            if ($gamePlayer.isMoving()) return;
            if (t - target.movedAt > 3000) {
                // Click-to-move did nothing at all: a plugin can disable it.
                if (!useKeys && !target.everMoved) {
                    useKeys = true;
                    api.record("explore-play", "Using direction keys", { map: $gameMap.mapId() });
                    target.movedAt = t;
                    return;
                }
                fail("blocked");
                return;
            }
            if (target.planAt && t - target.planAt < 400 && !useKeys) return;
            target.planAt = t;
            var f = playerField();
            var goal = nearestGoal(f, goals);
            if (!goal) {
                fail("blocked");
                return;
            }
            var route = routeTo(f, goal.x, goal.y);
            if (!route || !route.length) return;
            // Click a tile at most eight steps ahead on the route, within
            // the engine's own path search limit.
            var waypoint = route[Math.min(route.length, useKeys ? 1 : 8) - 1];
            moveTowards(waypoint[0], waypoint[1]);
        }

        function direction(x, y, tx, ty) {
            var dx = tx - x, dy = ty - y;
            return Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? 6 : 4) : (dy > 0 ? 2 : 8);
        }

        function busy() {
            return $gameMap.isEventRunning() || $gameMessage.isBusy() || $gamePlayer.isTransferring() ||
                !$gamePlayer.canMove() || SceneManager.isSceneChanging();
        }

        function arrive(map, t) {
            current = { map: map, at: t, saved: false };
            target = null;
            var first = !visited[map];
            if (first) {
                visited[map] = { at: t, ctx: context, remaining: 1, version: switchVersion };
                api.record("explore-map-play", "Map reached", { map: map, ctx: context });
                playProgress();
                progress();
            } else {
                visited[map].rechecked = visited[map].version < switchVersion;
            }
        }

        function content(scene, t) {
            releaseKeys();
            if (t - started >= playMs) {
                endPlay("play-budget");
                return;
            }
            var map = $gameMap.mapId();
            if (map !== current.map) arrive(map, t);
            // Checkpoint each new map once the transfer is done, even while
            // its opening event runs: a restore re-enters the map.
            if (!current.saved && !$gamePlayer.isTransferring() && !SceneManager.isSceneChanging()) {
                current.saved = true;
                checkpoint("map");
            }
            if (busy()) {
                // Some authored loops wait for the OK button.
                if ($gameMap.isEventRunning() && !$gameMessage.isBusy() && !$gamePlayer.isTransferring() &&
                        t - lastProgressAt > 10000 && t - lastPressAt > 3000) {
                    pressOk();
                }
                escalate(t, { waiting: true, retry: false, jump: true });
                return;
            }
            if (!menusDone) {
                menusDone = true;
                api.startMenus();
                return;
            }
            if (target) pursue(t);
            var chosen = null;
            if (!target) {
                var f = playerField();
                var list = candidates(f);
                var info = visited[map];
                info.remaining = list.filter(function (c) {
                    return c.dist >= 0 && !c.done && c.failures < 2 && (c.kind === "event" || !visited[c.to]);
                }).length;
                info.version = switchVersion;
                chosen = selectTarget(list, { level: esc.level(), retried: retried, map: map, score: score });
                if (chosen) {
                    if (esc.level() >= 1) retried[chosen.key] = true;
                    target = {
                        key: chosen.key, id: chosen.id, kind: chosen.kind, to: chosen.to, at: t, movedAt: t,
                        px: $gamePlayer.x, py: $gamePlayer.y, limit: Math.max(15000, chosen.dist * 600 + 5000)
                    };
                    pursue(t);
                }
                escalate(t, {
                    idle: !chosen, retry: list.some(function (c) { return c.dist >= 0 && !retried[c.key]; }),
                    jump: true, blocked: list.some(function (c) { return c.dist < 0 || c.failures > 0; })
                });
                return;
            }
            escalate(t, { idle: false, retry: true, jump: true });
        }

        function otherScene(scene, t) {
            releaseKeys();
            if (t - started >= playMs) {
                endPlay("play-budget");
                return;
            }
            if (!other || other.scene !== scene) other = { scene: scene, at: t, popped: false };
            var engine = function (n) { return typeof window !== "undefined" && window[n] && scene instanceof window[n]; };
            if (engine("Scene_Gameover") || engine("Scene_Title")) {
                if (t - other.at < 1500) return;
                api.draw();
                if (lastChoice) {
                    (avoid[lastChoice.key] || (avoid[lastChoice.key] = {}))[lastChoice.index] = true;
                    lastChoice = null;
                }
                if (!restoreLatest(engine("Scene_Gameover") ? "Game over" : "Returned to title")) {
                    stuck("Game over with no usable checkpoint", "sweep");
                    endPlay("game-over");
                }
                return;
            }
            if (engine("Scene_Name") && scene._inputWindow && scene._inputWindow.active) {
                if (t - other.at < 600) return;
                api.draw();
                scene.onInputOk();
                other.at = t;
                return;
            }
            if (t - other.at < 2500 || other.popped) {
                if (other.popped && t - other.at > 8000) other.popped = false;
                return;
            }
            api.draw();
            if (SceneManager._stack && SceneManager._stack.length) {
                other.popped = true;
                other.at = t;
                SceneManager.pop();
                return;
            }
            if (t - other.at > 20000 && t - lastPressAt > 3000) pressOk();
            if (t - other.at > 45000) {
                stuck("Unexpected scene", "retry");
                api.clearMapWork();
                SceneManager.goto(Scene_Map);
                other = null;
                progress();
            }
        }

        function brokenMap(map) {
            blockedMaps[map] = true;
            return restoreLatest("Map failed to load", function (entry) { return entry.map !== map; });
        }

        function resume(scene) {
            var state = null;
            try { state = store_ && JSON.parse(store_.read()); }
            catch (error) { state = null; }
            if (!state || !state.checkpoint || typeof DataManager === "undefined") return false;
            (state.visited || []).forEach(function (id) { visited[id] = { at: 0, ctx: "play", remaining: 0, version: 0 }; });
            (state.interacted || []).forEach(function (key) { interacted[key] = true; });
            (state.blocked || []).forEach(function (id) { blockedMaps[id] = true; });
            (state.skip || []).forEach(function (key) { skipEvents[key] = true; });
            (state.commons || []).forEach(function (id) { seenCommons[id] = true; });
            menusDone = !!state.menus;
            context = state.context || "play";
            var froze = config.resume && config.resume.froze;
            if (froze && froze.map) {
                if (froze.event) skipEvents[froze.map + ":" + froze.event] = true;
                else if (froze.map !== state.checkpoint.map) blockedMaps[froze.map] = true;
            }
            api.draw();
            DataManager.setupNewGame();
            saves.add(state.checkpoint);
            if (typeof scene.fadeOutAll === "function") scene.fadeOutAll();
            restore(state.checkpoint, "Resumed after a freeze");
            return true;
        }

        return {
            playing: function () { return playing; },
            begin: begin,
            content: content,
            scene: otherScene,
            brokenMap: function (map) { return playing && brokenMap(map); },
            resume: resume,
            message: function () {
                // MV's allText reduces without a seed and throws on no text.
                var text = $gameMessage && Array.isArray($gameMessage._texts) ? $gameMessage._texts.join("\n") : "";
                if (text && !messages[text]) {
                    messages[text] = true;
                    progress();
                }
            },
            choice: function (index, count) {
                if (!playing) return index;
                checkpoint("choice");
                var interpreter = $gameMap._interpreter;
                var event = interpreter && interpreter.eventId ? interpreter.eventId() || null : null;
                var key = $gameMap.mapId() + ":" + event + ":" + count;
                var pick = chooseAvoiding(index, count, avoid[key]);
                lastChoice = { key: key, index: pick, at: Math.round(now() - started) };
                // The same menu again and again with nothing new shown.
                choiceRepeats[key] = (choiceRepeats[key] || 0) + 1;
                if (choiceRepeats[key] === 8) esc.expire();
                api.record("explore-choice", "Choice taken", {
                    map: $gameMap.mapId(), event: event, index: pick, count: count, ctx: context,
                    retried: pick !== index
                });
                return pick;
            },
            battle: function () {
                if (!playing || typeof $gameParty === "undefined") return;
                // Diagnostics only, in the disposable copy: the party survives.
                $gameParty.members().forEach(function (actor) {
                    if (actor.isDead && actor.isDead() && actor.revive) actor.revive();
                    var floor = Math.max(1, Math.floor(actor.mhp / 4));
                    if (actor.hp < floor) actor.setHp(floor);
                });
            },
            eventStarted: function (event) {
                if (!playing || !$gameMap) return;
                var map = $gameMap.mapId();
                var key = eventKey(map, event);
                if (target && target.id === event.eventId()) target = null;
                if (interacted[key]) return;
                interacted[key] = true;
                api.record("explore-interact", "Event started", {
                    map: map, event: event.eventId(), page: event._pageIndex + 1, trigger: event._trigger, ctx: context
                });
                progress();
            },
            stateChanged: function () { switchVersion++; },
            neverWaits: function () { if (playing) esc.expire(); },
            beforeMapCreate: function () {
                try {
                    applyRestore();
                } catch (error) {
                    api.record("explore-error", "Checkpoint restore failed", {
                        map: 0, stack: String(error && error.stack || error).slice(0, 2048)
                    });
                }
            },
            // A scene that fails on every update: restore a checkpoint from
            // another map, or hand over to the sweep.
            sceneFailed: function () {
                var t = now();
                if (!failing || t - failing.at > 5000) failing = { at: t, count: 0 };
                failing.count++;
                if (failing.count < 10) return false;
                failing = null;
                var map = $gameMap.mapId();
                stuck("Scene keeps failing", "restore");
                if (brokenMap(map)) return true;
                endPlay("scene-failed");
                return false;
            },
            command: function (interpreter) {
                var list = interpreter._list;
                if (list === lastList || !commonLists) return;
                lastList = list;
                var id = commonLists.get(list);
                if (id) seenCommons[id] = true;
            }
        };
    }

    return {
        meaningful: meaningful, transfersIn: transfersIn, resolveTransfer: resolveTransfer,
        buildGraph: buildGraph, graphDistance: graphDistance, field: field, routeTo: routeTo,
        nearestGoal: nearestGoal, selectTarget: selectTarget, escalation: escalation,
        checkpoints: checkpoints, chooseAvoiding: chooseAvoiding, controller: controller
    };
}());
if (typeof module !== "undefined" && module.exports && typeof SceneManager === "undefined") {
    module.exports = RPGMrtPlayer;
}
