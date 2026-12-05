using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Text;
using System.Threading;
using RPGTTranslate;
using XUnity.AutoTranslator.Plugin.Core.Endpoints;

// Stand-ins for the engine's text, its rectangle and its canvas.
class Rect { public float x => -width / 2; public float width { get; set; } public float height { get; set; } }
class Transform(float width, float height)
{
    public Rect rect { get; } = new() { width = width, height = height };
    public Vector lossyScale { get; } = new();
    public Transform parent { get; set; }
    public Vector position { get; } = new() { x = 0, y = 0 };
    public Vector pivot { get; } = new() { x = 0.5f };
    public bool Image, Canvas;
    public static bool ByName = true;
    public object GetComponent(string name) => !ByName ? throw new MissingMethodException() : name == "Image" && Image || name == "Canvas" && Canvas ? this : null;
    public object GetComponent<T>() => Image && typeof(T) == typeof(UnityEngine.UI.Image) ? this : null;
}
class Vector { public float x = 1, y = 1; }
class Canvas { public Transform transform { get; } = new(1280, 720); public float scaleFactor => 1; public int renderMode => 0; public Rect pixelRect { get; } = new() { width = 1280, height = 720 }; }
class Label
{
    public string text { get; set; }
    public int fontSize { get; set; }
    public int horizontalOverflow { get; set; }
    public int verticalOverflow { get; set; }
    public int alignment { get; set; }
    public bool resizeTextForBestFit { get; set; }
    public int resizeTextMinSize { get; set; }
    private Transform rectangle;
    public bool Removed;
    public Transform rectTransform { get => Removed ? throw new NullReferenceException() : rectangle; set => rectangle = value; }
    public Canvas canvas { get; } = new();
    public Font font { get; } = new();
    public int Unknown;
    public float preferredWidth { get { if (font.Lacks(text)) Unknown++; return text.Length * fontSize / 2f; } }
    public float preferredHeight => fontSize * 1.2f * (horizontalOverflow == 1 ? 1 : (float)Math.Ceiling(preferredWidth / rectTransform.rect.width));
    public float pixelsPerUnit => 1;
    public Generator cachedTextGeneratorForLayout => new();
    public int GetGenerationSettings(Point extents) => fontSize;
}
class Font
{
    public string Missing = "";
    public bool Lacks(string text) => text.IndexOfAny(Missing.ToCharArray()) >= 0;
    public bool HasCharacters(string text, out uint[] missing, bool searchFallbacks, bool tryAddCharacter) { missing = null; return !Lacks(text); }
}
struct Point { }
// The engine's text, and a game's own kinds of it.
class EngineText { protected string shown = ""; public virtual string text { get => shown; set => shown = value; } }
class StrictText : EngineText { public override string text { get => base.text; set => throw new InvalidOperationException(); } }
class HiddenText : EngineText { public new string text { get => base.text; set => throw new InvalidOperationException(); } }
class Generator { public float GetPreferredWidth(string text, int size) => text.Length * size / 2f; }
// TextMesh Pro's.
class Size { public float width { get; set; } public float height { get; set; } }
class Glyph { public Size metrics { get; set; } }
class Letter { public Glyph glyph { get; set; } }
class MeshFont
{
    public string Others = "";
    public Dictionary<uint, Letter> characterLookupTable { get; } = [];
    public void Add(char c, float size) => characterLookupTable[c] = new() { glyph = new() { metrics = new() { width = size, height = size } } };
    public bool HasCharacters(string text, out uint[] missing, bool searchFallbacks, bool tryAddCharacter) { missing = null; return text.All(c => characterLookupTable.ContainsKey(c) || Others.Contains(c)); }
}
class Mesh { public MeshFont font { get; } = new(); public string text { get; set; } = ""; public bool isRightToLeftText { get; set; } public Transform rectTransform { get; } = new(200, 50); }
class Info { public string TranslatedText { get; set; } }

namespace UnityEngine.UI { class Image { } }

// Plain checks with no test framework, so building needs no extra packages.
static class Program
{
    static int failures;

    static void Check(bool ok, string what)
    {
        if (!ok) failures++;
        Console.WriteLine((ok ? "ok    " : "FAIL  ") + what);
    }

    static bool Until(Func<bool> done, int ms = 5000)
    {
        for (var clock = Stopwatch.StartNew(); clock.ElapsedMilliseconds < ms; Thread.Sleep(5))
            if (done()) return true;
        return done();
    }

    static Batcher Client(App app, int timeoutMs = 2000, List<string> log = null) =>
        new Batcher(app.Connection, () => app.Connection, m => { lock (app) log?.Add(m); }, timeoutMs, 0.05);

    static void Refused()
    {
        foreach (var ui in new EngineText[] { new StrictText(), new HiddenText() })
            Check(Setter.SetAsEngine(ui, "Start") && ui.text == "Start", "sets a text that refuses its own property: " + ui.GetType().Name);
        Check(!Setter.SetAsEngine(new EngineText(), "Start"), "leaves another failure of the engine's text alone");
    }

