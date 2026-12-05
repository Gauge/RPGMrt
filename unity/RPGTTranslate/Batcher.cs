using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Net;
using System.Text;
using System.Threading;

namespace RPGTTranslate
{
    /// <summary>One line of game text. Result stays null until a usable translation arrives.</summary>
    internal sealed class Line
    {
        public long Id;
        public string From, To, Text;
        public List<string> Codes;
        public volatile string Result;
        public DateTime Due;
        public int Failures, Refusals;
        /// <summary>The app rejected a batch with this line in it, so it is sent by itself.</summary>
        public bool Alone;
    }

    /// <summary>
    /// Groups waiting lines into requests and retries until each has an answer.
    /// Nothing here reports a failure to XUnity, which gives up after five.
    /// </summary>
    internal sealed class Batcher
    {
        public const int Protocol = 1;
        private const int MaxLines = 32;
        private const int MaxReplyBytes = 4 << 20;
        private const int Workers = 4;

        private readonly object _gate = new object();
        private readonly List<Line> _waiting = new List<Line>();
        private readonly Func<Connection> _load;
        private readonly Action<string> _log;
        private readonly TimeSpan _gather = TimeSpan.FromMilliseconds(50);
        private readonly int _timeoutMs;
        private readonly double _retrySeconds;
        private Connection _connection;
        private long _lastId;
        private bool _started, _down;

        public Batcher(Connection connection, Func<Connection> load, Action<string> log, int timeoutMs = 120000, double retrySeconds = 1)
        {
            _connection = connection;
            _load = load;
            _log = log;
            _timeoutMs = timeoutMs;
            _retrySeconds = retrySeconds;
        }

        public Line Add(string from, string to, string text)
        {
            var line = new Line { From = from, To = to, Text = text, Codes = Codes.In(text), Due = DateTime.UtcNow + _gather };
            if (!Codes.CanSend(text)) return line;
            lock (_gate)
            {
                line.Id = ++_lastId;
                _waiting.Add(line);
                if (!_started)
                {
                    _started = true;
                    for (var i = 0; i < Workers; i++)
                        new Thread(Work) { IsBackground = true, Name = "RPGTTranslate" }.Start();
                }
                Monitor.PulseAll(_gate);
            }
            return line;
        }

        private void Work()
        {
            while (true)
            {
                var batch = Take();
                var rejected = false;
                var understood = false;
                string problem = null;
                try
                {
                    var reply = Send(batch, out rejected);
                    rejected = true;
                    Accept(batch, reply);
                    understood = true;
                }
                catch (Exception e)
                {
                    problem = e.GetType().Name;
                }
                try { Finish(batch, rejected, understood, problem); }
                catch (Exception) { /* a logger may throw; the lines are already queued again */ }
            }
        }

        private List<Line> Take()
        {
            lock (_gate)
            {
                while (true)
                {
                    var now = DateTime.UtcNow;
                    var next = TimeSpan.FromSeconds(60);
                    Line first = null;
                    foreach (var line in _waiting)
                    {
                        if (line.Due <= now) { first = line; break; }
                        if (line.Due - now < next) next = line.Due - now;
                    }
                    if (first == null)
                    {
                        Monitor.Wait(_gate, next + TimeSpan.FromMilliseconds(1));
                        continue;
                    }
                    var batch = new List<Line> { first };
                    if (!first.Alone)
                        foreach (var line in _waiting)
                        {
                            if (batch.Count == MaxLines) break;
                            if (line != first && !line.Alone && line.Due <= now + _gather && line.From == first.From && line.To == first.To)
                                batch.Add(line);
                        }
                    foreach (var line in batch) _waiting.Remove(line);
                    return batch;
                }
            }
        }

        private void Finish(List<Line> batch, bool rejected, bool understood, string problem)
        {
            string message = null;
            lock (_gate)
            {
                foreach (var line in batch)
                {
                    if (line.Result != null) continue;
                    double wait;
                    if (understood) wait = Wait(++line.Refusals, 60);
                    else
                    {
                        wait = Wait(++line.Failures, 10);
                        if (rejected) line.Alone = true;
                    }
                    line.Due = DateTime.UtcNow + TimeSpan.FromSeconds(wait);
                    _waiting.Add(line);
                }
                // A rejected request still shows that the app is there.
                var down = !understood && !rejected;
                if (down != _down)
                {
                    _down = down;
                    message = !down ? "The translator is answering again."
                        : "The translator did not answer (" + problem + "). Lines stay in the original language and are asked again.";
                }
                Monitor.PulseAll(_gate);
            }
            if (message != null) _log(message);
        }

