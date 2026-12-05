using System;
using System.Collections.Generic;
using System.Reflection;

namespace RPGTTranslate
{
    /// <summary>
    /// The engine's objects by member name. One DLL serves every Unity version
    /// and both backends, so it cannot refer to the engine's types. A member
    /// that a game lacks reads as null.
    /// </summary>
    internal static class Member
    {
        private static readonly Dictionary<KeyValuePair<Type, string>, PropertyInfo> Known = new Dictionary<KeyValuePair<Type, string>, PropertyInfo>();

        public static PropertyInfo Find(object target, string name)
        {
            var key = new KeyValuePair<Type, string>(target.GetType(), name);
            PropertyInfo property;
            if (!Known.TryGetValue(key, out property))
            {
                // The most derived one: a type may redefine a property of its base.
                for (var type = key.Key; type != null && property == null; type = type.BaseType)
                    property = type.GetProperty(name, BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly);
                Known[key] = property;
            }
            return property;
        }

        public static object Get(object target, string name)
        {
            var property = target == null ? null : Find(target, name);
            return property == null || !property.CanRead ? null : property.GetValue(target, null);
        }

        /// <summary>A number, an enum's value, or NaN.</summary>
        public static float Number(object target, string name)
        {
            var value = Get(target, name);
            return value == null ? float.NaN : Convert.ToSingle(value is Enum ? Convert.ToInt32(value) : value);
        }

        public static float Field(object target, string name)
        {
            var field = target == null ? null : target.GetType().GetField(name);
            return field == null ? float.NaN : Convert.ToSingle(field.GetValue(target));
        }

        public static void Set(object target, string name, float value)
        {
            var property = Find(target, name);
            if (property == null || !property.CanWrite) return;
            var type = property.PropertyType;
            property.SetValue(target, type.IsEnum ? Enum.ToObject(type, (int)value) : Convert.ChangeType(value, type), null);
        }
    }
}
