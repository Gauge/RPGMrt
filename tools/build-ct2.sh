#!/usr/bin/env bash
set -euo pipefail
cd -P "$(dirname "$0")/.."

target=${1:?pass the release target triple}
out=${2:?pass an installation directory}
mkdir -p "$out"
work=${CARGO_TARGET_DIR:-"$PWD/target"}/ct2-native
mkdir -p "$work"
work=$(realpath "$work")

checkout() {
    local dest=$1 url=$2 revision=$3
    if [[ ! -f "$dest/.rpgmrt-source-ready" ]]; then
        git init -q "$dest"
        git -C "$dest" fetch -q --depth 1 "$url" "$revision"
        git -C "$dest" -c advice.detachedHead=false checkout -q "$revision"
        if [[ -d "$dest/third_party/ruy" ]]; then
            git -C "$dest" submodule update --init --depth 1 -- \
                third_party/cpu_features third_party/spdlog third_party/ruy
            git -C "$dest/third_party/ruy" submodule update --init --depth 1 -- third_party/cpuinfo
        fi
        touch "$dest/.rpgmrt-source-ready"
    fi
    [[ $(git -C "$dest" rev-parse HEAD) == "$revision" ]]
}

# Both archives reuse the same pinned source trees.
exec 9>"$work/.lock"
flock 9
checkout "$work/ctranslate2" https://github.com/OpenNMT/CTranslate2.git 88e735ac42a2a97c7c10daec4e7ce9db49edf562
checkout "$work/sentencepiece" https://github.com/google/sentencepiece.git 31646a467d2051eb904e0b45de3a73e91fe1c1e3
flock -u 9

flags=()
suffix=
case "$target" in
    x86_64-unknown-linux-gnu) ;;
    x86_64-pc-windows-gnu)
        suffix=.exe
        flags+=(-DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64
            "-DCMAKE_C_COMPILER=${CC_x86_64_pc_windows_gnu:-x86_64-w64-mingw32-gcc}"
            "-DCMAKE_CXX_COMPILER=${CXX_x86_64_pc_windows_gnu:-x86_64-w64-mingw32-g++}"
            "-DCMAKE_RC_COMPILER=${RC_x86_64_pc_windows_gnu:-x86_64-w64-mingw32-windres}")
        ;;
    *) printf 'Unsupported CTranslate2 target %s\n' "$target" >&2; exit 2 ;;
esac
build="$work/$target"
exec 8>"$build.lock"
flock 8
cmake -Wno-dev -G Ninja -S tools/ct2 -B "$build" "-DCT2_SOURCE=$work/ctranslate2" \
    "-DSPM_SOURCE=$work/sentencepiece" -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 "${flags[@]}"
cmake --build "$build" --target rpgmrt-ct2 --parallel "${CARGO_BUILD_JOBS:-4}"
install -m755 "$build/rpgmrt-ct2$suffix" "$out/rpgmrt-ct2$suffix"

if [[ -n "${3:-}" ]]; then
    # Include the vendored dependencies compiled into this executable.
    kept=(
        ctranslate2/LICENSE
        ctranslate2/third_party/cpu_features/LICENSE
        ctranslate2/third_party/ruy/LICENSE
        ctranslate2/third_party/ruy/third_party/cpuinfo/LICENSE
        ctranslate2/third_party/ruy/third_party/cpuinfo/deps/clog/LICENSE
        ctranslate2/third_party/spdlog/LICENSE
        sentencepiece/LICENSE
        sentencepiece/third_party/absl/LICENSE
        sentencepiece/third_party/darts_clone/LICENSE
        sentencepiece/third_party/esaxx/LICENSE
        sentencepiece/third_party/protobuf-lite/LICENSE
    )
    {
        printf '\nCTranslate2 4.9.1 and SentencePiece 0.2.1, bundled in rpgmrt-ct2%s\n' "$suffix"
        for path in "${kept[@]}"; do
            printf '\n--- %s ---\n' "$path"
            cat -- "$work/$path"
        done
        printf '\n--- fmt (in spdlog) ---\n'
        sed -n '1,/^ \*\//p' "$work/ctranslate2/third_party/spdlog/include/spdlog/fmt/bundled/format.h"
        printf '\n--- JSON for Modern C++ 3.11.2 and its bundled Hedley macros ---\n'
        sed 's/^Copyright (c) 2026 the RPGMrt contributors$/Copyright (c) 2013-2022 Niels Lohmann <https:\/\/nlohmann.me>\nCopyright (c) 2016-2021 Evan Nemerson <evan@nemerson.com>/' LICENSE
    } >> "$3"
fi
