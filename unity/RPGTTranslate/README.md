# RPGTTranslate.dll

A translator for [XUnity.AutoTranslator](https://github.com/bbepis/XUnity.AutoTranslator) that asks the RPGT app on the same computer. It sends game text to a loopback address only. It also makes translated text fit and adds missing characters. The same DLL works in Mono and IL2CPP games.

## Build
You need Bash, curl, unzip and the .NET SDK 10.0.404 (`dotnet` on `PATH`). Check the SDK download against the SHA-512 in [Microsoft's release list](https://builds.dotnet.microsoft.com/dotnet/release-metadata/10.0/releases.json). For `dotnet-sdk-10.0.404-linux-x64.tar.gz` it is `577d0eb17fec33d029104c5c63a1ab0accc3e28776274abef2218dbac5af18d2109b5406d26b31d76f5c245215e3ba0926a94c20246c672c41847c9e1eb1dc50`.

```sh
unity/RPGTTranslate/build.sh fetch   # once, with the network
unity/RPGTTranslate/build.sh         # tests, then builds; no network
```

The result is `target/unity/RPGTTranslate.dll`. The script prints its SHA-256. The same source and SDK give the same file.

To test the plugin against the app's server as well, run this after `build.sh`:

```sh
RPGT_UNITY_PLUGIN_TESTS=$PWD/target/unity/bin/Tests/Release/net10.0/Tests.dll cargo test -p rpgt-unity --test plugin -- --ignored
```

## Release build
`tools/release.sh` runs `unity/RPGTTranslate/build.sh` before creating the archives (stopping the release if a plugin test fails) and copies `target/unity/RPGTTranslate.dll` into both the Linux and Windows archives. Run `unity/RPGTTranslate/build.sh fetch` once on the release machine to populate `target/unity/deps`.

Ship only this DLL. It contains no XUnity code, and the project's own `LICENSE` covers it. Raise `<Version>` in `RPGTTranslate.csproj` when the plugin changes.

## Updating XUnity
Change the version and hash in `build.sh`, then run both commands. The plugin relies on five internals of XUnity:
- A time limit that has no setting. If that field is gone, a test fails and the plugin refuses to start.
- `AutoTranslationPlugin.SetText` and `TranslateOrQueueWebJob`, with their parameter names, to make text fit. If one is gone, a test fails and text keeps its size.
- `AutoTranslationPlugin.WaitForTextStablization`, with its parameter names, and `ComponentExtensions.GetText`, to translate a line soon after its last letter. If one is gone, a test fails and translations appear a little later.
- `TextTranslationInfo.TranslatedText`, for right-to-left text. If it is gone, a test fails and such text may be translated twice.
