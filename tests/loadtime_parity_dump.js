// Parity probe for tools/loadtime-parity.sh, added to the working copy as a plugin.
// Once the database is loaded it loads every map through
// DataManager.loadDataFile, the game's own path, records the parameters
// PluginManager stores and every CSV or TXT file under the data folder as
// fs and XMLHttpRequest read them, and writes it all to
// rpgmrt-parity-dump.json in the working copy's root. With the load-time
// plugin active it also measures the draw hooks' cost on a text-heavy
// window repainted every frame.
(function () {
    "use strict";
    var fs = require("fs");
    var path = require("path");

    function copyRoot() {
        var root = process.cwd();
        while (!fs.existsSync(path.join(root, ".rpgmrt-source"))) {
            var parent = path.dirname(root);
            if (parent === root) { return null; }
            root = parent;
        }
        return root;
    }

    function pad(id) {
        var text = String(id);
        while (text.length < 3) { text = "0" + text; }
        return text;
    }

    var root = copyRoot();
    if (!root) { return; }
    var out = { database: {}, maps: {}, missing: [], plugins: {}, texts: {} };

    function dataDir() {
        var www = path.join(root, "www", "data");
        return fs.existsSync(www) ? www : path.join(root, "data");
    }

    function textFiles(dir, prefix, found) {
        fs.readdirSync(dir).forEach(function (name) {
            var full = path.join(dir, name);
            var relative = prefix ? prefix + "/" + name : name;
            if (fs.statSync(full).isDirectory()) { textFiles(full, relative, found); }
            else if (/\.(csv|txt)$/i.test(name)) { found.push(relative); }
        });
        return found;
    }

    function readTexts() {
        var base = dataDir();
        var web = "data/";
        textFiles(base, "", []).forEach(function (relative) {
            var row = {};
            try { row.fs = fs.readFileSync(path.join(base, relative), "utf8"); } catch (e) { row.fs = null; }
            try {
                var xhr = new XMLHttpRequest();
                xhr.open("GET", web + relative, false);
                xhr.overrideMimeType("text/plain; charset=utf-8");
                xhr.send();
                row.xhr = xhr.status < 400 ? xhr.responseText : null;
            } catch (e) { row.xhr = null; }
            out.texts[relative] = row;
        });
    }

    // The draw hooks' cost per frame: a window repainted every frame with
    // database names (labels) through drawText and descriptions with an
    // actor name through drawTextEx, a PIXI.Text label, and direct canvas
    // text, as a text-heavy menu would draw them.
    function drawCost(done) {
        var lt = window.RPGMrtLoadTime && window.RPGMrtLoadTime.active;
        if (!lt || !lt.profile || typeof Window_Base !== "function") { done(); return; }
        var names = [], lines = [];
        [$dataItems, $dataSkills, $dataWeapons, $dataArmors, $dataStates].forEach(function (list) {
            (list || []).forEach(function (item) {
                if (item && item.name) { names.push(item.name); }
                if (item && item.description) { lines.push("\\N[1] " + item.description.split("\n")[0]); }
            });
        });
        if (!names.length) { done(); return; }
        var mz = typeof Utils !== "undefined" && Utils.RPGMAKER_NAME === "MZ";
        var win = mz ? new Window_Base(new Rectangle(0, 0, 816, 624)) : new Window_Base(0, 0, 816, 624);
        var label = typeof PIXI !== "undefined" && PIXI.Text ? new PIXI.Text(names[0]) : null;
        var context = win.contents && win.contents.context;
        var frames = [], frame = 0, rows = 24;
        lt.profile.on = true;
        function paint() {
            var before = lt.profile.ms, calls = lt.profile.calls, started = performance.now();
            win.contents.clear();
            for (var i = 0; i < rows; i++) {
                var n = (frame * rows + i) % names.length;
                win.drawText(names[n], 0, i * 24, 300);
                if (lines.length) { win.drawTextEx(lines[(frame * rows + i) % lines.length], 320, i * 24); }
                if (context) { context.fillText(names[(n + 1) % names.length], 0, 0); }
            }
            if (label) { label.text = names[frame % names.length]; label.updateText(false); }
            frames.push({ hooks: lt.profile.ms - before, calls: lt.profile.calls - calls,
                          paint: performance.now() - started });
            frame++;
            if (frame < 180) { requestAnimationFrame(paint); return; }
            lt.profile.on = false;
            var hooks = frames.slice(30).map(function (f) { return f.hooks; }).sort(function (a, b) { return a - b; });
            var paints = frames.slice(30).map(function (f) { return f.paint; }).sort(function (a, b) { return a - b; });
            var mean = function (list) { return list.reduce(function (a, b) { return a + b; }, 0) / list.length; };
            out.drawCost = {
                frames: hooks.length, rows_per_frame: rows, swaps_per_frame: frames[frames.length - 1].calls,
                hook_ms_mean: mean(hooks), hook_ms_p95: hooks[Math.floor(hooks.length * 0.95)],
                hook_ms_max: hooks[hooks.length - 1],
                paint_ms_mean: mean(paints), paint_ms_p95: paints[Math.floor(paints.length * 0.95)]
            };
            done();
        }
        requestAnimationFrame(paint);
    }

    function finish() {
        var lt = window.RPGMrtLoadTime && window.RPGMrtLoadTime.active;
        if (lt && lt.display) { out.drawTable = lt.display.stats(); }
        fs.writeFileSync(path.join(root, "rpgmrt-parity-dump.json.tmp"), JSON.stringify(out));
        fs.renameSync(path.join(root, "rpgmrt-parity-dump.json.tmp"), path.join(root, "rpgmrt-parity-dump.json"));
    }

    function loadMaps(ids, index) {
        if (index >= ids.length) {
            try { readTexts(); } catch (e) { out.textsError = String(e && e.message); }
            try { drawCost(finish); } catch (e) { out.drawCostError = String(e && e.message); finish(); }
            return;
        }
        var src = "Map" + pad(ids[index]) + ".json";
        window.$rpgmrtParityMap = undefined;
        DataManager.loadDataFile("$rpgmrtParityMap", src);
        var waited = 0;
        var timer = setInterval(function () {
            waited += 10;
            if (window.$rpgmrtParityMap) {
                clearInterval(timer);
                out.maps[src] = JSON.parse(JSON.stringify(window.$rpgmrtParityMap));
                loadMaps(ids, index + 1);
            } else if (waited > 5000) {
                clearInterval(timer);
                out.missing.push(src);
                loadMaps(ids, index + 1);
            }
        }, 10);
    }

    var timer = setInterval(function () {
        if (!DataManager.isDatabaseLoaded || !DataManager.isDatabaseLoaded()) { return; }
        clearInterval(timer);
        DataManager._databaseFiles.forEach(function (file) {
            out.database[file.src] = JSON.parse(JSON.stringify(window[file.name]));
        });
        out.plugins = JSON.parse(JSON.stringify(PluginManager._parameters || {}));
        var ids = [];
        ($dataMapInfos || []).forEach(function (info, id) { if (info) { ids.push(id); } });
        loadMaps(ids, 0);
    }, 50);
})();
