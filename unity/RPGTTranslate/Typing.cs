using System;
using System.Collections;
using System.Diagnostics;
using System.Reflection;
using System.Text.RegularExpressions;
using XUnity.AutoTranslator.Plugin.Core.Endpoints;
using XUnity.Common.Logging;
using XUnity.Common.Utilities;

namespace RPGTTranslate
{
    /// <summary>
    /// Tells when the game has finished a text, so that only whole lines are translated.
    /// XUnity compares the text twice, 0.9 seconds apart, and so waits up to 1.8 seconds.
    /// </summary>
    internal sealed class Typing
    {
        /// <summary>In seconds. A text in one piece is mostly complete, except for the next frames.</summary>
        private const double InOnePiece = 0.2, Shortest = 0.3, Longest = 0.9;

        /// <summary>A text in the game, and how it changes.</summary>
        internal sealed class Shown
        {
            public string Text = "";
            public bool Typed, Counts, Complete = true;
            public double Looked, Quiet;
        }

        /// <summary>The longest pause after a letter, or after anything else, with the text still going on.</summary>
        private double _afterLetter, _afterMark;
        private int _letters, _marks;

        public static void Start()
        {
            _current = new Typing();
            if (!HookingHelper.PatchType(typeof(OnWait), false))
                XuaLogger.AutoTranslator.Warn("[RPGT] Translations appear a little later.");
        }

        private static Typing _current;
        private static MethodInfo _text;

        private static class OnWait
        {
            public static MethodBase TargetMethod(object harmony)
            {
                var xunity = typeof(ITranslateEndpoint).Assembly;
                var texts = xunity.GetType("XUnity.AutoTranslator.Plugin.Core.Extensions.ComponentExtensions");
                _text = texts == null ? null : texts.GetMethod("GetText", BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic);
                var plugin = xunity.GetType("XUnity.AutoTranslator.Plugin.Core.AutoTranslationPlugin");
                return _text == null || plugin == null ? null
                    : Array.Find(plugin.GetMethods(BindingFlags.Instance | BindingFlags.NonPublic), m => m.Name == "WaitForTextStablization" && m.GetParameters().Length == 7);
            }

            public static bool Prefix(object ui, object info, float delay, int maxTries, Action<string> onTextStabilized, Action onMaxTriesExceeded, ref IEnumerator __result)
            {
                if (info == null) return true;
                var shown = info.GetOrCreateExtensionData<Shown>();
                __result = _current.Wait(shown, () => (string)_text.Invoke(null, new[] { ui, info }), Now, delay * maxTries, onTextStabilized, onMaxTriesExceeded);
                return false;
            }
        }

        private static readonly Stopwatch Clock = Stopwatch.StartNew();

        private static double Now() { return Clock.Elapsed.TotalSeconds; }

        public IEnumerator Wait(Shown shown, Func<string> read, Func<double> now, double most, Action<string> complete, Action givenUp)
        {
            var end = now() + most;
            while (now() < end)
            {
                yield return null;
                string text;
                try { text = read() ?? ""; }
                catch (TargetInvocationException) { break; /* The game has removed it. */ }
                if (!IsComplete(shown, text, now())) continue;
                complete(text);
                yield break;
            }
            givenUp();
        }

        private bool IsComplete(Shown shown, string text, double now)
        {
            // A frame that takes long is no pause of the text.
            shown.Quiet += shown.Complete ? now - shown.Looked : Math.Min(now - shown.Looked, 0.1);
            shown.Looked = now;
            shown.Complete = false;
            if (text != shown.Text)
            {
                Follow(shown, text);
                shown.Text = text;
                shown.Quiet = 0;
            }
            return shown.Complete = shown.Quiet >= Needed(shown);
        }

        private void Follow(Shown shown, string text)
        {
            if (shown.Text.Length == 0) return;
            string old = Plain(shown.Text), plain = Plain(text);
            var goesOn = text.StartsWith(shown.Text, StringComparison.Ordinal);
            // A counter, or letters that are made visible one by one.
            if (!goesOn && old == plain) shown.Counts = true;
            if (!goesOn && (old == plain || !plain.StartsWith(old, StringComparison.Ordinal))) return;
            shown.Typed = true;
            // Otherwise it is the next text, added to the last.
            if (shown.Quiet > Longest) return;
            if (EndsInLetter(shown.Text))
            {
                _letters++;
                _afterLetter = Math.Max(_afterLetter, shown.Quiet);
            }
            else
            {
                _marks++;
                _afterMark = Math.Max(_afterMark, shown.Quiet);
            }
        }

        private double Needed(Shown shown)
        {
            if (shown.Counts) return Longest;
            // One letter may be the start of more.
            if (!shown.Typed) return shown.Text.Length > 1 ? InOnePiece : Longest;
            var letter = EndsInLetter(shown.Text);
            // The game's usual pauses must have been seen first.
            if (_letters < 40 || !letter && _marks < 5) return Longest;
            return Math.Min(Longest, Math.Max(Shortest, 2 * (letter ? _afterLetter : Math.Max(_afterLetter, _afterMark))));
        }

        private static bool EndsInLetter(string text) { return text.Length > 0 && char.IsLetterOrDigit(text[text.Length - 1]); }

        private static string Plain(string text) { return Regex.Replace(text, @"<[^<>]*>|\d", ""); }
    }
}
