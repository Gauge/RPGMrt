using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Text;
using XUnity.AutoTranslator.Plugin.Core.Utilities;
using XUnity.Common.Logging;
using XUnity.Common.Utilities;

namespace RPGTTranslate
{
    /// <summary>
    /// Draws a translation smaller when it is larger than its place. The text
    /// itself never changes, and the game's own text gets its size back.
    /// </summary>
    internal sealed class Fit
    {
        /// <summary>Each text that is still too large at the smallest size, as a JSON string.</summary>
        public const string ReportName = "RPGTTranslate.unfit.txt";

        /// <summary>The height of an RPG Maker screen, which RPGT's smallest font size is for.</summary>
        private const float UsualScreen = 624f;
        /// <summary>Text in the scene has no size on the screen to go by.</summary>
        private const float SmallestInScene = 0.5f;

        /// <summary>What the game chose, while a translation is drawn.</summary>
        private sealed class Change
        {
            public string Text;
            public float Size, SetSize;
            /// <summary>Another property that was changed, and what it was.</summary>
            public string Also;
            public float Was;
            public Place Place;
        }

        /// <summary>What is known of one text in the game.</summary>
        private sealed class State
        {
            /// <summary>Null while nothing is changed.</summary>
            public Change Change;
            /// <summary>The last translation, so that a game may set its text again in each frame.</summary>
            public string Text;
            public float Size;
            public Place Place;
            public bool RightToLeft;
            /// <summary>The last right-to-left text, and how it is drawn here.</summary>
            public string Logical, Drawn;
        }

        private static State Of(object info) { return info.GetOrCreateExtensionData<State>(); }

        /// <summary>The player's text fitting settings.</summary>
        internal sealed class Settings
        {
            public bool Enabled = true, OneLine = true, MoreLines = true;
            public float Smallest = 8;

            /// <summary>From the app's file. What it does not say keeps its default.</summary>
            public static Settings Load(string directory)
            {
                var settings = new Settings();
                try
                {
                    var file = Json.Parse(File.ReadAllText(Path.Combine(directory, Connection.FileName))) as Dictionary<string, object>;
                    object value;
                    if (file == null || !file.TryGetValue("fit", out value)) return settings;
                    var fit = value as Dictionary<string, object>;
                    if (fit == null) return settings;
                    settings.Enabled = !fit.TryGetValue("enabled", out value) || !Equals(value, false);
                    settings.OneLine = !fit.TryGetValue("fitSingleLine", out value) || !Equals(value, false);
                    settings.MoreLines = !fit.TryGetValue("fitMultiLine", out value) || !Equals(value, false);
                    if (fit.TryGetValue("minFontSize", out value) && value is double && (double)value >= 8) settings.Smallest = (float)(double)value;
                }
                catch (IOException) { }
                catch (FormatException) { }
                return settings;
            }
        }

        private static Fit _current;
        /// <summary>By name, because it returns one of the engine's types.</summary>
        private static readonly MethodInfo StartCoroutine = typeof(CoroutineHelper).GetMethod("Start");

        /// <summary>A translation to look at again once the engine has laid it out.</summary>
        private sealed class Shown
        {
            public object Ui, Info;
            public string Text;
            public Place Place;
            public float X, Y;
            public int Looks;
            public Item Item;
        }

        private readonly List<Shown> _shown = new List<Shown>(), _moving = new List<Shown>(), _still = new List<Shown>();
        /// <summary>Right-to-left text as it is drawn, with the text it stands for.</summary>
        private readonly Dictionary<string, string> _drawn = new Dictionary<string, string>();
        private readonly Settings _settings;
        private readonly Action<string> _unfit;
        private readonly Action<IEnumerator> _start;
        private bool _waiting;
        private readonly HashSet<string> _reported = new HashSet<string>();

        public Fit(Settings settings, Action<string> unfit, Action<IEnumerator> start) { _settings = settings; _unfit = unfit; _start = start; }

