// Synthetic MV/MZ interfaces plus a tiny encrypted PNG-header fixture.
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const expectedKey = "00112233445566778899aabbccddeeff";
const header = Buffer.from("89504e470d0a1a0a0000000d49484452", "hex");
const key = Buffer.from(expectedKey, "hex");
const image = Buffer.from(header.map((byte, index) => byte ^ key[index]));
const listeners = {};
const leaveListeners = [];
const calls = [];

global.window = {
    addEventListener(name, fn, capture) {
        if (name === "beforeunload" && !capture) leaveListeners.push(fn);
        else listeners[name] = fn;
    },
    removeEventListener(name, fn) {
        assert.equal(name, "beforeunload");
        leaveListeners.splice(leaveListeners.indexOf(fn), 1);
    },
    alert(message) {
        assert.equal(this, window);
        calls.push(message);
    },
    confirm(message) {
        assert.equal(this, window);
        calls.push(message);
        return message === "Keep playing?";
    },
    prompt(message, value) {
        assert.equal(this, window);
        calls.push(message);
        return value;
    },
};
const nwWindow = {alert(message) { calls.push(message); }};
global.nw = {Window: {get() { return {window: nwWindow}; }}};
const errors = [];
if (process.argv.includes("--popups")) {
    console.error = (...args) => errors.push(args);
}
global.document = {};
if (process.argv.includes("--errors")) {
    document.fonts = {addEventListener(name, fn) { listeners["fonts-" + name] = fn; }};
}
global.Scene_Base = class Scene_Base {
    isStarted() { return true; }
};
global.Scene_Boot = class Scene_Boot extends Scene_Base {};
global.Scene_Title = class Scene_Title extends Scene_Base {
    commandNewGame() { SceneManager.goto(Scene_Map); }
};
global.Scene_Map = class Scene_Map extends Scene_Base {
    callMenu() {
        if (!process.env.SYNTHETIC_MV) SceneManager.push(CustomMenu);
    }
};
class Scene_Inventory extends Scene_Base {
    constructor() {
        super();
        if (process.env.SYNTHETIC_MENU_ERROR) throw new TypeError("private data");
    }
}
class CustomMenu extends Scene_Base {
    constructor() {
        super();
        const handlers = {
            storage: this.openInventory.bind(this),
            selectActor: this.chooseActor.bind(this),
            disabled: this.openInventory.bind(this),
        };
        this._commandWindow = {
            _list: Object.keys(handlers).map(symbol => ({symbol, enabled: symbol !== "disabled"})),
            _handlers: handlers,
            select(index) { assert.equal(index, 0); },
            callHandler(symbol) { handlers[symbol](); },
        };
    }
    openInventory() { SceneManager.push(Scene_Inventory); }
    chooseActor() { assert.fail("the menu walk must not choose an actor"); }
}
global.Scene_Menu = CustomMenu;
if (process.env.SYNTHETIC_MENU_OFF) {
    // The game turns the main menu off in its first map event, or, with
    // SYNTHETIC_MENU_OFF=late, part-way through the map's first second.
    global.$gameSystem = {
        isMenuEnabled() { return process.env.SYNTHETIC_MENU_OFF === "late" && clock < 700; },
    };
    Scene_Map.prototype.callMenu = () => assert.fail("the check must not open a disabled menu");
    global.Scene_Menu = class extends Scene_Base {
        constructor() { super(); assert.fail("the check must not open a disabled menu"); }
    };
}
global.SceneManager = {
    isCurrentSceneStarted() { return true; },
    _scene: new Scene_Boot(),
    _stack: [],
    isSceneChanging() { return false; },
    goto(scene) {
        this._scene = new scene();
        this.onSceneStart();
    },
    push(scene) {
        this._stack.push(this._scene.constructor);
        this.goto(scene);
    },
    pop() { this.goto(this._stack.pop()); },
    onSceneStart() { return 123; },
    catchException(error) { throw error; },
};

