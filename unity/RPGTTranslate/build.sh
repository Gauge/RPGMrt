#!/usr/bin/env bash
# Builds RPGTTranslate.dll into target/unity/. See README.md.
#   build.sh fetch   download the packages once (needs the network)
#   build.sh         test and build (no network)
set -euo pipefail
cd "$(dirname "$0")"
out=$(realpath -m ../../target/unity)
deps=$out/deps
export NUGET_PACKAGES=$deps/nuget DOTNET_CLI_HOME=$deps/home
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 DOTNET_SKIP_FIRST_TIME_EXPERIENCE=1 DOTNET_GENERATE_ASPNET_CERTIFICATE=false
# No compiler servers that outlive the build.
export UseSharedCompilation=false MSBUILDDISABLENODEREUSE=1
mkdir -p "$deps/home"

# The plugin compiles against these, and they are never shipped with it.
xunity=XUnity.AutoTranslator-BepInEx-5.6.3.1.zip
xunity_url=https://github.com/bbepis/XUnity.AutoTranslator/releases/download/v5.6.3.1/$xunity
xunity_sha256=6c3ff03aafe9708f25c2115c0c04c255b6a9d88e716896ae7bacb590a8777609

case ${1:-build} in
fetch)
    curl -fsSL -o "$deps/$xunity" "$xunity_url"
    echo "$xunity_sha256  $deps/$xunity" | sha256sum -c -
    rm -rf "$deps/xunity"
    unzip -q "$deps/$xunity" -d "$deps/xunity"
    dotnet restore RPGTTranslate.csproj --locked-mode
    dotnet restore tests/Tests.csproj --locked-mode
    ;;
build)
    dotnet restore RPGTTranslate.csproj --locked-mode
    dotnet restore tests/Tests.csproj --locked-mode
    dotnet run --project tests/Tests.csproj --no-restore -c Release
    dotnet build RPGTTranslate.csproj --no-restore --no-incremental -c Release -v quiet
    cp "$out/bin/RPGTTranslate/Release/net35/RPGTTranslate.dll" "$out/"
    sha256sum "$out/RPGTTranslate.dll"
    ;;
*) echo "usage: build.sh [fetch]" >&2; exit 2 ;;
esac
