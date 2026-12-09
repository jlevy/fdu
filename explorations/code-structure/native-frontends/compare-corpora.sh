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
verified_test=${FDU_VERIFIED_SOURCE_TEST:-}
qualification=${FDU_VERIFIED_QUALIFICATION_DIR:-}
benchmark_rounds=${FDU_NATIVE_BENCHMARK_ROUNDS:-}
if [[ -n "$benchmark_rounds" && ! "$benchmark_rounds" =~ ^[1-9][0-9]*$ ]]; then
    echo "FDU_NATIVE_BENCHMARK_ROUNDS must be positive" >&2
    exit 2
fi
if [[ -n "$verified_test" || -n "$qualification" ]]; then
    if [[ "$verified_test" != /* || ! -x "$verified_test" || "$qualification" != /* || ! -d "$qualification" ]]; then
        echo "Verified replay requires absolute FDU_VERIFIED_SOURCE_TEST and FDU_VERIFIED_QUALIFICATION_DIR paths" >&2
        exit 2
    fi
fi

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
capture_sources() {
    local root=$1 language=$2 cohort=$3
    FDU_VERIFIED_SOURCE_ROOT="$root" FDU_VERIFIED_SOURCE_LANGUAGE="$language" \
        FDU_VERIFIED_SOURCE_OUTPUT="$work/$cohort.jsonl" \
        "$verified_test" --ignored --exact \
        content::content_analysis::source_capture_tests::verified_source_replay::verified_source_corpus || return
    "$python312" -I -B "$scripts/stage_verified_source_corpus.py" \
        --capture "$work/$cohort.jsonl" --qualification "$qualification/$cohort.json" \
        --reader "$verified_test" --report "$reports/$cohort-source-handoff.json" \
        --output-dir "$work/verified-$cohort"
}

compare_javascript() {
    local language=$1 source_inventory=$2
    local root="$work/$language" oxc="$references/oxc-parser"
    local imports="$reports/$language-import-oracle.json"
    if [[ -n "$verified_test" ]]; then
        capture_sources "$root" "$language" "$language" || return
        root="$work/verified-$language"
    fi
    node "$scripts/collect_js_ts_import_oracle.mjs" "$oxc" "$root" "$language" "$imports" || return
    node "$scripts/compare_js_ts_corpus.mjs" "$oxc" "$binaries/javascript-probe" "$root" \
        "$language" "$reports/$language.json" --native-probe --require-exact --authored-entities --class-members \
        --typescript-oracle "$references/typescript" --imports-oracle "$imports" \
        --source-manifest-sha256 "$source_inventory" || return
    if [[ "$language" == javascript ]]; then
        TYPESCRIPT_DIR="$references/typescript" OXC_DIR="$oxc" \
            JAVASCRIPT_PROBE="$binaries/javascript-probe" \
            node --test "$scripts/test_javascript_module_arrows.mjs" || return
        node "$scripts/compare_javascript_module_arrows.mjs" \
            "$references/typescript" "$oxc" "$binaries/javascript-probe" metabrowser "$root" \
            "$reports/javascript-module-arrows.json" || return
        TYPESCRIPT_DIR="$references/typescript" OXC_DIR="$oxc" \
            JAVASCRIPT_PROBE="$binaries/javascript-probe" \
            node --test "$scripts/test_javascript_class_expressions.mjs" || return
        node "$scripts/compare_javascript_class_expressions.mjs" \
            "$references/typescript" "$oxc" "$binaries/javascript-probe" metabrowser "$root" \
            "$reports/javascript-class-expressions.json" || return
        TYPESCRIPT_DIR="$references/typescript" OXC_DIR="$oxc" \
            JAVASCRIPT_PROBE="$binaries/javascript-probe" FDU_REQUIRE_NATIVE_CLASS_EXPRESSION_MEMBERS=1 \
            node --test "$scripts/test_javascript_class_expression_members.mjs" || return
        node "$scripts/compare_javascript_class_expression_members.mjs" \
            "$references/typescript" "$oxc" "$binaries/javascript-probe" metabrowser "$root" \
            "$reports/javascript-class-expression-members.json" || return
        TYPESCRIPT_DIR="$references/typescript" OXC_DIR="$oxc" \
            JAVASCRIPT_PROBE="$binaries/javascript-probe" FDU_REQUIRE_NATIVE_CLASS_EXPRESSION_ASYNC=1 \
            node --test "$scripts/test_javascript_class_expression_async.mjs" || return
        node "$scripts/compare_javascript_class_expression_members.mjs" --async \
            "$references/typescript" "$oxc" "$binaries/javascript-probe" metabrowser "$root" \
            "$reports/javascript-class-expression-async.json" || return
        TYPESCRIPT_DIR="$references/typescript" OXC_DIR="$oxc" \
            JAVASCRIPT_PROBE="$binaries/javascript-probe" \
            node --test "$scripts/test_javascript_function_expressions.mjs" || return
        node "$scripts/compare_javascript_function_expressions.mjs" \
            "$references/typescript" "$oxc" "$binaries/javascript-probe" metabrowser "$root" \
            "$reports/javascript-function-expressions.json" || return
    fi
    if [[ "$language" == typescript && -z "$verified_test" ]]; then
        TYPESCRIPT_DIR="$references/typescript" OXC_DIR="$oxc" \
            JAVASCRIPT_PROBE="$binaries/javascript-probe" FDU_REQUIRE_NATIVE_TYPESCRIPT_CLASS_EXPRESSIONS=1 \
            node --test "$scripts/test_typescript_class_expression_members.mjs" || return
        node "$scripts/compare_typescript_class_expression_members.mjs" \
            "$references/typescript" "$oxc" "$binaries/javascript-probe" tbd "$root" \
            "$reports/tbd-typescript-class-expression-members.json" || return
        TYPESCRIPT_DIR="$references/typescript" OXC_DIR="$oxc" \
            JAVASCRIPT_PROBE="$binaries/javascript-probe" \
            node --test "$scripts/test_typescript_class_expression_tsx.mjs" \
                "$scripts/test_typescript_empty_declaration_parameters.mjs" \
                "$scripts/test_typescript_tsx_generic_arrow_admission.mjs" \
                "$scripts/test_typescript_contextual_computed_keys.mjs" || return
        node "$scripts/compare_typescript_class_expression_admission.mjs" \
            "$references/typescript" "$oxc" "$binaries/javascript-probe" tbd "$root" \
            "$reports/tbd-class-expression-compiler-admission.json" || return
        node "$scripts/test_typescript_class_expression_compiler_audit.mjs" \
            "$reports/tbd-class-expression-compiler-admission.json" || return
        node "$scripts/compare_typescript_compiler_profile_corpus.mjs" \
            "$references/typescript" "$binaries/javascript-probe" "$root" "$source_inventory" \
            "$reports/tbd-typescript-compiler-profile-corpus.json" || return
        local interface_members="$reports/tbd-typescript-interface-members.json"
        node "$scripts/compare_typescript_interface_members.mjs" "$references/typescript" "$oxc" \
            "$root" "$source_inventory" "$interface_members" \
            --native-probe "$binaries/javascript-probe" || return
        jq -e '.candidate.mode == "native" and (.summary == {
            files:391,exactFiles:391,filesWithMembers:143,members:2005,disagreements:0,
            byKind:{property:1943,method:60,call:0,construct:0,index:2}})' "$interface_members" || return
        local enum_members="$reports/tbd-typescript-enum-members.json"
        node "$scripts/compare_typescript_enum_members.mjs" "$references/typescript" "$oxc" \
            "$root" "$source_inventory" "$enum_members" \
            --native-probe "$binaries/javascript-probe" || return
        jq -e '.candidate.mode == "native" and (.summary == {
            files:391,exactFiles:391,filesWithMembers:0,members:0,withInitializers:0,disagreements:0,
            byKeyKind:{identifier:0,string:0,computed_string:0,computed_template:0}})' "$enum_members" || return
        local targets="$reports/typescript-relative-targets.json"
        node "$scripts/compare_typescript_relative_targets.mjs" "$references/typescript" "$root" \
            "$source_inventory" "$imports" "$targets" || return
        jq -e '.summary | .files == 391 and .written == 2550 and .resolved == 1486 and .disagreements == 0' \
            "$targets" || return
        local heritage="$reports/tbd-typescript-heritage.json"
        node "$scripts/compare_typescript_heritage.mjs" "$references/typescript" "$oxc" \
            "$root" "$source_inventory" "$heritage" || return
        jq -e '.summary | .files == 391 and .exactFiles == 391 and .disagreements == 0 and
            .references == 120 and .withTypeArguments == 3 and .typeArguments == 6 and
            .byKind == {class_extends:106,class_implements:2,interface_extends:12} and
            .byShape == {identifier:120,qualified_name:0,expression:0} and
            .excluded == {classExpression:0,anonymousClass:0}' "$heritage" || return
        local aliases="$reports/tbd-typescript-alias-references.json"
        node "$scripts/compare_typescript_alias_references.mjs" "$references/typescript" "$oxc" \
            "$root" "$source_inventory" "$aliases" || return
        jq -e '.expectation == "positive_references" and (.summary | .files == 391 and .exactFiles == 391 and
            .disagreements == 0 and .filesWithReferences == 28 and .aliases == 143 and .references == 81 and
            .qualified == 39 and .withArguments == 53 and .argumentItems == 62 and
            .excluded == {typeQuery:53,importType:0,typeofImportType:0})' "$aliases" || return
        local alias_bindings="$reports/tbd-typescript-alias-bindings.json"
        node "$scripts/collect_typescript_alias_binding_oracle.mjs" "$references/typescript" \
            "$root" "$source_inventory" "$aliases" "$alias_bindings" || return
        jq -e '.expectation == "positive_references" and (.summary == {
            files:391,observedFiles:391,aliases:143,references:81,qualified:39,segments:120,
            bindings:{in_file_declaration:14,alias_type_parameter:4,source_import_binding:9,unavailable:54},
            segmentBindings:{in_file_declaration:14,alias_type_parameter:4,source_import_binding:48,unavailable:54},
            unavailableReasons:{no_authored_symbol:15,qualified_import_target_out_of_scope:39}
        })' "$alias_bindings" || return
        local alias_parameters="$reports/tbd-typescript-alias-parameters.json"
        node "$scripts/compare_typescript_alias_parameters.mjs" "$oxc" "$root" \
            "$source_inventory" "$alias_bindings" "$alias_parameters" || return
        jq -e '.expectation == "positive_references" and (.summary == {
            files:391,exactFiles:391,references:81,roots:81,aliasParameters:4,
            otherBindings:77,disagreements:0,
            otherRootOutcomes:{unavailable:15,source_import_binding:48,in_file_declaration:14}
        })' "$alias_parameters" || return
        local direct_types="$reports/tbd-typescript-direct-type-targets.json"
        node "$scripts/compare_typescript_direct_type_targets.mjs" "$references/typescript" "$oxc" \
            "$root" "$source_inventory" "$alias_bindings" "$direct_types" || return
        jq -e '.expectation == "positive_references" and (.summary == {
            files:391,exactFiles:391,references:81,linked:14,excluded:67,disagreements:0,
            byTargetKind:{interface:9,type_alias:5},
            exclusions:{no_direct_type_declaration:12,source_import:8,qualified_reference:39,type_local_scope:8}
        })' "$direct_types" || return
        local imported_types="$reports/tbd-typescript-imported-type-targets.json"
        node "$scripts/compare_typescript_imported_type_targets.mjs" "$references/typescript" "$oxc" \
            "$root" "$source_inventory" "$alias_bindings" "$imported_types" || return
        jq -e '.expectation == "positive_references" and (.summary == {
            files:391,exactFiles:391,references:81,sourceImports:8,linked:5,excluded:76,disagreements:0,
            byTargetKind:{interface:3,type_alias:2},
            exclusions:{no_direct_type_declaration:12,same_file_declaration:14,qualified_reference:39,type_local_scope:8,nonrelative:3}
        })' "$imported_types"
    elif [[ "$language" == javascript && -z "$verified_test" ]]; then
        local targets="$reports/javascript-esm-relative-targets.json"
        node --experimental-import-meta-resolve "$scripts/compare_javascript_esm_relative_targets.mjs" \
            "$references/typescript" "$root" "$source_inventory" "$imports" "$targets" || return
        jq -e '.summary | .files == 538 and .written == 1282 and .compared == 1139 and
            .outcomes.resolved == 1139 and .disagreements == 0' "$targets" || return
        local links="$reports/javascript-esm-declaration-targets.json"
        node --experimental-vm-modules --experimental-import-meta-resolve \
            "$scripts/compare_javascript_esm_declaration_targets.mjs" "$references/typescript" "$oxc" \
            "$root" "$source_inventory" "$imports" "$targets" "$links" || return
        jq -e '.summary == {
            files:538, exactFiles:538, disagreements:0, syntax:{accepted:538},
            moduleOccurrences:{static_import:1202, dynamic_import:76, export_from:4},
            bindings:{named:1626, no_bindings:461, default:109},
            reexportStatements:{named_reexport:4},
            outcomes:{linked:1594, imported_reexport:1, import_without_bindings:461, path_excluded:140},
            linkedKinds:{named:1594}, linkedDeclarationKinds:{function:557, variable:1037},
            pathExclusions:{absolute_or_url:140}
        }' "$links"
    fi
}

compare_python() {
    local projection=$1 name=$2 repo=$3 commit=$4 source_inventory=$5
    shift 5
    local -a arguments=(
        --candidate "$binaries/python-probe" --projection "$projection" --repo "$repo"
        --commit "$commit" --source-manifest-sha256 "$source_inventory"
        --output "$reports/python-$name-$projection.json"
    )
    if [[ -n "$verified_test" ]]; then
        arguments+=(--verified-source-dir "$work/verified-python-$name-declarations")
    fi
    "$python312" -I -B "$scripts/compare_python_native_candidate.py" \
        "${arguments[@]}" "$@"
}

prepare_python_capture() {
    local name=$1 repo=$2 commit=$3
    shift 3
    local root="$work/python-$name"
    mkdir "$root"
    git -C "$repo" archive "$commit" "$@" | tar -xf - -C "$root"
    capture_sources "$root" python "python-$name-declarations"
}

compare_javascript javascript "$js_inventory" || status=$?
compare_javascript typescript "$ts_inventory" || status=$?
"$python312" -I -B "$scripts/test_python_native_signatures.py" "$binaries/python-probe" || status=$?
"$python312" -I -B "$scripts/test_python_written_type_aliases.py" "$binaries/python-probe" || status=$?
if [[ -n "$verified_test" ]]; then
    prepare_python_capture fdu "$fdu_repo" "$fdu_commit" \
        crates/fdu-py/python/fdu explorations tests scripts
    prepare_python_capture metabrowser "$metabrowser_repo" "$metabrowser_commit" src/metabrowser
fi
for projection in declarations imports attributes members signatures type-aliases; do
    compare_python "$projection" fdu "$fdu_repo" "$fdu_commit" "$fdu_python_inventory" \
        crates/fdu-py/python/fdu explorations tests scripts || status=$?
    compare_python "$projection" metabrowser "$metabrowser_repo" "$metabrowser_commit" \
        "$metabrowser_python_inventory" src/metabrowser || status=$?
done
jq -e '.summary == {files:181,exact_files:181,native_records:8,exact_records:8,
    files_with_aliases:2,zero_alias_files:179,owned_aliases:0}' \
    "$reports/python-fdu-type-aliases.json" || status=$?
jq -e '.summary == {files:269,exact_files:269,native_records:182,exact_records:182,
    files_with_aliases:71,zero_alias_files:198,owned_aliases:0}' \
    "$reports/python-metabrowser-type-aliases.json" || status=$?

if [[ -n "$benchmark_rounds" && "$status" == 0 && -z "$verified_test" ]]; then
    tools="$scripts/native-frontends"
    benchmark_json() {
        local destination=$1
        shift
        "$@" > "$destination.partial" && mv -- "$destination.partial" "$destination"
    }
    for language in javascript typescript; do
        source="$work/$language"
        receipt="$reports/$language.json"
        benchmark_json "$reports/$language-parser-smoke.json" \
            "$python312" -I -B "$tools/benchmark-corpus.py" \
            --source "$source" --qualification "$receipt" \
            --probe "$binaries/javascript-probe" --rounds "$benchmark_rounds"
        if [[ "${FDU_SWC_PARSER_BENCHMARK:-}" == 1 ]]; then
            benchmark_json "$reports/$language-swc-parser-pair-smoke.json" \
                "$python312" -I -B "$tools/benchmark-corpus.py" --parser-pair \
                --source "$source" --qualification "$receipt" \
                --probe "$binaries/javascript-probe" --rounds "$benchmark_rounds"
        fi
        benchmark_json "$reports/$language-entity-adapter-smoke.json" \
            node "$tools/benchmark-js-ts-entity-adapters.mjs" --language "$language" \
            --source "$source" --qualification "$receipt" \
            --probe "$binaries/javascript-probe" \
            --probe-sha256 "$(jq -er '.candidate.executableSha256' "$receipt")" \
            --typescript "$references/typescript" --rounds "$benchmark_rounds"
    done
    benchmark_json "$reports/python-fdu-declaration-adapter-smoke.json" \
        "$python312" -I -B "$tools/benchmark-python-declarations.py" \
        --repo "$fdu_repo" --qualification "$reports/python-fdu-declarations.json" \
        --candidate "$binaries/python-probe" --rounds "$benchmark_rounds"
    benchmark_json "$reports/python-metabrowser-declaration-adapter-smoke.json" \
        "$python312" -I -B "$tools/benchmark-python-declarations.py" \
        --repo "$metabrowser_repo" --qualification "$reports/python-metabrowser-declarations.json" \
        --candidate "$binaries/python-probe" --rounds "$benchmark_rounds"
fi

if [[ "${FDU_SWC_ORIGINAL_ENTITIES:-}" == 1 && "$status" == 0 && -z "$verified_test" ]]; then
    entity_corpus() {
        local language=$1 inventory=$2 files=$3 entities=$4 zero_files=$5
        local receipt="$reports/$language-swc-entity-parity.json"
        node "$scripts/native-frontends/entity-corpus.mjs" "$references/typescript" \
            "$binaries/javascript-probe" "$work/$language" "$reports/$language.json" \
            "$inventory" "$receipt" || return
        jq -e --argjson files "$files" --argjson entities "$entities" --argjson zero "$zero_files" '
            .summary | .files == $files and .exactFiles == $files and .entities == $entities and
            .disagreements == 0 and .zeroEntityFiles == $zero
        ' "$receipt"
    }
    entity_corpus javascript "$js_inventory" 538 14916 83 || status=$?
    entity_corpus typescript "$ts_inventory" 391 2260 84 || status=$?
    if [[ "$status" == 0 && -n "$benchmark_rounds" && "${FDU_SWC_ENTITY_PAIR_SMOKE:-}" == 1 ]]; then
        for language in javascript typescript; do
            benchmark_json "$reports/$language-swc-entity-pair-smoke.json" \
                "$python312" -I -B "$scripts/native-frontends/benchmark-corpus.py" \
                --source "$work/$language" --qualification "$reports/$language.json" \
                --entity-pair-qualification "$reports/$language-swc-entity-parity.json" \
                --probe "$binaries/javascript-probe" --rounds "$benchmark_rounds"
        done
    fi
fi

if [[ "${FDU_SWC_COMPILER_PROFILE_ENTITIES:-}" == 1 && -z "$verified_test" ]]; then
    node "$scripts/native-frontends/compiler-profile-entities.mjs" originals \
        "$references/typescript" "$binaries/javascript-probe" \
        "$reports/tbd-typescript-swc-compiler-profile-entities.json" \
        "$work/typescript" "$ts_inventory" || status=$?
fi

exit "$status"
