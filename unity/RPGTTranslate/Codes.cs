using System;
using System.Collections.Generic;
using System.Text.RegularExpressions;

namespace RPGTTranslate
{
    /// <summary>Parts of a line that a translation must repeat unchanged.</summary>
    internal static class Codes
    {
        // Rich-text tags, and XUnity's number placeholders ({{A}} is sent as ZMCZ).
        private static readonly Regex Code = new Regex(@"</?[#A-Za-z][^<>]*>|ZM[C-b]Z|\{\{[A-`]\}\}");

        public static List<string> In(string text)
        {
            var found = new List<string>();
            foreach (Match match in Code.Matches(text)) found.Add(match.Value);
            return found;
        }

        /// <summary>Same codes the same number of times, with no tag closed before it opens.</summary>
        public static bool Intact(List<string> wanted, string translation)
        {
            var found = In(translation);
            if (found.Count != wanted.Count) return false;
            var same = true;
            for (var i = 0; i < found.Count && same; i++) same = found[i] == wanted[i];
            if (same) return true;

            var left = new List<string>(wanted);
            foreach (var code in found)
                if (!left.Remove(code)) return false;

            var open = new Dictionary<string, int>();
            foreach (var code in found)
            {
                if (code[0] != '<') continue;
                var name = Name(code);
                int depth;
                open.TryGetValue(name, out depth);
                depth += code[1] == '/' ? -1 : 1;
                if (depth < 0) return false;
                open[name] = depth;
            }
            return true;
        }

        public static string Name(string tag)
        {
            if (tag[1] == '#') return "color";
            var start = tag[1] == '/' ? 2 : 1;
            var end = tag.IndexOfAny(new[] { '=', ' ', '/', '>' }, start);
            return tag.Substring(start, end - start).ToLowerInvariant();
        }

        /// <summary>A lone half of a surrogate pair cannot be sent as JSON without changing it.</summary>
        public static bool CanSend(string text)
        {
            for (var i = 0; i < text.Length; i++)
            {
                if (!char.IsSurrogate(text[i])) continue;
                if (i + 1 >= text.Length || !char.IsSurrogatePair(text[i], text[i + 1])) return false;
                i++;
            }
            return true;
        }
    }
}
