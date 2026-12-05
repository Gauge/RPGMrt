using System;
using System.Collections.Generic;
using System.IO;
using System.Net;

namespace RPGTTranslate
{
    /// <summary>Where the app listens, and the token for this session.</summary>
    internal sealed class Connection
    {
        public const string UrlVariable = "RPGT_TRANSLATE_URL";
        public const string TokenVariable = "RPGT_TRANSLATE_TOKEN";
        public const string FileName = "RPGTTranslate.json";

        public readonly Uri Url;
        public readonly string Token;

        public Connection(string url, string token)
        {
            // Only a literal loopback address: a name such as localhost could resolve elsewhere.
            Uri parsed;
            IPAddress address;
            if (!Uri.TryCreate(url, UriKind.Absolute, out parsed) || parsed.Scheme != "http"
                || !IPAddress.TryParse(parsed.DnsSafeHost, out address) || !IPAddress.IsLoopback(address))
                throw new InvalidOperationException("The translator address must be http:// with a loopback IP address.");
            if (string.IsNullOrEmpty(token)) throw new InvalidOperationException("The translator token is missing.");
            foreach (var c in token)
                if (c <= ' ' || c > '~') throw new InvalidOperationException("The translator token has a character that cannot be sent.");
            Url = parsed;
            Token = token;
        }

        /// <summary>The environment when it is set, otherwise the file the app writes.</summary>
        public static Connection Load(string directory)
        {
            var url = Environment.GetEnvironmentVariable(UrlVariable);
            var token = Environment.GetEnvironmentVariable(TokenVariable);
            if (!string.IsNullOrEmpty(url)) return new Connection(url, token);
            var file = Json.Parse(File.ReadAllText(Path.Combine(directory, FileName))) as Dictionary<string, object>;
            if (file == null) throw new InvalidOperationException(FileName + " is not a JSON object.");
            object fileUrl, fileToken;
            file.TryGetValue("url", out fileUrl);
            file.TryGetValue("token", out fileToken);
            return new Connection(fileUrl as string, fileToken as string);
        }
    }
}