    static int Main(string[] args)
    {
        if (args.Length > 0) return Ask(args[0], args.Skip(1));
        Addresses();
        JsonText();
        CodeChecks();
        Batches();
        BadAnswers();
        Errors();
        Outage();
        Fitting();
        RightToLeft();
        Typed();
        Refused();
        Xunity();
        Console.WriteLine(failures == 0 ? "all passed" : failures + " failed");
        return failures == 0 ? 0 : 1;
    }

    static void Fitting()
    {
        var unfit = new List<string>();
        var ready = false;
        var started = 0;
        var settings = new Fit.Settings();
        var fit = new Fit(settings, unfit.Add, _ =>
        {
            if (!ready) throw new System.Reflection.TargetInvocationException(new NullReferenceException());
            started++;
        });
        // What XUnity does when it puts a translation in.
        object Translate(Label ui, object info, string text)
        {
            var place = fit.Before(ui, info);
            ui.text = text;
            if (place != null) fit.Apply(ui, info, text, place);
            fit.NextFrame();
            return info;
        }
        Label Button(string text, bool wraps = false) =>
            new() { text = text, fontSize = 30, horizontalOverflow = wraps ? 0 : 1, rectTransform = new(200, 50) };

        var ui = Button("ab");
        Translate(ui, new(), "abcdefgh");
        Check(ui.fontSize == 30, "text that fits keeps its size");
        ui = Button("ab");
        var info = Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.fontSize < 30 && ui.preferredWidth <= 201 && ui.text.Length == 16, "longer text is drawn smaller, and whole");
        var size = ui.fontSize;
        fit.Changed(ui, info);
        Check(ui.fontSize == size, "the same text keeps its smaller size");
        Translate(ui, info, "abcdefghijklmnop");
        Check(ui.fontSize == size, "the same text set again gets the same size");
        ui.text = "cd";
        fit.Changed(ui, info);
        Check(ui.fontSize == 30, "the game's next text gets its own size");
        info = Translate(ui, info, "abcdefghijklmnop");
        ui.fontSize = 12;
        ui.text = "cd";
        fit.Changed(ui, info);
        Check(ui.fontSize == 12, "a size the game has set since stays");

