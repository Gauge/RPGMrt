using System;
using System.Collections.Generic;
using System.Text;
using System.Text.RegularExpressions;

namespace RPGTTranslate
{
    /// <summary>
    /// Arabic and Hebrew as Unity's text needs them: it neither joins letters nor
    /// orders them. Only the drawn text changes.
    /// </summary>
    internal static class Rtl
    {
        private const char Lam = 'ل', Joiner = '‍', Tatweel = 'ـ';

        /// <summary>Each letter's isolated form. The final, initial and middle forms follow it in Unicode.</summary>
        private static readonly Dictionary<char, char> Forms = new Dictionary<char, char>();
        /// <summary>Letters that join on both sides.</summary>
        private static readonly HashSet<char> Both = new HashSet<char> { Joiner, Tatweel };

        private static readonly Regex Tag = new Regex(@"\G</?[#A-Za-z][^<>]*>");

        static Rtl()
        {
            // In Unicode's order, from U+FE80. A digit is the number of forms from there on.
            const string letters = "1ء2آأؤإ4ئ2ا4ب2ة4تثجحخ2دذرز"
                + "4سشصضطظعغفقكلمنه2وى4ي";
            var form = 'ﺀ';
            var count = 0;
            foreach (var letter in letters)
            {
                if (letter <= '9') { count = letter - '0'; continue; }
                Add(letter, form, count);
                form = (char)(form + count);
            }
            // Persian.
            Add('پ', 'ﭖ', 4); Add('چ', 'ﭺ', 4); Add('ژ', 'ﮊ', 2);
            Add('ک', 'ﮎ', 4); Add('گ', 'ﮒ', 4); Add('ی', 'ﯼ', 4);
        }

        private static void Add(char letter, char form, int count)
        {
            Forms[letter] = form;
            if (count == 4) Both.Add(letter);
        }

        private static bool IsRtl(char c) { return c >= '֐' && c < 'ऀ' && !IsDigit(c) || c >= 'יִ' && c < '︀' || c >= 'ﹰ' && c < '﻿'; }
        private static bool IsDigit(char c) { return char.IsDigit(c); }
        private static bool IsMark(char c) { return char.GetUnicodeCategory(c) == System.Globalization.UnicodeCategory.NonSpacingMark; }

        public static bool Has(string text)
        {
            foreach (var c in text) if (IsRtl(c)) return true;
            return false;
        }

        /// <summary>Arabic letters in their joined forms, in reading order.</summary>
        public static string Join(string text)
        {
            var result = new StringBuilder(text.Length);
            // The last letter's place in the result, when it can join the next one.
            var open = -1;
            var openForm = '\0';
            for (var i = 0; i < text.Length; i++)
            {
                var tag = Tag.Match(text, i);
                if (tag.Success)
                {
                    result.Append(tag.Value);
                    i += tag.Length - 1;
                    continue;
                }
                var c = text[i];
                if (IsMark(c)) { result.Append(c); continue; }
                char form;
                if (!Forms.TryGetValue(c, out form))
                {
                    if (Both.Contains(c) && open >= 0 && openForm != '\0') result[open] = (char)(result[open] + 2);
                    open = Both.Contains(c) ? result.Length : -1;
                    openForm = '\0';
                    result.Append(c);
                    continue;
                }
                var both = Both.Contains(c);
                // Lam and alef are always one letter.
                var alef = c != Lam || i + 1 == text.Length ? -1 : "آأإا".IndexOf(text[i + 1]);
                if (alef >= 0)
                {
                    form = (char)('ﻵ' + 2 * alef);
                    both = false;
                    i++;
                }
                // Hamza joins nothing.
                if (open >= 0 && c != 'ء')
                {
                    if (openForm != '\0') result[open] = (char)(result[open] + 2);
                    form++;
                }
                open = both ? result.Length : -1;
                openForm = form;
                result.Append(form);
            }
            return result.ToString();
        }

        /// <summary>One character with its marks, or a tag that stands for a picture or a break.</summary>
        private sealed class Unit
        {
            public string Text;
            public bool Ltr;
            public Style Style;
        }

        /// <summary>The tags around a character, the outermost first.</summary>
        private sealed class Style
        {
            public Style Outer;
            public string Tag, Name;
            public string Open { get { return Outer == null ? "" : Outer.Open + Tag; } }
            public string Close { get { return Outer == null ? "" : "</" + Name + ">" + Outer.Close; } }
        }

