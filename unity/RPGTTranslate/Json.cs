using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace RPGTTranslate
{
    /// <summary>Small JSON reader and writer, so the plugin needs no other DLL.</summary>
    internal static class Json
    {
        private const int MaxDepth = 32;

        public static void Quote(StringBuilder to, string text)
        {
            to.Append('"');
            foreach (var c in text)
            {
                if (c == '"' || c == '\\') to.Append('\\').Append(c);
                else if (c < ' ' || c > '~') to.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                else to.Append(c);
            }
            to.Append('"');
        }

        /// <summary>Objects become Dictionary, arrays List, numbers double. Throws FormatException.</summary>
        public static object Parse(string text)
        {
            var at = 0;
            var value = Value(text, ref at, 0);
            Space(text, ref at);
            if (at != text.Length) throw new FormatException("text after the JSON value");
            return value;
        }

        private static object Value(string s, ref int at, int depth)
        {
            if (depth > MaxDepth) throw new FormatException("JSON is nested too deeply");
            Space(s, ref at);
            switch (Peek(s, at))
            {
                case '{':
                    var map = new Dictionary<string, object>();
                    at++;
                    Space(s, ref at);
                    if (Peek(s, at) == '}') { at++; return map; }
                    while (true)
                    {
                        Space(s, ref at);
                        var key = Text(s, ref at);
                        Space(s, ref at);
                        Expect(s, ref at, ':');
                        map[key] = Value(s, ref at, depth + 1);
                        Space(s, ref at);
                        if (Peek(s, at) == ',') { at++; continue; }
                        Expect(s, ref at, '}');
                        return map;
                    }
                case '[':
                    var list = new List<object>();
                    at++;
                    Space(s, ref at);
                    if (Peek(s, at) == ']') { at++; return list; }
                    while (true)
                    {
                        list.Add(Value(s, ref at, depth + 1));
                        Space(s, ref at);
                        if (Peek(s, at) == ',') { at++; continue; }
                        Expect(s, ref at, ']');
                        return list;
                    }
                case '"': return Text(s, ref at);
                case 't': Word(s, ref at, "true"); return true;
                case 'f': Word(s, ref at, "false"); return false;
                case 'n': Word(s, ref at, "null"); return null;
                default: return Number(s, ref at);
            }
        }

        private static string Text(string s, ref int at)
        {
            Expect(s, ref at, '"');
            var to = new StringBuilder();
            while (true)
            {
                var c = Peek(s, at++);
                if (c == '"') return to.ToString();
                if (c < ' ') throw new FormatException("control character in a JSON string");
                if (c != '\\') { to.Append(c); continue; }
                c = Peek(s, at++);
                switch (c)
                {
                    case '"': case '\\': case '/': to.Append(c); break;
                    case 'b': to.Append('\b'); break;
                    case 'f': to.Append('\f'); break;
                    case 'n': to.Append('\n'); break;
                    case 'r': to.Append('\r'); break;
                    case 't': to.Append('\t'); break;
                    case 'u':
                        if (at + 4 > s.Length) throw new FormatException("short \\u escape");
                        to.Append((char)ushort.Parse(s.Substring(at, 4), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture));
                        at += 4;
                        break;
                    default: throw new FormatException("unknown escape");
                }
            }
        }

        private static object Number(string s, ref int at)
        {
            var start = at;
            while (at < s.Length && "+-.0123456789eE".IndexOf(s[at]) >= 0) at++;
            return double.Parse(s.Substring(start, at - start), NumberStyles.Float, CultureInfo.InvariantCulture);
        }

        private static void Word(string s, ref int at, string word)
        {
            if (string.CompareOrdinal(s, at, word, 0, word.Length) != 0) throw new FormatException("unknown JSON word");
            at += word.Length;
        }

        private static void Space(string s, ref int at)
        {
            while (at < s.Length && (s[at] == ' ' || s[at] == '\n' || s[at] == '\r' || s[at] == '\t')) at++;
        }

        private static char Peek(string s, int at)
        {
            if (at >= s.Length) throw new FormatException("JSON ends early");
            return s[at];
        }

        private static void Expect(string s, ref int at, char c)
        {
            if (Peek(s, at) != c) throw new FormatException("expected " + c);
            at++;
        }
    }
}
