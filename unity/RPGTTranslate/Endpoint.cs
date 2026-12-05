using System;
using System.Collections;
using System.Reflection;
using XUnity.AutoTranslator.Plugin.Core.Endpoints;
using XUnity.Common.Logging;

namespace RPGTTranslate
{
    /// <summary>
    /// XUnity asks for one line per call and may have any number of calls open.
    /// The Batcher groups them, so one line without an answer never holds up another.
    /// </summary>
    public sealed class Endpoint : ITranslateEndpoint
    {
        private Batcher _batcher;

        public string Id { get { return "RPGTTranslate"; } }
        public string FriendlyName { get { return "RPGT"; } }
        public int MaxConcurrency { get { return int.MaxValue; } }
        public int MaxTranslationsPerRequest { get { return 1; } }

        public void Initialize(IInitializationContext context)
        {
            var directory = context.TranslatorDirectory;
            Connection connection;
            try { connection = Connection.Load(directory); }
            catch (Exception e) { throw new EndpointInitializationException("RPGT is not available: " + e.Message); }
            AllowLongWaits();
            context.DisableSpamChecks();
            Fonts.Start(directory);
            Fit.Start(directory);
            Typing.Start();
            Setter.Start();
            _batcher = new Batcher(connection, () => Connection.Load(directory), message => XuaLogger.AutoTranslator.Warn("[RPGT] " + message));
        }

        public IEnumerator Translate(ITranslationContext context)
        {
            var line = _batcher.Add(context.SourceLanguage, context.DestinationLanguage, context.UntranslatedText);
            while (line.Result == null) yield return null;
            context.Complete(line.Result);
        }

        /// <summary>
        /// XUnity fails a call after 150 seconds and stops for good after five failures.
        /// It has no setting for this, so the limit is raised here. Without it the
        /// plugin refuses to start, and the game keeps its original text.
        /// </summary>
        private static void AllowLongWaits()
        {
            var settings = typeof(ITranslateEndpoint).Assembly.GetType("XUnity.AutoTranslator.Plugin.Core.Configuration.Settings");
            var timeout = settings == null ? null : settings.GetField("Timeout", BindingFlags.Public | BindingFlags.Static);
            if (timeout == null || timeout.FieldType != typeof(float) || timeout.IsInitOnly || timeout.IsLiteral)
                throw new EndpointInitializationException("RPGT does not support this version of XUnity.AutoTranslator.");
            timeout.SetValue(null, 1000000f);
        }
    }
}