        /// <summary>Follows XUnity's own methods, so that no method of the game or the engine is changed.</summary>
        public static void Start(string directory)
        {
            var report = Path.Combine(directory, ReportName);
            _current = new Fit(Settings.Load(directory), text =>
            {
                var line = new StringBuilder();
                Json.Quote(line, text);
                File.AppendAllText(report, line.Append('\n').ToString());
            }, frames => StartCoroutine.Invoke(null, new object[] { frames }));
            if (!HookingHelper.PatchType(typeof(OnSetText), false) || !HookingHelper.PatchType(typeof(OnGameText), false))
                XuaLogger.AutoTranslator.Warn("[RPGT] Translated text keeps its size, even where it does not fit.");
        }

        private static MethodBase Xunity(string method)
        {
            var type = typeof(XUnity.AutoTranslator.Plugin.Core.Endpoints.ITranslateEndpoint).Assembly
                .GetType("XUnity.AutoTranslator.Plugin.Core.AutoTranslationPlugin");
            return type == null ? null : type.GetMethod(method, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        }

        private static class OnSetText
        {
            public static MethodBase TargetMethod(object harmony) { return Xunity("SetText"); }

            public static void Prefix(object ui, object info, ref string text, bool isTranslated, out Place __state)
            {
                __state = null;
                if (ui == null || info == null) return;
                try
                {
                    var place = _current.Before(ui, info);
                    if (!isTranslated) return;
                    text = _current.Draw(ui, info, text);
                    __state = place;
                }
                catch (Exception e) { Failed(e); }
            }

            public static void Postfix(object ui, object info, string text, Place __state)
            {
                if (__state == null) return;
                try { _current.Apply(ui, info, text, __state); }
                catch (Exception e) { Failed(e); }
            }
        }

        /// <summary>Runs for each text the game itself sets.</summary>
        private static class OnGameText
        {
            public static MethodBase TargetMethod(object harmony) { return Xunity("TranslateOrQueueWebJob"); }

            public static void Prefix(object ui, object info)
            {
                if (ui == null || info == null) return;
                try { _current.Changed(ui, info); }
                catch (Exception e) { Failed(e); }
            }
        }

        private static bool _failed;

        private static void Failed(Exception e)
        {
            if (_failed) return;
            _failed = true;
            XuaLogger.AutoTranslator.Warn("[RPGT] Some translated text keeps its size: " + e);
        }

        /// <summary>The game has put another text where a translation was.</summary>
        public void Changed(object ui, object info)
        {
            var state = Of(info);
            if ((state.Change != null || state.RightToLeft) && !Equals(Member.Get(ui, "text"), state.RightToLeft ? state.Drawn : state.Text)) Restore(ui, info);
        }

        /// <summary>The room for the next text.</summary>
        public Place Before(object ui, object info)
        {
            var change = Of(info).Change;
            // Measured with a translation in it, the room would look larger.
            var same = change != null && Equals(Member.Get(ui, "text"), change.Text);
            Restore(ui, info);
            return !_settings.Enabled ? null : same ? change.Place : Place.Of(ui);
        }

        public void Restore(object ui, object info)
        {
            var state = Of(info);
            if (state.RightToLeft) Member.Set(ui, "isRightToLeftText", 0);
            state.RightToLeft = false;
            var change = state.Change;
            if (change == null) return;
            state.Change = null;
            // Otherwise the game has chosen another size since.
            if (Member.Number(ui, "fontSize") == change.SetSize) Member.Set(ui, "fontSize", change.Size);
            if (change.Also != null) Member.Set(ui, change.Also, change.Was);
        }

        /// <summary>The text as this engine must get it to draw it right.</summary>
        public string Draw(object ui, object info, string text)
        {
            if (!Rtl.Has(text))
            {
                Fonts.SkipEmpty(ui, text);
                return text;
            }
            // TextMesh Pro can draw from right to left, which also gives the right lines.
            var reversed = Member.Find(ui, "isRightToLeftText") != null;
            var state = Of(info);
            // XUnity may also set again what is drawn.
            if (text != state.Drawn)
            {
                if (text != state.Logical)
                {
                    state.Drawn = Rtl.Draw(text, reversed, reversed ? null : Place.Lines(ui));
                    state.Logical = text;
                    _drawn[state.Drawn] = text;
                }
                text = state.Drawn;
                // Otherwise XUnity takes it for new text of the game.
                var known = info.GetType().GetProperty("TranslatedText");
                if (known != null) known.SetValue(info, text, null);
            }
            if (reversed) Member.Set(ui, "isRightToLeftText", 1);
            state.RightToLeft = reversed;
            Fonts.SkipEmpty(ui, text);
            return text;
        }

        private IEnumerator Frames()
        {
            for (var frame = 1; _shown.Count > 0 || _moving.Count > 0; frame++)
            {
                yield return null;
                NextFrame();
                if (frame % 10 == 0) Settle();
            }
            _waiting = false;
        }

        public void NextFrame()
        {
            foreach (var shown in _shown)
            {
                try
                {
                    if (!IsThere(shown)) continue;
                    Again(shown, true);
                    if (shown.Place.LeastSize == null) _moving.Add(shown);
                }
                catch (Exception) { /* The game has removed the text since. */ }
            }
            _shown.Clear();
        }

        private static bool IsThere(Shown shown) { return Equals(Member.Get(shown.Ui, "text"), shown.Text); }

        private void Again(Shown shown, bool report)
        {
            var rightToLeft = Of(shown.Info).RightToLeft;
            Restore(shown.Ui, shown.Info);
            if (rightToLeft) Member.Set(shown.Ui, "isRightToLeftText", 1);
            Of(shown.Info).RightToLeft = rightToLeft;
            Resize(shown.Ui, shown.Info, shown.Text, shown.Place, report);
        }

        /// <summary>Menus slide in, so a place on the screen counts only once the text stands still.</summary>
        public void Settle()
        {
            foreach (var shown in _moving.ToArray())
            {
                try
                {
                    var position = Member.Get(Member.Get(shown.Ui, "rectTransform"), "position");
                    float x = Member.Field(position, "x"), y = Member.Field(position, "y");
                    var moved = x != shown.X || y != shown.Y;
                    shown.X = x;
                    shown.Y = y;
                    if (IsThere(shown) && moved && ++shown.Looks < 60) continue;
                    _moving.Remove(shown);
                    if (moved || !IsThere(shown)) continue;
                    if (shown.Place.StayOnScreen(shown.Ui)) Again(shown, true);
                    Share(shown);
                }
                catch (Exception) { _moving.Remove(shown); }
            }
        }

        /// <summary>The items of one menu get one size, the smallest that one of them needs.</summary>
        private void Share(Shown shown)
        {
            _still.RemoveAll(other => other.Info == shown.Info || !IsStillThere(other));
            shown.Item = new Item(shown.Ui, Of(shown.Info).Size);
            _still.Add(shown);
            var menu = _still.FindAll(other => shown.Item.IsBeside(other.Item));
            menu.Add(shown);
            var size = float.PositiveInfinity;
            foreach (var item in menu) size = Math.Min(size, Member.Number(item.Ui, "fontSize"));
            foreach (var item in menu)
            {
                if (!(Member.Number(item.Ui, "fontSize") > size)) continue;
                item.Place.Largest = size;
                Again(item, false);
            }
        }

        private static bool IsStillThere(Shown shown)
        {
            try { return IsThere(shown); }
            catch (Exception) { return false; }
        }

        public void Apply(object ui, object info, string text, Place place)
        {
            var state = Of(info);
            var size = Member.Number(ui, "fontSize");
            var known = state.Place != null && state.Text == text && state.Size == size;
            if (known) place = state.Place;
            state.Text = text;
            state.Size = size;
            state.Place = place;
            Resize(ui, info, text, place, false);
            if (known) return;
            _shown.Add(new Shown { Ui = ui, Info = info, Text = text, Place = place });
            if (_waiting) return;
            _waiting = true;
            try { _start(Frames()); }
            // XUnity isn't ready when the game's first text appears. The next text tries again.
            catch (TargetInvocationException) { _waiting = false; }
        }

        private void Resize(object ui, object info, string text, Place place, bool report)
        {
            var change = new Change { Text = text, Size = Member.Number(ui, "fontSize"), Place = place };
            if (!(Place.HasMoreLines(ui, change.Size) ? _settings.MoreLines : _settings.OneLine)) return;
            if (place.LeastSize != null)
            {
                // The engine makes it smaller by itself, as far as the game allows.
                change.Also = place.LeastSize;
                change.Was = Member.Number(ui, change.Also);
                var least = place.Smallest(ui, change.Size, _settings.Smallest);
                change.SetSize = float.NaN;
                if (!(least < change.Was)) return;
                Member.Set(ui, change.Also, least);
                Of(info).Change = change;
                return;
            }
            var size = change.Size;
            if (size > place.Largest) Member.Set(ui, "fontSize", size = place.Largest);
            var fits = place.Holds(ui, text);
            if (fits && size == change.Size) return;
            var smallest = Math.Min(size, place.Smallest(ui, change.Size, _settings.Smallest));
            while (!fits && size > smallest)
            {
                size = Math.Max(smallest, (float)Math.Floor(size * 0.93f));
                Member.Set(ui, "fontSize", size);
                fits = place.Holds(ui, text);
            }
            change.SetSize = Member.Number(ui, "fontSize");
            if (!fits)
            {
                // Too much text stays readable. Cut text does not.
                var old = Member.Find(ui, "verticalOverflow") != null;
                change.Also = old ? "verticalOverflow" : "overflowMode";
                change.Was = Member.Number(ui, change.Also);
                Member.Set(ui, change.Also, old ? 1 : 0);
                string logical;
                if (!_drawn.TryGetValue(text, out logical)) logical = text;
                if (report && _reported.Add(logical)) _unfit(logical);
            }
            Of(info).Change = change;
        }

        /// <summary>A text as a part of the menu it may be in.</summary>
        private sealed class Item
        {
            private readonly object[] _around = new object[4];
            private readonly float _size, _x, _y, _height;
            private readonly Type _type;

            public Item(object ui, float size)
            {
                _size = size;
                // Text with room for more lines is no menu item.
                _type = Place.HasMoreLines(ui, size) ? null : ui.GetType();
                var transform = Member.Get(ui, "rectTransform");
                var position = Member.Get(transform, "position");
                _x = Member.Field(position, "x");
                _y = Member.Field(position, "y");
                _height = Member.Number(Member.Get(transform, "rect"), "height") * Member.Field(Member.Get(transform, "lossyScale"), "y");
                var type = transform.GetType();
                for (var i = 0; i < _around.Length && transform != null; i++, transform = Place.Parent(transform, type)) _around[i] = transform;
            }

            /// <summary>Built alike, of the same size, and in one row or column.</summary>
            public bool IsBeside(Item other)
            {
                if (_type == null || _type != other._type || _size != other._size) return false;
                var near = _height * 0.1f;
                if (!(Math.Abs(_height - other._height) <= near) || !(Math.Abs(_x - other._x) <= near || Math.Abs(_y - other._y) <= near)) return false;
                for (var i = 1; i < _around.Length; i++)
                    if (_around[i] != null && other._around[i] != null && Same(_around[i], other._around[i])) return true;
                return false;
            }

            /// <summary>IL2CPP gives another wrapper of an object each time.</summary>
            private static bool Same(object a, object b)
            {
                var pointer = Member.Get(a, "Pointer");
                return pointer != null ? pointer.Equals(Member.Get(b, "Pointer")) : Equals(a, b);
            }
        }

        /// <summary>The room a text has, measured with the game's own text in it.</summary>
        internal sealed class Place
        {
            private float _textWidth, _textHeight, _width, _height;
            private bool _wraps;

            /// <summary>The room on the screen.</summary>
            private float _limit = float.PositiveInfinity;

            /// <summary>The size that the other items of its menu have.</summary>
            public float Largest = float.PositiveInfinity;

            /// <summary>The limit of text that the engine fits by itself.</summary>
            public string LeastSize;

            /// <summary>Null when there is nothing to measure.</summary>
            public static Place Of(object ui)
            {
                var transform = TransformOf(ui);
                if (transform == null || Member.Find(ui, "fontSize") == null) return null;
                if (Equals(Member.Get(ui, "enableAutoSizing"), true)) return new Place { LeastSize = "fontSizeMin" };
                if (Equals(Member.Get(ui, "resizeTextForBestFit"), true)) return new Place { LeastSize = "resizeTextMinSize" };
                var place = HasLetters(ui)
                    ? new Place { _textWidth = Member.Number(ui, "preferredWidth"), _textHeight = Member.Number(ui, "preferredHeight") }
                    : Guess(ui);
                return place._textWidth > 0 && place._textHeight > 0 ? place : null;
            }

            /// <summary>Null for text that the game has removed, or not yet made ready.</summary>
            private static object TransformOf(object ui)
            {
                try { return Member.Get(ui, "rectTransform"); }
                catch (TargetInvocationException) { return null; }
            }

            /// <summary>
            /// A game may set its text first and the font for it next. Measured in between,
            /// TextMesh Pro reports each letter as missing.
            /// </summary>
            private static bool HasLetters(object ui)
            {
                var font = Member.Get(ui, "font");
                return font == null || Fonts.Has(font, (string)Member.Get(ui, "text")) != false;
            }

            /// <summary>Such letters are mostly as wide as they are high.</summary>
            private static Place Guess(object ui)
            {
                var size = Member.Number(ui, "fontSize");
                var longest = 0;
                var lines = ((string)Member.Get(ui, "text")).Split('\n');
                foreach (var line in lines) longest = Math.Max(longest, line.Length);
                return new Place { _textWidth = longest * size, _textHeight = lines.Length * size * 1.2f };
            }

            /// <summary>Again each time: the engine lays out new text only before it draws.</summary>
            private void Measure(object ui)
            {
                var transform = Member.Get(ui, "rectTransform");
                float width, height;
                Size(transform, out width, out height);
                var picture = Picture(transform);
                // The game's own text may be a little wider than its button.
                var most = _textWidth < picture * 1.1f ? Math.Max(picture, _textWidth) : float.PositiveInfinity;
                width = Math.Min(width, most);
                _wraps = Wraps(ui);
                _width = width;
                _height = Math.Max(height, _textHeight * 1.15f);
                var paragraph = _wraps && _textWidth > width + 1;
                // A rectangle as high as its text grows with it.
                if (paragraph && Math.Abs(height - _textHeight) <= 1) _height = float.PositiveInfinity;
                if (paragraph || _textWidth < width - 1) return;
                // The text's own rectangle follows the text or is smaller, so something around it is the box.
                _wraps = false;
                _width = Math.Min(most, Around(transform, _textWidth));
                _height = float.PositiveInfinity;
            }

            public bool Holds(object ui, string text)
            {
                Measure(ui);
                var width = Member.Number(ui, "preferredWidth");
                if (width > _limit + 1) return false;
                // The engine would break a word that is too long for a line.
                if (_wraps) width *= LongestWord(text);
                return !(width > _width + 1) && !(Member.Number(ui, "preferredHeight") > _height + 1);
            }

            /// <summary>The smallest size that is still readable on this screen.</summary>
            public float Smallest(object ui, float size, float usual)
            {
                var canvas = Member.Get(ui, "canvas");
                // The canvas has a scale, and objects between it and the text may have their own.
                var scale = Member.Number(canvas, "scaleFactor") * Height(Member.Get(ui, "rectTransform")) / Height(Member.Get(canvas, "transform"));
                var pixels = Member.Number(Member.Get(canvas, "pixelRect"), "height");
                if (Member.Number(canvas, "renderMode") == 2 || !(scale > 0) || !(pixels > 0)) return size * SmallestInScene;
                return (float)Math.Ceiling(Math.Max(usual, pixels * usual / UsualScreen) / scale);
            }

            private static float Height(object transform) { return Member.Field(Member.Get(transform, "lossyScale"), "y"); }

            private static void Size(object transform, out float width, out float height)
            {
                var rect = Member.Get(transform, "rect");
                width = Member.Number(rect, "width");
                height = Member.Number(rect, "height");
            }

            private static float Around(object transform, float needed)
            {
                var type = transform.GetType();
                for (var outer = Parent(transform, type); outer != null; outer = Parent(outer, type))
                {
                    var width = WidthFor(outer, transform);
                    if (width > needed + 1) return width;
                }
                return float.PositiveInfinity;
            }

            /// <summary>The width of the picture behind the text, such as a button's. Or NaN.</summary>
            private static float Picture(object transform)
            {
                var picture = PictureOf(transform);
                return picture == null ? float.NaN : WidthFor(picture, transform);
            }

            private static object PictureOf(object transform)
            {
                var type = transform.GetType();
                var outer = Parent(transform, type);
                for (var depth = 0; outer != null && depth < 3; depth++, outer = Parent(outer, type))
                    if (Has(outer, "Image")) return outer;
                return null;
            }

            /// <summary>A width around the text, in the text's own units.</summary>
            private static float WidthFor(object outer, object transform)
            {
                float width, height;
                Size(outer, out width, out height);
                return width * Scale(outer) / Scale(transform);
            }

            private static float Scale(object transform) { return Member.Field(Member.Get(transform, "lossyScale"), "x"); }

            private static bool Has(object transform, string component)
            {
                if (_byName)
                {
                    try
                    {
                        var find = transform.GetType().GetMethod("GetComponent", new[] { typeof(string) });
                        return find != null && find.Invoke(transform, new object[] { component }) != null;
                    }
                    // Some IL2CPP games lack a part of the engine that this needs.
                    catch (TargetInvocationException e) { if (!(e.InnerException is MissingMethodException)) throw; }
                    _byName = false;
                }
                var type = TypeOf(component);
                foreach (var find in transform.GetType().GetMethods())
                {
                    if (type != null && find.Name == "GetComponent" && find.IsGenericMethodDefinition && find.GetParameters().Length == 0)
                        return find.MakeGenericMethod(type).Invoke(transform, null) != null;
                }
                return false;
            }

            private static bool _byName = true;
            private static readonly Dictionary<string, Type> Types = new Dictionary<string, Type>();

            private static Type TypeOf(string component)
            {
                Type type;
                if (Types.TryGetValue(component, out type)) return type;
                foreach (var assembly in AppDomain.CurrentDomain.GetAssemblies())
                    type = type ?? assembly.GetType("UnityEngine.UI." + component) ?? assembly.GetType("UnityEngine." + component);
                return Types[component] = type;
            }

            public static object Parent(object transform, Type type)
            {
                var parent = Member.Get(transform, "parent");
                if (parent == null || type.IsInstanceOfType(parent)) return parent;
                // IL2CPP: the same object, seen as its base type.
                var cast = parent.GetType().GetMethod("TryCast", Type.EmptyTypes);
                return cast == null ? null : cast.MakeGenericMethod(type).Invoke(parent, null);
            }

            /// <summary>
            /// Finds how wide the text may be where it stands. True when it is wider.
            /// Nothing changes if the game's own text was off the screen as well.
            /// </summary>
            public bool StayOnScreen(object ui)
            {
                var transform = Member.Get(ui, "rectTransform");
                var type = transform.GetType();
                object screen = null;
                for (var outer = Parent(transform, type); outer != null; outer = Parent(outer, type))
                    if (Has(outer, "Canvas")) screen = outer;
                // Text in the scene may be anywhere.
                if (screen == null || Member.Number(Member.Get(ui, "canvas"), "renderMode") == 2) return false;

                var width = Member.Number(ui, "preferredWidth");
                float own, height;
                Size(transform, out own, out height);
                if (Wraps(ui) && width > own + 1) return false;
                var from = GrowsFrom(ui, transform, width);
                var x = Across(transform, from);
                var scale = Scale(transform);
                float left = Across(screen, 0), right = Across(screen, 1);
                float gameLeft = x - from * _textWidth * scale, gameRight = x + (1 - from) * _textWidth * scale;
                if (!(gameLeft >= left && gameRight <= right)) return false;
                // Such as the key that the text explains.
                var picture = PictureOf(transform);
                if (picture != null && Across(picture, 1) <= gameLeft) left = Math.Max(left, Across(picture, 1));
                if (picture != null && Across(picture, 0) >= gameRight) right = Math.Min(right, Across(picture, 0));
                var limit = Math.Min(from > 0 ? (x - left) / scale / from : float.PositiveInfinity, from < 1 ? (right - x) / scale / (1 - from) : float.PositiveInfinity);
                if (!(width > limit + 1)) return false;
                _limit = limit;
                return true;
            }

            /// <summary>The point that stays when the text gets longer: 0 is its left edge, 1 its right.</summary>
            private static float GrowsFrom(object ui, object transform, float textWidth)
            {
                float width, height;
                Size(transform, out width, out height);
                // The rectangle follows the text.
                if (Math.Abs(width - textWidth) <= 1) return Member.Field(Member.Get(transform, "pivot"), "x");
                var alignment = Member.Number(ui, "alignment");
                if (Member.Find(ui, "verticalOverflow") != null) return alignment % 3 / 2;
                var across = (int)alignment & 0xFF;
                return across == 2 ? 0.5f : across == 4 ? 1 : 0;
            }

            /// <summary>Where a share of the rectangle's width is in the scene.</summary>
            private static float Across(object transform, float share)
            {
                var rect = Member.Get(transform, "rect");
                return Member.Field(Member.Get(transform, "position"), "x") + (Member.Number(rect, "x") + share * Member.Number(rect, "width")) * Scale(transform);
            }

            /// <summary>Whether the text has room for another line at this size.</summary>
            public static bool HasMoreLines(object ui, float size)
            {
                return Wraps(ui) && Member.Number(Member.Get(Member.Get(ui, "rectTransform"), "rect"), "height") > size * 2.4f;
            }

            /// <summary>Tells which text is one line here. Null when the engine need not break lines.</summary>
            public static Func<string, bool> Lines(object ui)
            {
                var measure = Member.Get(ui, "cachedTextGeneratorForLayout");
                var find = ui.GetType().GetMethod("GetGenerationSettings");
                if (measure == null || find == null || !Wraps(ui)) return null;
                float width, height;
                Size(TransformOf(ui), out width, out height);
                // Not laid out yet.
                if (!(width > Member.Number(ui, "fontSize") * 2)) return null;
                var settings = find.Invoke(ui, new[] { Activator.CreateInstance(find.GetParameters()[0].ParameterType) });
                var preferred = measure.GetType().GetMethod("GetPreferredWidth");
                var scale = Member.Number(ui, "pixelsPerUnit");
                return text => Convert.ToSingle(preferred.Invoke(measure, new[] { text, settings })) / scale <= width;
            }

            private static bool Wraps(object ui)
            {
                var mode = Member.Number(ui, "textWrappingMode");
                if (!float.IsNaN(mode)) return mode != 0;
                var wrap = Member.Get(ui, "enableWordWrapping") as bool?;
                return wrap ?? Member.Number(ui, "horizontalOverflow") == 0;
            }

            /// <summary>
            /// Its share of the longest line. Scripts without spaces between words
            /// can break anywhere.
            /// </summary>
            private static float LongestWord(string text)
            {
                int longest = 1, word = 0, longestLine = 1, line = 0;
                foreach (var c in text)
                {
                    var anywhere = c >= '\u0E00' && c < '\u0F00' || c >= '\u1000' && c < '\u10A0' || c >= '\u1780' && c < '\u1800' || c >= '\u2E80';
                    word = char.IsWhiteSpace(c) ? 0 : anywhere ? 1 : word + 1;
                    line = c == '\n' ? 0 : line + 1;
                    longest = Math.Max(longest, word);
                    longestLine = Math.Max(longestLine, line);
                }
                return (float)longest / longestLine;
            }
        }
    }
}
