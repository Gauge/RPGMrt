// Boots a synthetic MZ runtime that consumes one ExternMessage CSV record.
"use strict";
const assert = require("node:assert/strict");
global.window = {addEventListener() {}};
global.document = {};
global.Scene_Base = class Scene_Base {
    isStarted() { return true; }
};
global.Scene_Boot = class Scene_Boot extends Scene_Base {};
global.Scene_Title = class Scene_Title extends Scene_Base {
    commandNewGame() { SceneManager._scene = new Scene_Map(); }
};
global.Scene_Map = class Scene_Map extends Scene_Base {
    callMenu() { SceneManager._scene = new Scene_Menu(); }
};
class Scene_Menu extends Scene_Base {}
global.SceneManager = {
    _scene: new Scene_Boot(),
    isSceneChanging() { return false; },
    onSceneStart() {},
    pop() { this._scene = new Scene_Map(); },
};
let tick;
let clock = 0;
global.setInterval = callback => { tick = callback; return 1; };
global.clearInterval = () => { tick = undefined; };
Date.now = () => clock;
global.Bitmap = class Bitmap {};
global.WebAudio = class WebAudio {};
global.Graphics = {};
global.DataManager = {};
require("./js/plugins/RPGMrtBootGuard.js");

const message = require("./js/plugins/ExternMessage.js").loadCSVFile("unique/scene.csv");
assert.ok(message.includes(process.env.RPGMRT_FIXTURE_LINE), "CSV dialogue must load before the title");
assert.ok(message.includes(":voice[VoiceAsset,90]"));
assert.ok(message.includes(":page"));
SceneManager._scene = new Scene_Title();
SceneManager.onSceneStart();
// The guard lets the map run for 1 s before opening the menu.
for (let n = 0; n < 40 && tick; n++) {
    clock += 100;
    tick();
}
assert.equal(tick, undefined);
assert(SceneManager._scene instanceof Scene_Map);
