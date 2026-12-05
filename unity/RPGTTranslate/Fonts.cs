using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using XUnity.Common.Constants;
using XUnity.Common.Logging;

namespace RPGTTranslate
{
    /// <summary>
    /// Gives TextMesh Pro a font for characters that the game's own fonts lack.
    /// Everything else keeps the game's font.
    /// </summary>
    internal static class Fonts
    {
        public const string FileName = "RPGTTranslate.ttf";

        // The engine frees what nothing refers to.
        private static object _font, _asset;

        public static void Start(string directory)
        {
            var file = Path.Combine(directory, FileName);
            if (!File.Exists(file) || UnityTypes.TMP_Settings == null || UnityTypes.TMP_FontAsset == null) return;
            try
            {
                // Missing in games that come with TextMesh Pro and don't use it.
                if (UnityTypes.TMP_Settings.ClrType.GetProperty("instance").GetValue(null, null) == null) return;
                Add(file);
                XuaLogger.AutoTranslator.Info("[RPGT] Added a font for missing characters.");
            }
            catch (Exception e)
            {
                XuaLogger.AutoTranslator.Warn("[RPGT] Some characters may be missing: " + (e.InnerException ?? e));
            }
        }

        private static void Add(string file)
        {
            var settings = UnityTypes.TMP_Settings.ClrType.GetProperty("fallbackFontAssets");
            var list = settings == null ? null : settings.GetValue(null, null);
            _asset = list == null ? null : Create(file);
            if (_asset == null) throw new NotSupportedException("This game's text engine takes no other font.");
            const int hideAndDontSave = 61;
            if (_font != null) Member.Set(_font, "hideFlags", hideAndDontSave);
            Member.Set(_asset, "hideFlags", hideAndDontSave);
            list.GetType().GetMethod("Add").Invoke(list, new[] { _asset });
        }

        /// <summary>What was looked at, for each font.</summary>
        private static readonly Dictionary<object, HashSet<char>> Seen = new Dictionary<object, HashSet<char>>();

        /// <summary>
        /// Some fonts have an empty picture for a letter, so TextMesh Pro looks in no other font.
        /// Such a letter is taken out of the font in memory if another font has it.
        /// </summary>
        public static void SkipEmpty(object ui, string text)
        {
            if (_cannotSkip) return;
            try { Skip(ui, text); }
            catch (Exception e)
            {
                _cannotSkip = true;
                XuaLogger.AutoTranslator.Warn("[RPGT] Some characters may be blank: " + (e.InnerException ?? e));
            }
        }

        private static bool _cannotSkip;

        private static void Skip(object ui, string text)
        {
            var font = Member.Get(ui, "font");
            var letters = Member.Get(font, "characterLookupTable");
            if (letters == null) return;
            HashSet<char> seen;
            if (!Seen.TryGetValue(font, out seen)) Seen[font] = seen = new HashSet<char>();
            foreach (var c in text)
            {
                if (!(char.IsLetterOrDigit(c) || char.IsPunctuation(c) || char.IsSymbol(c)) || !seen.Add(c)) continue;
                var key = new object[] { (uint)c };
                var type = letters.GetType();
                if (!Equals(type.GetMethod("ContainsKey").Invoke(letters, key), true)) continue;
                var letter = type.GetMethod("get_Item").Invoke(letters, key);
                var size = Member.Get(Member.Get(letter, "glyph"), "metrics");
                if (Member.Number(size, "width") != 0 || Member.Number(size, "height") != 0) continue;
                type.GetMethod("Remove", new[] { typeof(uint) }).Invoke(letters, key);
                if (Has(font, c.ToString()) == true) continue;
                type.GetMethod("set_Item").Invoke(letters, new[] { key[0], letter });
            }
        }

        /// <summary>Whether a font or one of those behind it has the letters. Null if the engine can't say.</summary>
        public static bool? Has(object font, string text)
        {
            foreach (var method in font.GetType().GetMethods())
            {
                if (method.Name != "HasCharacters" || method.GetParameters().Length != 4) continue;
                // Looks in the other fonts too, and lets a font add letters as it does to draw them.
                try { return Equals(method.Invoke(font, new object[] { text, null, true, true }), true); }
                catch (TargetInvocationException) { return null; }
            }
            return null;
        }

        /// <summary>IL2CPP builds lack what the game itself does not call, so there are three ways.</summary>
        private static object Create(string file)
        {
            var all = UnityTypes.TMP_FontAsset.ClrType.GetMethods().Where(m => m.IsStatic && m.Name == "CreateFontAsset").ToArray();
            var fromFont = all.FirstOrDefault(m => Takes(m, "Font"));
            var font = fromFont == null ? null : fromFont.GetParameters()[0].ParameterType;
            var open = font == null ? null : font.GetConstructor(new[] { typeof(string) });
            if (open != null)
            {
                _font = open.Invoke(new object[] { file });
                return fromFont.Invoke(null, new[] { _font });
            }
            var fromFile = all.FirstOrDefault(m => Takes(m, "String", "Int32", "Int32", "Int32", "GlyphRenderMode", "Int32", "Int32"));
            if (fromFile != null)
            {
                // What the engine uses for the other two.
                var mode = Enum.Parse(fromFile.GetParameters()[4].ParameterType, "SDFAA");
                return fromFile.Invoke(null, new[] { file, 0, 90, 9, mode, 1024, 1024 });
            }
            var load = font == null ? null : font.GetMethod("Internal_CreateFontFromPath");
            if (load == null) return null;
            _font = Activator.CreateInstance(font);
            load.Invoke(null, new[] { _font, file });
            return fromFont.Invoke(null, new[] { _font });
        }

        private static bool Takes(MethodInfo method, params string[] types)
        {
            return method.GetParameters().Select(p => p.ParameterType.Name).SequenceEqual(types);
        }
    }
}
