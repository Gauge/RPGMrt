using System;
using System.Reflection;
using XUnity.AutoTranslator.Plugin.Core.Endpoints;
using XUnity.Common.Utilities;

namespace RPGTTranslate
{
    /// <summary>
    /// Some games have their own kind of text that refuses the engine's way to
    /// set it. A translation is then set as the engine would.
    /// </summary>
    internal static class Setter
    {
        public static void Start() { HookingHelper.PatchType(typeof(OnSet), false); }

        private static class OnSet
        {
            public static MethodBase TargetMethod(object harmony)
            {
                var type = typeof(ITranslateEndpoint).Assembly.GetType("XUnity.AutoTranslator.Plugin.Core.Text.DefaultTextComponentManipulator");
                return type == null ? null : type.GetMethod("SetText");
            }

            public static Exception Finalizer(object ui, string text, Exception __exception)
            {
                return __exception == null || SetAsEngine(ui, text) ? null : __exception;
            }
        }

        /// <summary>Uses the kinds of text that the game's own one is made from.</summary>
        public static bool SetAsEngine(object ui, string text)
        {
            const BindingFlags own = BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly;
            var refused = false;
            for (var type = ui.GetType(); type != null; type = type.BaseType)
            {
                var property = type.GetProperty("text", own);
                var set = property == null ? null : property.GetSetMethod();
                if (set == null || set.IsAbstract) continue;
                if (refused)
                {
                    try
                    {
                        set.CreateFastDelegate(true, true)(ui, text);
                        return true;
                    }
                    catch (Exception) { /* The next one may take it. */ }
                }
                refused = true;
            }
            return false;
        }
    }
}