        ui = Button("ab", true);
        Translate(ui, new(), "abcd efgh ijkl mnop qrst uvwx yz");
        Check(ui.fontSize < 30 && ui.preferredHeight <= 51, "wrapped text stays within the height");
        ui = Button("ab", true);
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.preferredWidth <= 201, "a word is not broken to fit");
        ui = new() { text = "abcd", fontSize = 30, horizontalOverflow = 1, rectTransform = new(60, 36) { parent = new(400, 60) } };
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.fontSize == 30, "text may use the box around its own rectangle");
        Translate(ui, new(), new string('a', 40));
        Check(ui.preferredWidth <= 401 && ui.fontSize < 30, "text stays within the box around it");

        ui = new() { text = "ab", fontSize = 30, horizontalOverflow = 1, rectTransform = new(200, 50) { parent = new(50, 12) { Image = true } } };
        ui.rectTransform.parent.lossyScale.x = 5;
        Translate(ui, new(), "abcdefgh");
        Check(ui.fontSize == 30, "a picture with a scale of its own is as wide as it looks");

        ui = Button("ab");
        ui.Removed = true;
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.fontSize == 30 && fit.Draw(ui, new Info(), "\u05d0\u05d1") == "\u05d1\u05d0", "text that the game has removed is drawn and keeps its size");

        ui = Button("\u3042\u3044");
        ui.font.Missing = ui.text;
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.Unknown == 0 && ui.preferredWidth <= 201, "text is not measured in a font that lacks its letters");

        var mesh = new Mesh { font = { Others = "\u00ea" } };
        foreach (var c in "e\u00ea\u00e8 ") mesh.font.Add(c, c == 'e' ? 20 : 0);
        fit.Draw(mesh, new Info(), "e \u00ea\u00e8");
        Check(!mesh.font.characterLookupTable.ContainsKey('\u00ea'), "an empty letter comes from another font");
        Check(mesh.font.characterLookupTable.Count == 3, "other letters stay, and an empty one that no font has");

        void Stand() { fit.Settle(); fit.Settle(); }
        var screen = new Transform(1280, 720) { Canvas = true };
        ui = new() { text = "ab", fontSize = 30, alignment = 4, rectTransform = new(200, 50) { parent = screen } };
        ui.rectTransform.position.x = 600;
        info = Translate(ui, new(), "abcdefgh");
        fit.Settle();
        Check(ui.fontSize == 30, "text that may still move is left alone");
        Stand();
        Check(ui.fontSize < 30 && ui.preferredWidth <= 81, "text stays on the screen");
        size = ui.fontSize;
        ui.text = "ab";
        Translate(ui, info, "abcdefgh");
        Check(ui.fontSize == size, "and is as large at once when the game sets it again");
        ui = new() { text = "ab", fontSize = 30, alignment = 4, rectTransform = new(200, 50) { parent = new(20, 20) { Image = true, parent = screen } } };
        ui.rectTransform.position.x = 40;
        Translate(ui, new(), "abcdefgh");
        Stand();
        Check(ui.preferredWidth <= 61, "text stays beside the picture that it explains");

        var menu = new Transform(400, 400) { parent = screen };
        Label Item(int y, string text)
        {
            var label = new Label { text = "ab", fontSize = 30, horizontalOverflow = 1, alignment = 4, rectTransform = new(200, 50) { parent = menu } };
            label.rectTransform.position.y = y;
            Translate(label, new(), text);
            return label;
        }
        var items = new[] { Item(0, "abc"), Item(60, "abcdefghijklmnop"), Item(120, "abcd") };
        Stand();
        Check(items[0].fontSize < 30 && items.All(item => item.fontSize == items[0].fontSize), "the items of a menu share one size");
        var apart = Item(400, "abc");
        apart.rectTransform.position.x = 300;
        Stand();
        Check(apart.fontSize == 30, "text that stands elsewhere keeps its own");

        settings.Enabled = false;
        ui = Button("ab");
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.fontSize == 30, "nothing is fitted when the player turns it off");
        settings.Enabled = true;
        settings.OneLine = false;
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.fontSize == 30, "nor one line when that is off");
        settings.OneLine = true;
        var folder = Directory.CreateTempSubdirectory().FullName;
        File.WriteAllText(Path.Combine(folder, Connection.FileName), "{\"fit\":{\"enabled\":false,\"minFontSize\":14,\"fitMultiLine\":false}}");
        var read = Fit.Settings.Load(folder);
        Check(!read.Enabled && read.OneLine && !read.MoreLines && read.Smallest == 14, "the settings come from the app's file");
        File.WriteAllText(Path.Combine(folder, Connection.FileName), "{\"fit\":null}");
        read = Fit.Settings.Load(folder);
        Check(read.Enabled && read.OneLine && read.MoreLines && read.Smallest == 8, "and have defaults");
        Directory.Delete(folder, true);

        ui = new() { text = "ab", fontSize = 30, horizontalOverflow = 1, rectTransform = new(500, 50) { parent = new(200, 50) { Image = true } } };
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.preferredWidth <= 201, "text stays on its button, even if its rectangle does not");
        ui = new() { text = "abcdefghijklmn", fontSize = 30, horizontalOverflow = 1, rectTransform = new(500, 50) { parent = new(200, 50) { Image = true } } };
        Translate(ui, new(), new string('a', 20));
        Check(ui.preferredWidth <= 211, "also if the game's own text fills it");
        Transform.ByName = false;
        ui = new() { text = "ab", fontSize = 30, horizontalOverflow = 1, rectTransform = new(500, 50) { parent = new(200, 50) { Image = true } } };
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.preferredWidth <= 201, "also in a game that can't find the button by name");
        Transform.ByName = true;

        ui = Button("ab");
        Translate(ui, new(), "abcdefghijklmnop");
        Check(ui.preferredWidth <= 201 && started == 0, "text fits before XUnity is ready");
        ready = true;
        ui = Button("ab");
        var later = new object();
        var place0 = fit.Before(ui, later);
        for (var i = 0; i < 2; i++) fit.Apply(ui, later, "ab", place0);
        fit.NextFrame();
        Check(started == 1, "and is looked at again once it is");

        ui = Button("ab");
        ui.rectTransform = new(0, 0);
        var early = new object();
        var room = fit.Before(ui, early);
        ui.text = "abcdefghijklmnop";
        fit.Apply(ui, early, ui.text, room);
        ui.rectTransform = new(200, 50);
        fit.NextFrame();
        Check(ui.preferredWidth <= 201, "text fits a place that the engine lays out later");

        // Its plugin class does not load outside a game.
        using var dll = new PEReader(File.OpenRead(typeof(ITranslateEndpoint).Assembly.Location));
        var xunity = dll.GetMetadataReader();
        foreach (var (name, wanted) in new[] { ("SetText", "ui text isTranslated info"), ("TranslateOrQueueWebJob", "ui info") })
        {
            var found = xunity.TypeDefinitions.Select(xunity.GetTypeDefinition)
                .Where(t => xunity.GetString(t.Name) == "AutoTranslationPlugin")
                .SelectMany(t => t.GetMethods()).Select(xunity.GetMethodDefinition)
                .Where(m => xunity.GetString(m.Name) == name).ToArray();
            Check(found.Length == 1 && !wanted.Split(' ').Except(found[0].GetParameters().Select(p => xunity.GetString(xunity.GetParameter(p).Name))).Any(),
                "XUnity still has " + name);
        }

        var waits = xunity.MethodDefinitions.Select(xunity.GetMethodDefinition).Where(m => xunity.GetString(m.Name) == "WaitForTextStablization")
            .Select(m => string.Join(" ", m.GetParameters().Select(xunity.GetParameter).Where(p => p.SequenceNumber > 0).Select(p => xunity.GetString(p.Name))));
        Check(waits.Count(names => names == "ui info delay maxTries currentTries onTextStabilized onMaxTriesExceeded") == 1, "XUnity still has WaitForTextStablization");
        Check(xunity.TypeDefinitions.Select(xunity.GetTypeDefinition).Where(t => xunity.GetString(t.Name) == "ComponentExtensions")
            .SelectMany(t => t.GetMethods()).Count(m => xunity.GetString(xunity.GetMethodDefinition(m).Name) == "GetText") == 1, "XUnity still has GetText");

        Check(xunity.TypeDefinitions.Select(xunity.GetTypeDefinition).Where(t => xunity.GetString(t.Name) == "TextTranslationInfo")
            .SelectMany(t => t.GetProperties()).Any(p => xunity.GetString(xunity.GetPropertyDefinition(p).Name) == "TranslatedText"), "XUnity still has TranslatedText");

        Check(unfit.Count == 0, "nothing is reported that fits");
        ui = Button("ab");
        info = Translate(ui, new(), new string('a', 100));
        Check(ui.fontSize == 10 && ui.verticalOverflow == 1 && unfit.Count == 1, "text that never fits stays readable, uncut, and is reported");
        fit.Restore(ui, info);
        ui.text = "ab";
        ui.rectTransform.lossyScale.y = 2;
        info = Translate(ui, info, new string('a', 100));
        Check(ui.fontSize == 5, "an object's scale counts for the smallest size");
        fit.Restore(ui, info);
        Check(ui.fontSize == 30 && ui.verticalOverflow == 0, "everything goes back");
        ui = Button("ab");
        ui.fontSize = 7;
        Translate(ui, new(), new string('a', 100));
        Check(ui.fontSize == 7, "the game's own small text is not made larger");
        ui = Button("ab");
        ui.resizeTextForBestFit = true;
        ui.resizeTextMinSize = 20;
        info = Translate(ui, new(), new string('a', 100));
        Check(ui.fontSize == 30 && ui.resizeTextMinSize == 10, "text that the engine fits itself may become smaller");
        ui.text = "cd";
        fit.Changed(ui, info);
        Check(ui.resizeTextMinSize == 20, "and the game's own limit returns");
    }

    static void Typed()
    {
        var typing = new Typing();
        var now = 0.0;
        // How long after its last change each text is taken for complete. Frames take 0.01 seconds.
        List<(string Text, double After)> Show(Typing.Shown shown, params (string Text, double For)[] steps)
        {
            var found = new List<(string, double)>();
            double changed = 0;
            string text = null;
            System.Collections.IEnumerator wait = null;
            foreach (var step in steps)
            {
                text = step.Text;
                changed = now;
                for (var end = now + step.For; now < end; now += 0.01)
                {
                    // XUnity starts to wait when the game sets a text, unless it waits already.
                    if (wait == null && changed == now) wait = typing.Wait(shown, () => text, () => now, 60, t => found.Add((t, now - changed)), () => { });
                    if (wait != null && !wait.MoveNext()) wait = null;
                }
            }
            return found;
        }
        (string, double)[] Letters(string line, double pause = 0.15) =>
            Enumerable.Range(1, line.Length).Select(i => (line[..i], i == line.Length ? 3 : char.IsLetter(line[i - 1]) ? 0.04 : pause)).ToArray();

        var one = Show(new(), ("Start", 2));
        Check(one.Count == 1 && one[0].After < 0.25, "text in one piece does not wait long");

        var ui = new Typing.Shown();
        const string line = "Well, well, well. Who is there?";
        var first = Show(ui, Letters(line));
        Check(first.Count == 1 && first[0].Text == line && first[0].After < 0.95, "a typed line is taken once, as a whole");
        Show(ui, Letters(line));
        var later = Show(ui, Letters(line));
        Check(later.Count == 1 && later[0].Text == line && later[0].After < 0.35, "sooner, once the game's pauses are known");
        Check(Show(new(), Letters(line)).Count == 1, "also in another window");
        Show(ui, Letters(line, 0.5));
        Check(Show(ui, Letters(line, 0.5)).Count == 1, "longer pauses are learned as well");

        var counter = new Typing.Shown();
        Show(counter, ("Time: 13", 0.5), ("Time: 12", 0.5));
        Check(Show(counter, ("Time: 11", 0.5), ("Time: 10", 0.5), ("Time: 9", 0.5)).Count == 0, "a counter is not taken at each number");
        Check(Show(new(), ("<a>H</a>ello", 0.1), ("H<a>e</a>llo", 0.5), ("He<a>l</a>lo", 2)).Count == 1, "nor text that appears letter by letter");
    }

    static void RightToLeft()
    {
        void Same(string found, string wanted, string what) =>
            Check(found == wanted, what + (found == wanted ? "" : ": " + string.Join(" ", found.Select(c => ((int)c).ToString("X4")))));
        // Unicode's own data: each form stands for its letter, in this order.
        Same(Rtl.Join("\u0628\u0628\u0628 \u0628"), "\uFE91\uFE92\uFE90 \uFE8F", "Arabic letters join");
        Same(Rtl.Join("\u062F\u0628\u0621\u0628"), "\uFEA9\uFE8F\uFE80\uFE8F", "but not after a letter that joins only before");
        Same(Rtl.Join("\u0628\u0644\u0627 \u0644\u0623"), "\uFE91\uFEFC \uFEF7", "lam and alef are one letter");
        Same(Rtl.Join("\u0628\u064E<b>\u0628</b>"), "\uFE91\u064E<b>\uFE90</b>", "marks and tags do not part letters");
        var all = string.Concat(Enumerable.Range(0x621, 0x2A).Select(c => (char)c).Where(char.IsLetter).Where(c => c < '\u063B' || c > '\u0640'));
        Check(all.All(c => Rtl.Join(c.ToString()).Normalize(NormalizationForm.FormKC) == c.ToString()), "every letter keeps its own form");
        Check(all.All(c => Rtl.Join("\u0628" + c + "\u0628").Normalize(NormalizationForm.FormKC) == "\u0628" + c + "\u0628"), "within words too");

        const string a = "\u05D0", b = "\u05D1", c = "\u05D2";
        string Seen(string text) => Rtl.Draw(text, false, null);
        Same(Seen(a + b + " " + c), c + " " + b + a, "Hebrew runs from right to left");
        Same(Seen(a + " HP 12.5 " + b), b + " HP 12.5 " + a, "Latin words and numbers do not");
        Same(Seen(a + " (50%) " + b), b + " (50%) " + a, "brackets open towards their text");
        Same(Seen("<b>" + a + b + "</b> " + c), c + " <b>" + b + a + "</b>", "tags stay around their text");
        Same(Seen(a + "\n" + b + c), a + "\n" + c + b, "lines keep their order");
        Same(Seen("\n" + a + "\n\n" + b), "\n" + a + "\n\n" + b, "empty lines stay, also the first");
        Same(Rtl.Draw(a + b + " HP " + c, true, null), a + b + " PH " + c, "TextMesh Pro orders the rest itself");
        Same(Rtl.Draw(a + a + " " + b + b + " " + c, false, t => t.Length <= 5), b + b + " " + a + a + "\n" + c, "text breaks before it is put in order");

        var fit = new Fit(new Fit.Settings(), _ => { }, _ => { });
        var info = new Info { TranslatedText = a + b };
        var mesh = new Mesh { text = "x" };
        fit.Before(mesh, info);
        mesh.text = fit.Draw(mesh, info, a + b);
        Check(mesh.isRightToLeftText && info.TranslatedText == mesh.text, "TextMesh Pro draws from right to left");
        mesh.text = "y";
        fit.Changed(mesh, info);
        Check(!mesh.isRightToLeftText, "and the game's next text does not");
        var label = new Label { text = "x", fontSize = 10, rectTransform = new(25, 50) };
        Same(fit.Draw(label, info = new Info(), a + a + " " + b + b + " " + c), b + b + " " + a + a + "\n" + c, "older text gets its lines");
        Same(fit.Draw(label, info, info.TranslatedText), info.TranslatedText, "and is not turned round twice");
        Check(fit.Draw(label, info, "abc") == "abc", "other text is not touched");
        Same(fit.Draw(label, new Info(), a + b), b + a, "the same word is drawn for each kind of text");

        label = new Label { text = "ab", fontSize = 30, horizontalOverflow = 1, rectTransform = new(200, 50) };
        info = new Info();
        foreach (var length in new[] { 4, 10 })
        {
            label.text = "ab";
            label.rectTransform = new(200, 50);
            var place = fit.Before(label, info);
            label.text = fit.Draw(label, info, string.Concat(Enumerable.Repeat(a, length)));
            fit.Apply(label, info, label.text, place);
            label.rectTransform = new(100, 50);
            fit.NextFrame();
        }
        Check(label.preferredWidth <= 101, "each new text is looked at again");
    }

    static void Addresses()
    {
        bool Allowed(string url, string token = "t")
        {
            try { new Connection(url, token); return true; }
            catch (InvalidOperationException) { return false; }
        }
        foreach (var url in new[] { "http://127.0.0.1:5000/x", "http://127.8.9.1:1/", "http://[::1]:5000/x" })
            Check(Allowed(url), "allows " + url);
        foreach (var url in new[] { null, "", "x", "http://localhost:5000/", "http://192.168.1.2/", "http://0.0.0.0:5000/", "https://127.0.0.1/",
            "http://127.0.0.1@example.com/", "http://127.0.0.1.example.com/", "http://[2001:db8::1]/", "file:///127.0.0.1" })
            Check(!Allowed(url), "refuses " + (url ?? "null"));
        Check(!Allowed("http://127.0.0.1/", ""), "refuses an empty token");
        Check(!Allowed("http://127.0.0.1/", "a\r\nX: y"), "refuses a token with a line break");

        var folder = Directory.CreateTempSubdirectory().FullName;
        File.WriteAllText(Path.Combine(folder, Connection.FileName), "{\"url\":\"http://127.0.0.1:7/f\",\"token\":\"file\",\"new\":1}");
        Check(Connection.Load(folder).Token == "file", "reads the file");
        Environment.SetEnvironmentVariable(Connection.UrlVariable, "http://127.0.0.1:8/e");
        Environment.SetEnvironmentVariable(Connection.TokenVariable, "env");
        Check(Connection.Load(folder).Token == "env", "the environment wins over the file");
        Environment.SetEnvironmentVariable(Connection.UrlVariable, null);
        Environment.SetEnvironmentVariable(Connection.TokenVariable, null);
        Directory.Delete(folder, true);
    }

    static void JsonText()
    {
        var text = "a\"\\\n\t\u0001é漢😀";
        var to = new StringBuilder();
        Json.Quote(to, text);
        Check((string)Json.Parse(to.ToString()) == text, "JSON text survives a round trip");
        foreach (var bad in new[] { "", "{", "[1,]", "{\"a\" 1}", "\"a", "tru", "1 2", new string('[', 5000) })
        {
            var threw = false;
            try { Json.Parse(bad); } catch (FormatException) { threw = true; }
            Check(threw, "refuses bad JSON " + bad.Substring(0, Math.Min(8, bad.Length)));
        }
    }

    static void CodeChecks()
    {
        bool Intact(string from, string to) => Codes.Intact(Codes.In(from), to);
        Check(Intact("<b>x</b> ZMCZ", "<b>y</b> ZMCZ"), "keeps tags and placeholders");
        Check(Intact("ZMCZ a ZMDZ", "ZMDZ b ZMCZ"), "placeholders may change order");
        Check(Intact("<color=red>a</color><color=#fff>b</color>", "<color=#fff>b</color><color=red>a</color>"), "whole coloured parts may change order");
        Check(Intact("<#ff0000>a</color>b<i>c</i>", "<i>c</i><#ff0000>a</color>"), "a short colour tag closes with </color>");
        Check(!Intact("<b>x</b>", "x"), "refuses a lost tag");
        Check(!Intact("x ZMCZ", "x"), "refuses a lost placeholder");
        Check(!Intact("x ZMCZ", "x ZMDZ"), "refuses a changed placeholder");
        Check(!Intact("x ZM`Z", "x"), "knows 32 placeholders");
        Check(!Intact("x", "<b>x</b>"), "refuses an added tag");
        Check(!Intact("<b>x</b>", "</b>x<b>"), "refuses a tag closed before it opens");
        Check(Codes.In("<注意> 1 < 2").Count == 0, "plain angle brackets are text");
    }

    static void Batches()
    {
        using var app = new App();
        var batcher = Client(app);
        var lines = Enumerable.Range(0, 70).Select(i => batcher.Add("ja", "en", "line " + i)).ToList();
        Check(Until(() => lines.All(l => l.Result != null)), "every line is answered");
        Check(lines.Select((l, i) => l.Result == "EN line " + i).All(x => x), "each line gets its own answer");
        Check(app.Sizes.OrderBy(x => x).SequenceEqual(new[] { 6, 32, 32 }), "70 lines travel as 32 + 32 + 6");
        Check(app.Last.Contains("\"v\":1,\"from\":\"ja\",\"to\":\"en\",\"lines\":[{\"id\":"), "the request has the documented shape");
        Check(app.Tokens.All(t => t == "Bearer secret"), "every request carries the token");

        // A slow batch must not hold up lines that arrive later.
        app.Answer = (ids, texts) => { if (texts[0] == "slow") Thread.Sleep(800); return App.Good(ids, texts); };
        var slow = batcher.Add("ja", "en", "slow");
        Thread.Sleep(120);
        var quick = batcher.Add("ja", "en", "quick");
        Check(Until(() => quick.Result != null, 500) && slow.Result == null, "a slow reply does not hold up later lines");
        Check(Until(() => slow.Result != null), "the slow reply is used");
        Check(batcher.Add("ja", "en", "half \ud83d").Id == 0, "half a surrogate pair is never sent");
    }

    static void BadAnswers()
    {
        // Every first reply is wrong in one way. The line must stay unanswered, then succeed.
        var bad = new Dictionary<string, Func<double[], string[], string>>
        {
            ["an empty answer"] = (ids, _) => Reply(ids.Select(i => $"{{\"id\":{i},\"text\":\" \"}}")),
            ["a null answer"] = (ids, _) => Reply(ids.Select(i => $"{{\"id\":{i},\"text\":null}}")),
            ["no answers"] = (_, _) => Reply(new string[0]),
            ["too few answers"] = (ids, t) => Reply(ids.Take(1).Select(i => $"{{\"id\":{i},\"text\":\"EN a <b>ZMCZ</b>\"}}")),
            ["answers for other lines"] = (ids, _) => Reply(ids.Select(i => $"{{\"id\":{i + 900},\"text\":\"wrong\"}}")),
            ["two answers for one line"] = (ids, _) => Reply(ids.Concat(ids).Select(i => $"{{\"id\":{i},\"text\":\"EN a <b>ZMCZ</b>\"}}")),
            ["a lost code"] = (ids, _) => Reply(ids.Select(i => $"{{\"id\":{i},\"text\":\"wrong\"}}")),
            ["another version"] = (_, _) => "{\"v\":2,\"lines\":[]}",
            ["broken JSON"] = (_, _) => "{\"v\":1,",
            ["an empty body"] = (_, _) => "",
        };
        foreach (var (name, reply) in bad)
        {
            using var app = new App();
            var first = true;
            app.Answer = (ids, texts) => { if (!first) return App.Good(ids, texts); first = false; return reply(ids, texts); };
            var batcher = Client(app);
            var lines = new[] { "a", "b", "c" }.Select(t => batcher.Add("ja", "en", t + " <b>ZMCZ</b>")).ToList();
            Check(Until(() => lines.All(l => l.Result != null)) && lines.Select(l => l.Result).SequenceEqual(new[] { "a", "b", "c" }.Select(t => "EN " + t + " <b>ZMCZ</b>")),
                name + " is retried and never used");
        }
        using var newer = new App();
        newer.Answer = (ids, texts) => "{\"v\":1,\"later\":{\"a\":[1,true]},\"lines\":[" + string.Join(",", ids.Select((id, i) => $"{{\"id\":{id},\"text\":\"EN {texts[i]}\",\"why\":[]}}")) + "]}";
        var line = Client(newer).Add("ja", "en", "x");
        Check(Until(() => line.Result == "EN x"), "fields from a newer app are ignored");
    }

    static string Reply(IEnumerable<string> lines) => "{\"v\":1,\"lines\":[" + string.Join(",", lines) + "]}";

    static void Errors()
    {
        foreach (var status in new[] { 302, 400, 401, 404, 500, 503 })
        {
            using var app = new App();
            using var other = new App();
            app.Redirect = other.Connection.Url.ToString();
            var left = 3;
            app.Status = _ => left-- > 0 ? status : 200;
            var line = Client(app).Add("ja", "en", "x");
            Check(Until(() => line.Result == "EN x") && other.Sizes.Count == 0, "status " + status + " is retried");
        }
        using (var app = new App())
        {
            // One line the app always chokes on must not take the others with it.
            app.Status = texts => texts.Contains("poison") ? 500 : 200;
            var batcher = Client(app);
            var lines = new[] { "a", "poison", "b" }.Select(t => batcher.Add("ja", "en", t)).ToList();
            Check(Until(() => lines[0].Result != null && lines[2].Result != null) && lines[1].Result == null, "a line the app rejects does not block the others");
        }
        using (var app = new App())
        {
            var first = true;
            app.Answer = (ids, texts) => { if (first) { first = false; Thread.Sleep(1200); } return App.Good(ids, texts); };
            var line = Client(app, timeoutMs: 300).Add("ja", "en", "x");
            Check(Until(() => line.Result == "EN x"), "a timeout is retried");
        }
        using (var app = new App())
        {
            var ready = false;
            app.Status = _ => ready ? 200 : 503;
            var batcher = Client(app);
            var lines = Enumerable.Range(0, 5).Select(i => batcher.Add("ja", "en", "w" + i)).ToList();
            Thread.Sleep(200);
            ready = true;
            app.Sizes.Clear();
            Check(Until(() => lines.All(l => l.Result != null)) && app.Sizes.Max() > 1, "lines still travel together after the app was not ready");
        }
    }

    static void Outage()
    {
        var log = new List<string>();
        var app = new App();
        var batcher = Client(app, log: log);
        var before = batcher.Add("ja", "en", "before");
        Until(() => before.Result != null);
        app.Stop();
        var lines = Enumerable.Range(0, 20).Select(i => batcher.Add("ja", "en", "during " + i)).ToList();
        Thread.Sleep(600);
        Check(lines.All(l => l.Result == null), "nothing is answered while the app is gone");
        app.Start("new-secret");
        Check(Until(() => lines.All(l => l.Result != null)), "all lines are answered when the app returns on another port with a new token");
        Check(log.Count == 2, "an outage is logged once, and its end once (" + log.Count + ")");
        app.Dispose();
    }

    // Drives the endpoint as XUnity does: step the call until it ends.
    static void Xunity()
    {
        using var app = new App();
        var folder = Directory.CreateTempSubdirectory().FullName;
        var setup = new Setup { TranslatorDirectory = folder };
        var refused = false;
        try { new Endpoint().Initialize(setup); } catch (EndpointInitializationException) { refused = true; }
        Check(refused, "without a connection the endpoint stays off");

        File.WriteAllText(Path.Combine(folder, Connection.FileName), $"{{\"url\":\"{app.Connection.Url}\",\"token\":\"secret\"}}");
        var endpoint = new Endpoint();
        endpoint.Initialize(setup);
        var timeout = typeof(ITranslateEndpoint).Assembly.GetType("XUnity.AutoTranslator.Plugin.Core.Configuration.Settings").GetField("Timeout");
        Check((float)timeout.GetValue(null) >= 100000f, "XUnity's own time limit is raised");
        var left = 8;
        app.Status = _ => left-- > 0 ? 500 : 200;
        var calls = Enumerable.Range(0, 3).Select(i => new Call("t" + i)).ToList();
        var steps = calls.Select(c => endpoint.Translate(c)).ToList();
        Check(Until(() => steps.Select(s => s.MoveNext()).ToList().All(more => !more), 30000), "calls end once answered");
        Check(calls.All(c => c.Failed == 0 && c.Result == "EN " + c.UntranslatedText), "eight errors in a row reach XUnity as none");
        Directory.Delete(folder, true);
    }

    /// <summary>For the app's own tests: asks whatever the connection file in the folder names, and prints each answer as JSON.</summary>
    static int Ask(string folder, IEnumerable<string> texts)
    {
        var endpoint = new Endpoint();
        endpoint.Initialize(new Setup { TranslatorDirectory = folder });
        var calls = texts.Select(t => new Call(t)).ToList();
        var steps = calls.Select(c => endpoint.Translate(c)).ToList();
        var done = Until(() => steps.Select(s => s.MoveNext()).ToList().All(more => !more), 60000);
        foreach (var call in calls)
        {
            var to = new StringBuilder();
            Json.Quote(to, call.Result ?? "");
            Console.WriteLine(to);
        }
        return done ? 0 : 1;
    }

    sealed class Setup : IInitializationContext
    {
        public string TranslatorDirectory { get; set; }
        public string SourceLanguage => "ja";
        public string DestinationLanguage => "en";
        public T GetOrCreateSetting<T>(string section, string key, T defaultValue) => defaultValue;
        public T GetOrCreateSetting<T>(string section, string key) => default;
        public void SetSetting<T>(string section, string key, T value) { }
        public void DisableCertificateChecksFor(params string[] hosts) { }
        public void DisableSpamChecks() { }
        public void SetTranslationDelay(float delayInSeconds) { }
    }

    sealed class Call(string text) : ITranslationContext
    {
        public int Failed;
        public string Result;
        public string UntranslatedText => text;
        public string[] UntranslatedTexts => new[] { text };
        public UntranslatedTextInfo UntranslatedTextInfo => null;
        public UntranslatedTextInfo[] UntranslatedTextInfos => null;
        public string SourceLanguage => "ja";
        public string DestinationLanguage => "en";
        public object UserState { get; set; }
        public void Complete(string translated) => Result = translated;
        public void Complete(string[] translated) => Result = translated[0];
        public void Fail(string reason) => Failed++;
        public void Fail(string reason, Exception exception) => Failed++;
    }
}