// Advance the real guard's scene and two-second timing logic without waiting
// on wall time in this synthetic engine.
let tick;
let clock = 0;
global.setInterval = callback => { tick = callback; return 1; };
global.clearInterval = () => { tick = undefined; };
Date.now = () => clock;
global.Bitmap = class Bitmap {
    _onError() { this.failed = true; }
};
global.WebAudio = class WebAudio {};
global.FontManager = {
    _urls: {Synthetic: "fonts/Synthetic.woff"},
    throwLoadError() {},
};
global.Graphics = {
    printError(name, message) { return this._makeErrorHtml(name, message); },
    _makeErrorHtml(name, message) { return name + message; },
};
const futureDiagnostics = process.argv.includes("--future-diagnostics");
const verifyLocalizedDiagnostics = futureDiagnostics || process.argv.includes("--localized-diagnostics");
function diagnosticNode(value, nodeName, id) {
    const node = {
        nodeName, id, firstChild: null, nextSibling: null,
        set textContent(text) {
            this.firstChild = { nodeType: 3, data: text, parentNode: this, nextSibling: null };
        },
    };
    node.textContent = value;
    return node;
}
if (verifyLocalizedDiagnostics) {
    Graphics.printError = function(name, message) {
        this._errorPrinter = { firstChild: diagnosticNode(name, "DIV", "errorName") };
        this._errorPrinter.firstChild.nextSibling = diagnosticNode(message, "DIV", "errorMessage");
        return 7;
    };
    Graphics.printLoadingError = function(url) {
        this._errorPrinter = { firstChild: diagnosticNode("Loading Error", "DIV") };
        const message = diagnosticNode("Failed to load: " + url.split("<")[0], "FONT");
        message.firstChild.nextSibling = diagnosticNode("parsed as markup", "CLIP");
        this._errorPrinter.firstChild.nextSibling = message;
        message.nextSibling = diagnosticNode("Retry", "BUTTON");
    };
    Graphics.showRetryButton = function() {
        this._errorPrinter.firstChild.nextSibling.nextSibling = diagnosticNode("Retry", "BUTTON");
    };
}
global.DataManager = {onLoad() {}};
let saved = 0;
global.StorageManager = {
    save() { saved++; },
    saveObject() { saved++; return Promise.resolve(); },
};
global.XMLHttpRequest = class XMLHttpRequest {
    open() { this.listeners = {}; }
    addEventListener(name, handler) { this.listeners[name] = handler; }
    send() {
        this.listeners.load();
        if (this.onload) this.onload();
    }
};
global.$dataSystem = JSON.parse(fs.readFileSync("data/System.json", "utf8"));

const list = fs.readFileSync("js/plugins.js", "utf8");
const plugins = JSON.parse(list.slice(list.indexOf("["), list.lastIndexOf("]") + 1));
assert.equal(plugins.find(plugin => plugin.description.includes("Synthetic plugin")).name, "Next");