        /// <summary>
        /// The text to give the engine. <paramref name="reversed"/>: the engine draws from right to left
        /// and breaks lines itself. Otherwise <paramref name="fits"/>, if any, tells where a line must end.
        /// </summary>
        public static string Draw(string text, bool reversed, Func<string, bool> fits)
        {
            var result = new StringBuilder(text.Length);
            var style = new Style();
            var first = true;
            foreach (var line in Lines(Parse(Join(text)), fits))
            {
                FindLtr(line);
                var drawn = new List<Unit>(line.Count);
                for (int start = 0, end; start < line.Count; start = end)
                {
                    end = start + 1;
                    if (line[start].Ltr) while (end < line.Count && line[end].Ltr) end++;
                    var run = line.GetRange(start, end - start);
                    if (reversed) run.Reverse();
                    drawn.InsertRange(reversed ? drawn.Count : 0, run);
                }
                if (!first) result.Append('\n');
                first = false;
                foreach (var unit in drawn)
                {
                    if (unit.Style.Open != style.Open)
                    {
                        result.Append(style.Close).Append(unit.Style.Open);
                        style = unit.Style;
                    }
                    result.Append(unit.Ltr ? unit.Text : Mirror(unit.Text));
                }
            }
            return result.Append(style.Close).ToString();
        }

        private static List<Unit> Parse(string text)
        {
            var units = new List<Unit>();
            var style = new Style();
            for (var i = 0; i < text.Length; i++)
            {
                var tag = Tag.Match(text, i);
                if (tag.Success)
                {
                    i += tag.Length - 1;
                    var name = Codes.Name(tag.Value);
                    if (tag.Value[1] != '/' && text.IndexOf("</" + name + ">", i, StringComparison.OrdinalIgnoreCase) > 0)
                        style = new Style { Outer = style, Tag = tag.Value, Name = name };
                    else if (tag.Value[1] != '/') units.Add(new Unit { Text = tag.Value, Style = style });
                    else if (style.Outer != null) style = style.Outer;
                    continue;
                }
                var length = char.IsSurrogatePair(text, i) ? 2 : 1;
                while (i + length < text.Length && IsMark(text[i + length])) length++;
                units.Add(new Unit { Text = text.Substring(i, length), Style = style });
                i += length - 1;
            }
            return units;
        }

        private static IEnumerable<List<Unit>> Lines(List<Unit> units, Func<string, bool> fits)
        {
            var line = new List<Unit>();
            var text = new StringBuilder();
            var space = -1;
            foreach (var unit in units)
            {
                if (unit.Text == "\n")
                {
                    yield return line;
                    line = new List<Unit>();
                    text.Length = 0;
                    space = -1;
                    continue;
                }
                if (unit.Text == " ") space = line.Count;
                line.Add(unit);
                text.Append(unit.Text);
                if (fits == null || space < 0 || unit.Text == " " || fits(text.ToString())) continue;
                yield return line.GetRange(0, space);
                line = line.GetRange(space + 1, line.Count - space - 1);
                text.Length = 0;
                foreach (var left in line) text.Append(left.Text);
                space = -1;
            }
            yield return line;
        }

        /// <summary>Unicode's rules for text whose main direction is right to left, without embedded quotations.</summary>
        private static void FindLtr(List<Unit> line)
        {
            // R: right to left. L: left to right. 1: a number. Otherwise the character itself.
            var kinds = new char[line.Count];
            var strong = 'R';
            for (var i = 0; i < kinds.Length; i++)
            {
                var c = line[i].Text[0];
                kinds[i] = IsDigit(c) ? strong == 'L' ? 'L' : '1' : IsRtl(c) ? 'R' : char.IsLetter(c) || char.IsSurrogate(c) ? 'L' : ' ';
                if (kinds[i] == 'L' || kinds[i] == 'R') strong = kinds[i];
            }
            for (var i = 0; i < kinds.Length; i++)
            {
                if (kinds[i] != ' ') continue;
                var c = line[i].Text[0];
                var before = i == 0 ? ' ' : kinds[i - 1];
                var after = i + 1 == kinds.Length ? ' ' : kinds[i + 1];
                // 3.5 and 12:30, then 50%.
                if (before == '1' && after == '1' && ".,:/+-".IndexOf(c) >= 0 || (before == '1' || after == '1') && "%$#€£¥°".IndexOf(c) >= 0) kinds[i] = '1';
            }
            for (int start = 0, end; start < kinds.Length; start = end + 1)
            {
                for (end = start; end < kinds.Length && kinds[end] == ' '; end++) { }
                if (end == start || start == 0 || end == kinds.Length || kinds[start - 1] != 'L' || kinds[end] != 'L') continue;
                for (var i = start; i < end; i++) kinds[i] = 'L';
            }
            for (var i = 0; i < kinds.Length; i++) line[i].Ltr = kinds[i] == 'L' || kinds[i] == '1';
        }

        private static string Mirror(string text)
        {
            const string pairs = "()[]{}«»‹›";
            var at = text.Length == 1 ? pairs.IndexOf(text[0]) : -1;
            return at < 0 ? text : pairs[at ^ 1].ToString();
        }
    }
}