        private double Wait(int tries, double most)
        {
            return Math.Min(most, _retrySeconds * Math.Pow(2, Math.Min(tries, 10) - 1));
        }

        /// <summary>rejected is true when the app blames the request, not its own state.</summary>
        private string Send(List<Line> batch, out bool rejected)
        {
            rejected = false;
            Connection connection;
            bool down;
            lock (_gate) down = _down;
            if (down)
            {
                // The app may have restarted with another port or token.
                try
                {
                    var fresh = _load();
                    lock (_gate) _connection = fresh;
                }
                catch (Exception) { /* keep the old one: the file may be half written */ }
            }
            lock (_gate) connection = _connection;
            var body = Encoding.ASCII.GetBytes(Body(batch));
#pragma warning disable SYSLIB0014 // the only client that .NET 3.5, Mono and .NET 6 share
            var request = (HttpWebRequest)WebRequest.Create(connection.Url);
#pragma warning restore SYSLIB0014
            request.Method = "POST";
            request.ContentType = "application/json";
            request.Headers["Authorization"] = "Bearer " + connection.Token;
            request.Proxy = null;
            request.AllowAutoRedirect = false;
            request.KeepAlive = false;
            request.Timeout = _timeoutMs;
            request.ReadWriteTimeout = _timeoutMs;
            request.ContentLength = body.Length;
            try
            {
                using (var to = request.GetRequestStream()) to.Write(body, 0, body.Length);
                using (var response = (HttpWebResponse)request.GetResponse())
                {
                    if (response.StatusCode != HttpStatusCode.OK) throw new WebException("status " + (int)response.StatusCode);
                    using (var from = response.GetResponseStream()) return Read(from);
                }
            }
            catch (WebException e)
            {
                if (e.Response != null)
                {
                    var status = ((HttpWebResponse)e.Response).StatusCode;
                    rejected = status == HttpStatusCode.BadRequest || status == HttpStatusCode.InternalServerError;
                    e.Response.Close();
                }
                throw;
            }
        }

        private static string Read(Stream from)
        {
            var to = new MemoryStream();
            var buffer = new byte[16384];
            int count;
            while ((count = from.Read(buffer, 0, buffer.Length)) > 0)
            {
                to.Write(buffer, 0, count);
                if (to.Length > MaxReplyBytes) throw new FormatException("the reply is too long");
            }
            return new UTF8Encoding(false, true).GetString(to.ToArray());
        }

        private static string Body(List<Line> batch)
        {
            var to = new StringBuilder("{\"v\":").Append(Protocol).Append(",\"from\":");
            Json.Quote(to, batch[0].From);
            to.Append(",\"to\":");
            Json.Quote(to, batch[0].To);
            to.Append(",\"lines\":[");
            for (var i = 0; i < batch.Count; i++)
            {
                if (i > 0) to.Append(',');
                to.Append("{\"id\":").Append(batch[i].Id.ToString(CultureInfo.InvariantCulture)).Append(",\"text\":");
                Json.Quote(to, batch[i].Text);
                to.Append(",\"codes\":[");
                for (var j = 0; j < batch[i].Codes.Count; j++)
                {
                    if (j > 0) to.Append(',');
                    Json.Quote(to, batch[i].Codes[j]);
                }
                to.Append("]}");
            }
            return to.Append("]}").ToString();
        }

        /// <summary>Takes each usable answer by id. Anything else leaves its line waiting.</summary>
        private static void Accept(List<Line> batch, string reply)
        {
            object version, value;
            var root = Json.Parse(reply) as Dictionary<string, object>;
            if (root == null || !root.TryGetValue("v", out version) || !(version is double) || (double)version != Protocol
                || !root.TryGetValue("lines", out value) || !(value is List<object>))
                throw new FormatException("not a reply this plugin understands");

            var answers = new Dictionary<double, string>();
            foreach (var entry in (List<object>)value)
            {
                var line = entry as Dictionary<string, object>;
                object id, text;
                if (line == null || !line.TryGetValue("id", out id) || !(id is double)) continue;
                line.TryGetValue("text", out text);
                // Two answers for one line: neither can be trusted.
                answers[(double)id] = answers.ContainsKey((double)id) ? null : text as string;
            }
            foreach (var line in batch)
            {
                string text;
                if (answers.TryGetValue(line.Id, out text) && text != null && text.Trim().Length > 0
                    && Codes.CanSend(text) && Codes.Intact(line.Codes, text))
                    line.Result = text;
            }
        }
    }
}