if (process.env.SYNTHETIC_MV) delete Scene_Base.prototype.isStarted;
require("./js/plugins/RPGMrtBootGuard.js");
if (verifyLocalizedDiagnostics) {
    const resource = "audio/bgm/Álbum/$&-<clip>.ogg";
    const rows = () => {
        const values = [];
        for (let node = Graphics._errorPrinter.firstChild; node; node = node.nextSibling) {
            values.push(node.firstChild.data);
        }
        return values;
    };
    Graphics.printLoadingError(resource);
    if (futureDiagnostics) {
        // A newer diagnostic-text version leaves the stock page as it is.
        assert.deepEqual(rows(), ["Loading Error", "Failed to load: " + resource.split("<")[0], "Retry"]);
        process.exit(0);
    }
    assert.deepEqual(rows(), ["Aviso de carga", "No se pudo abrir " + resource, "Intentar otra vez"]);
    assert.equal(Graphics._errorPrinter.firstChild.nextSibling.firstChild.nextSibling, null);
    assert.equal(Graphics.printError("Failed to load", resource), 7);
    Graphics.showRetryButton();
    assert.deepEqual(rows(), ["Aviso de carga", "No se pudo abrir " + resource, "Intentar otra vez"]);
    Graphics.printError("Error", "Shared details");
    assert.deepEqual(rows(), ["Error", "Shared details"]);
}
if (process.argv.includes("--open-alert")) {
    window.alert("Boot message #1?\nSecond line");
}
if (process.argv.includes("--popups")) {
    require("./js/plugins/Next.js")();
    assert.deepEqual(calls, [
        "Message #1?\nSecond line", "Keep playing?", "Erase the save?",
        "Player name?", "Cancel?", "NW message",
    ]);
    assert.deepEqual(errors, Array(8).fill(["Same error", 42]));
    require("./js/plugins/TranslatorTextFit.js")();
    window.onbeforeunload = () => "Leave the game?";
    const leave = {returnValue: ""};
    listeners.beforeunload(leave);
    leave.returnValue = window.onbeforeunload(leave);
    leaveListeners.slice().forEach(listener => listener(leave));
    assert.equal(leave.returnValue, "Leave the game?");
}
if (process.argv.includes("--fatal")) {
    require("./js/plugins/Next.js").fatal();
}
assert.equal(SceneManager.onSceneStart(), 123);
DataManager.onLoad($dataSystem);
const decoded = Buffer.from($dataSystem.encryptionKey, "hex");
const bitmap = new Bitmap();
bitmap._url = "img/titles1/Synthetic.png";
if (decoded.length !== 16 || !image.map((byte, index) => byte ^ decoded[index]).equals(header)) {
    bitmap._onError();
    assert.equal(bitmap.failed, true, "the guard must forward the error to the engine");
} else {
    listeners["rpgmrt-fallback-font-loaded"]();
    SceneManager._scene = new Scene_Title();
    assert.equal(SceneManager.onSceneStart(), 123);
}
if (process.argv.includes("--errors")) {
    window.__rpgmrtLiveTableError();
    window.__rpgmrtLiveTableError();
    const error = new Error("unrelated text");
    assert.throws(() => SceneManager.catchException(error), value => value === error);
    listeners.error({error, filename: "js/plugins/Next.js"});
    listeners.unhandledrejection({reason: error});
    FontManager.throwLoadError("Synthetic");
    // A family the engine does not wait for is optional; GameFont is not.
    // A script a plugin adds is optional; one the plugin loader adds is not.
    listeners.error({target: {tagName: "SCRIPT", src: "js/plugins/extra/optional.js"}});
    listeners.error({target: {tagName: "SCRIPT", src: "js/plugins/Required.js", _url: "js/plugins/Required.js"}});
    listeners["fonts-loadingerror"]({fontfaces: [{family: "Optional Title"}, {family: '"GameFont"'}]});
    // A family MZ's FontManager registered is required too.
    listeners["fonts-loadingerror"]({fontfaces: [{family: "Synthetic"}]});
    const audio = new XMLHttpRequest();
    audio.open("GET", "audio/bgm/Synthetic.ogg");
    audio.status = 404;
    audio.send();
    const data = new XMLHttpRequest();
    data.open("GET", "data/Map001.json");
    data.status = 200;
    data.onload = () => JSON.parse("[");
    assert.throws(() => data.send(), SyntaxError);
}

StorageManager.save();
assert(StorageManager.saveObject() instanceof Promise);
if (process.env.RPGMRT_BOOT_CHECK === "1") {
    assert.equal(saved, 0, "boot check must leave existing saves alone");
    if (process.env.SYNTHETIC_EARLY_ERROR) {
        listeners.error({error: new TypeError("early"), filename: "js/plugins/Next.js"});
    }
    for (let n = 0; n < 60 && tick; n++) {
        clock += 100;
        tick();
        if (clock < 2200) {
            assert(!(SceneManager._scene instanceof Scene_Inventory));
        }
    }
    assert.equal(tick, undefined);
    if (!process.env.SYNTHETIC_MENU_ERROR) {
        assert(SceneManager._scene instanceof Scene_Map);
        assert.deepEqual(SceneManager._stack, []);
    }
} else {
    assert.equal(saved, 2, "normal play must retain the engine's storage");
    assert.equal(tick, undefined);
}
