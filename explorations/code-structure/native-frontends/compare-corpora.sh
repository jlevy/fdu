#!/usr/bin/env bash
# Compare built native probes with independent references on the pinned whole-file inputs.
set -euo pipefail

if [[ $# != 6 ]]; then
    echo "Usage: PYTHON312=python3.12 $0 SCRATCH REPORTS BIN_DIR REFERENCE_NODE_MODULES METABROWSER_REPO TBD_REPO" >&2
    exit 2
fi
scratch=$1
reports=$2
binaries=$3
references=$4
metabrowser_repo=$5
tbd_repo=$6
python312=$(command -v "$PYTHON312")
fdu_repo=$(git rev-parse --show-toplevel)
cd "$fdu_repo"

fdu_commit=f400fc843e329301ba5c3e252a4afa2762ec5427
metabrowser_commit=0047ed0abd7037421d2295b3165a7b24de5b912f
tbd_commit=0006467fa4533d20aed5640b4cb396cb7d7ff204
js_inventory=8f17fc6ca1b6897258b773af1e62f93307732e3f84f9d7500a6b7f8bd3aa4f41
ts_inventory=4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6
fdu_python_inventory=4a5006cc3e6ed59936f04be194ef584a4b0d4b7b7af505fac823d2ffae60dbfd
metabrowser_python_inventory=ea01a80938b0252ed944bff9e458e6197e880cb2c8413c99ac176ae96b269b03

work=$(mktemp -d "$scratch/fdu-native-corpora.XXXXXX")
mkdir -p "$reports" "$work/javascript" "$work/typescript"
git -C "$metabrowser_repo" archive "$metabrowser_commit" src/metabrowser tests/dom \
    | tar -xf - -C "$work/javascript"
git -C "$tbd_repo" archive "$tbd_commit" packages/tbd | tar -xf - -C "$work/typescript"

status=0
scripts=explorations/code-structure
compare_javascript() {
    local language=$1 source_inventory=$2
    local root="$work/$language" oxc="$references/oxc-parser"
    local imports="$reports/$language-import-oracle.json"
    node "$scripts/collect_js_ts_import_oracle.mjs" "$oxc" "$root" "$language" "$imports" || return
    node "$scripts/compare_js_ts_corpus.mjs" "$oxc" "$binaries/javascript-probe" "$root" \
        "$language" "$reports/$language.json" --native-probe --require-exact --authored-entities \
        --typescript-oracle "$references/typescript" --imports-oracle "$imports" \
        --source-manifest-sha256 "$source_inventory"
}

compare_python() {
    local projection=$1 name=$2 repo=$3 commit=$4 source_inventory=$5
    shift 5
    "$python312" -I -B "$scripts/compare_python_native_candidate.py" \
        --candidate "$binaries/python-probe" --projection "$projection" --repo "$repo" \
        --commit "$commit" --source-manifest-sha256 "$source_inventory" \
        --output "$reports/python-$name-$projection.json" "$@"
}

compare_javascript javascript "$js_inventory" || status=$?
compare_javascript typescript "$ts_inventory" || status=$?
for projection in declarations imports attributes; do
    compare_python "$projection" fdu "$fdu_repo" "$fdu_commit" "$fdu_python_inventory" \
        crates/fdu-py/python/fdu explorations tests scripts || status=$?
    compare_python "$projection" metabrowser "$metabrowser_repo" "$metabrowser_commit" \
        "$metabrowser_python_inventory" src/metabrowser || status=$?
done
exit "$status"