/// <summary>A stand-in for the app: answers "EN " plus the same text.</summary>
sealed class App : IDisposable
{
    HttpListener listener;
    public Connection Connection;
    public readonly List<int> Sizes = new();
    public readonly List<string> Tokens = new();
    public string Last, Redirect;
    public Func<string[], int> Status = _ => 200;
    public Func<double[], string[], string> Answer = Good;

    public App() => Start("secret");

    public static string Good(double[] ids, string[] texts) =>
        "{\"v\":1,\"lines\":[" + string.Join(",", ids.Select((id, i) => { var q = new StringBuilder(); Json.Quote(q, "EN " + texts[i]); return $"{{\"id\":{id},\"text\":{q}}}"; })) + "]}";

    public void Start(string token)
    {
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        listener = new HttpListener();
        listener.Prefixes.Add($"http://127.0.0.1:{port}/");
        listener.Start();
        Connection = new Connection($"http://127.0.0.1:{port}/translate", token);
        var current = listener;
        new Thread(() =>
        {
            try { while (true) { var c = current.GetContext(); ThreadPool.QueueUserWorkItem(_ => { try { Handle(c); } catch (Exception) { } }); } }
            catch (Exception) { }
        }) { IsBackground = true }.Start();
    }

    void Handle(HttpListenerContext c)
    {
        var body = new StreamReader(c.Request.InputStream, Encoding.UTF8).ReadToEnd();
        var lines = ((List<object>)((Dictionary<string, object>)Json.Parse(body))["lines"]).Cast<Dictionary<string, object>>().ToArray();
        var texts = lines.Select(l => (string)l["text"]).ToArray();
        int status;
        lock (this)
        {
            Last = body;
            Sizes.Add(lines.Length);
            Tokens.Add(c.Request.Headers["Authorization"]);
            status = Status(texts);
        }
        c.Response.StatusCode = status;
        if (status == 302) c.Response.Headers["Location"] = Redirect;
        var reply = Encoding.UTF8.GetBytes(status == 200 ? Answer(lines.Select(l => (double)l["id"]).ToArray(), texts) : "");
        c.Response.OutputStream.Write(reply);
        c.Response.Close();
    }

    public void Stop() => listener.Abort();
    public void Dispose() => Stop();
}
