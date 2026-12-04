#!/usr/bin/env bash
# Export a tagged commit of the development repository as the public source
# tree, then scan it for anything that must not be published.
#
#   tools/export-public.sh <tag> <dest-dir>
#
# The tree comes from `git archive <tag>`. Everything matched by the tag's
# tools/public-exclude.txt is removed, along with the export's own private
# inputs (the exclude list, tools/public-guard.txt) and .git-blame-ignore-revs,
# whose commits exist only in the private history.
#
# The guard scan then fails the export (exit 1) on any of:
#   - a task id (\bW[0-9]{2,3}\b), minus WID_ALLOW below;
#   - "the owner";
#   - each private term in the tag's tools/public-guard.txt (home path, LAN
#     endpoints, machine names, sample-game titles, unwanted content terms);
#   - a relative link in a Markdown or HTML file that does not resolve,
#     reported separately when it points at an excluded file;
#   - a plain mention of an excluded file;
#   - a file over 20 MB.
# The tree is left in place for inspection either way; the full hit list is
# written next to it as <dest-dir>.guard.txt. See docs/releasing.md,
# "Publishing to the public repo".
set -euo pipefail

die() {
    printf 'export-public: %s\n' "$*" >&2
    exit 2
}

[[ $# == 2 ]] || die "usage: tools/export-public.sh <tag> <dest-dir>"
tag=$1
dest=$2
cd -P "$(dirname "$0")/.."
repo=$PWD

# False positives of the task-id pattern: Perl regexes matched against a
# "path:line:text" hit. None were found in the tree when this script was
# written; add one here, with the reason, when a real one appears.
WID_ALLOW=()

# Files allowed to match one guard check, as "<label>|<path>".
# Keep it empty for the content-term check: that one covers every file.
# This script names its own "the owner" check.
GUARD_ALLOW=("the owner|tools/export-public.sh")

MAX_BYTES=$((20 * 1024 * 1024))

commit=$(git rev-parse --verify --quiet "$tag^{commit}") || die "no such tag or commit: $tag"
git cat-file -e "$commit:tools/public-exclude.txt" 2>/dev/null ||
    die "$tag has no tools/public-exclude.txt"
git cat-file -e "$commit:tools/public-guard.txt" 2>/dev/null ||
    die "$tag has no tools/public-guard.txt"

resolved=$(realpath -m -- "$dest")
case "$resolved/" in
    "$repo/"*) die "the destination must be outside the repository" ;;
esac
if [[ -e "$dest" ]]; then
    [[ -d "$dest" && -z "$(ls -A -- "$dest")" ]] || die "$dest exists and is not an empty directory"
fi
mkdir -p -- "$dest"
dest=$(cd -P -- "$dest" && pwd)
report="$dest.guard.txt"

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

git show "$commit:tools/public-exclude.txt" >"$work/exclude"
git show "$commit:tools/public-guard.txt" >"$work/guard"
git archive --format=tar "$commit" | tar -x -C "$dest"

# --- Remove the private paths ----------------------------------------------

patterns=()
while IFS= read -r line || [[ -n "$line" ]]; do
    line=${line%%#*}
    line=${line#"${line%%[![:space:]]*}"}
    line=${line%"${line##*[![:space:]]}"}
    [[ -n "$line" ]] && patterns+=("$line")
done <"$work/exclude"

removed=()
stale=()
shopt -s nullglob dotglob globstar
always=(tools/public-exclude.txt tools/public-guard.txt .git-blame-ignore-revs)
for pattern in "${patterns[@]}" "${always[@]}"; do
    pattern=${pattern%/}
    # The pattern is deliberately unquoted so its glob characters expand.
    matches=()
    # A pattern without glob characters stays literal under nullglob, so
    # check that each match exists.
    for match in "$dest"/$pattern; do
        if [[ -e "$match" || -L "$match" ]]; then matches+=("$match"); fi
    done
    if [[ ${#matches[@]} == 0 ]]; then
        # The always-removed inputs may be listed in the exclude file too, or
        # be absent from the tag; only the exclude file's own entries go stale.
        if ! printf '%s\n' "${always[@]}" | grep -qxF -- "$pattern"; then
            stale+=("$pattern")
        fi
        continue
    fi
    for match in "${matches[@]}"; do
        path=${match#"$dest"/}
        [[ -d "$match" ]] && path="$path/"
        removed+=("$path")
        rm -rf -- "$match"
    done
done
shopt -u nullglob dotglob globstar
find "$dest" -mindepth 1 -type d -empty -delete
printf '%s\n' "${removed[@]}" | sort -u >"$work/removed"

# --- Guard scan -------------------------------------------------------------

: >"$report"
failed=0
summary=()

# record <label> <hits-file>: count, print and log the hits of one check.
record() {
    local label=$1 hits=$2 count
    count=$(grep -c '' "$hits" || true)
    summary+=("$(printf '%-28s %s' "$label" "$count")")
    ((count == 0)) && return 0
    failed=1
    {
        printf '\n== %s: %s\n' "$label" "$count"
        cat "$hits"
    } >>"$report"
    printf '\n== %s: %s\n' "$label" "$count"
    head -n 25 "$hits"
    ((count > 25)) && printf '   ... %s more in %s\n' "$((count - 25))" "$report"
    return 0
}

# scan <label> <grep -P flags> <regex>: text files only, paths relative.
scan() {
    local label=$1 flags=$2 regex=$3 out="$work/hits" entry allowed
    (cd "$dest" && grep -rInP $flags -- "$regex" . || true) | sed 's#^\./##' >"$out"
    for entry in "${GUARD_ALLOW[@]}"; do
        [[ "${entry%%|*}" == "$label" ]] || continue
        allowed=${entry#*|}
        grep -v -F -- "$allowed:" "$out" >"$out.tmp" || true
        mv "$out.tmp" "$out"
    done
    if [[ "$label" == "task id" ]]; then
        for allowed in "${WID_ALLOW[@]}"; do
            grep -v -P -- "$allowed" "$out" >"$out.tmp" || true
            mv "$out.tmp" "$out"
        done
    fi
    record "$label" "$out"
}

scan "task id" "" '\bW[0-9]{2,3}\b'
scan "the owner" "-i" '\bthe owner\b'
while IFS= read -r line || [[ -n "$line" ]]; do
    [[ -z "$line" || "$line" == \#* ]] && continue
    scan "${line%%|*}" "-i" "${line#*|}"
done <"$work/guard"

# Links in Markdown and HTML files, resolved inside the exported tree.
python3 -I - "$dest" "$work/removed" >"$work/links" <<'PY'
import os, re, sys
from urllib.parse import unquote

root, removed_file = sys.argv[1], sys.argv[2]
removed = [l.strip() for l in open(removed_file, encoding="utf-8") if l.strip()]

def excluded(rel):
    return any(rel == r.rstrip("/") or (r.endswith("/") and rel.startswith(r)) for r in removed)

md_link = re.compile(r"!?\[[^\]]*\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)")
md_ref = re.compile(r"^\s*\[[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)", re.M)
html_link = re.compile(r"""(?:href|src)\s*=\s*["']([^"']+)["']""", re.I)
fence = re.compile(r"^(```|~~~).*?^\1", re.M | re.S)

for dirpath, _, files in os.walk(root):
    for name in sorted(files):
        if not name.lower().endswith((".md", ".html", ".htm")):
            continue
        path = os.path.join(dirpath, name)
        rel_file = os.path.relpath(path, root)
        text = open(path, encoding="utf-8", errors="replace").read()
        if name.lower().endswith(".md"):
            # Code blocks are examples, not links; keep line numbers.
            text = fence.sub(lambda m: "\n" * m.group(0).count("\n"), text)
            targets = [(m.start(), m.group(1)) for r in (md_link, md_ref) for m in r.finditer(text)]
            targets += [(m.start(), m.group(1)) for m in html_link.finditer(text)]
        else:
            targets = [(m.start(), m.group(1)) for m in html_link.finditer(text)]
        for pos, target in sorted(targets):
            if re.match(r"^[a-z][a-z0-9+.-]*:", target, re.I) or target.startswith(("#", "//")):
                continue
            target = unquote(target.split("#", 1)[0].split("?", 1)[0])
            if not target:
                continue
            base = root if target.startswith("/") else os.path.dirname(path)
            resolved = os.path.normpath(os.path.join(base, target.lstrip("/")))
            rel = os.path.relpath(resolved, root)
            if os.path.exists(resolved) and not rel.startswith(".."):
                continue
            kind = "excluded" if excluded(rel) else "broken"
            line = text.count("\n", 0, pos) + 1
            print(f"{kind}\t{rel_file}:{line}: {target}")
PY
grep -P '^excluded\t' "$work/links" | cut -f2- >"$work/hits" || true
record "link to excluded file" "$work/hits"
grep -P '^broken\t' "$work/links" | cut -f2- >"$work/hits" || true
record "broken link" "$work/hits"

# Plain mentions of the excluded paths from tools/public-exclude.txt (the
# always-removed export inputs are described in docs/releasing.md).
grep -v -x -F -e tools/public-exclude.txt -e tools/public-guard.txt -e .git-blame-ignore-revs \
    "$work/removed" >"$work/mention-terms" || true
if [[ -s "$work/mention-terms" ]]; then
    (cd "$dest" && grep -rInF -f "$work/mention-terms" . || true) | sed 's#^\./##' >"$work/hits"
else
    : >"$work/hits"
fi
record "mention of excluded file" "$work/hits"

(cd "$dest" && find . -type f -size +"$MAX_BYTES"c -printf '%P: %s bytes\n') >"$work/hits"
record "file over 20 MB" "$work/hits"

# --- Summary ---------------------------------------------------------------

files=$(find "$dest" -type f | wc -l)
bytes=$(du -sb "$dest" | cut -f1)
printf '\nPublic export of %s (%s)\n' "$tag" "$(git rev-parse --short=12 "$commit")"
printf '  tree:  %s\n' "$dest"
printf '  files: %s\n' "$files"
printf '  size:  %s bytes (%s)\n' "$bytes" "$(numfmt --to=iec-i --suffix=B "$bytes")"
printf '  excluded (%s):\n' "$(grep -c '' "$work/removed")"
sed 's/^/    /' "$work/removed"
if ((${#stale[@]})); then
    printf '  exclude patterns that matched nothing (stale?):\n'
    printf '    %s\n' "${stale[@]}"
fi
printf '  guard scan:\n'
printf '    %s\n' "${summary[@]}"
printf '  build from this tree with RPGMRT_BUILD_COMMIT=%s\n' "$(git rev-parse --short "$commit")"

if ((failed)); then
    printf '\nNOT publishable: the guard scan flagged the hits above (all of them in %s).\n' "$report"
    exit 1
fi
rm -f -- "$report"
printf '\nGuard scan clean.\n'
