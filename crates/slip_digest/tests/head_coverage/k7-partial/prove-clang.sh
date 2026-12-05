#!/usr/bin/env bash
# Prove each fixture inside its own namespace, with its own proof declarations
# and macro state. The manifest is independent of the emitted cohort source.
set -euo pipefail
export LC_ALL=C
cd "$1"
expected_count=$2

check_diagnostics() {
    local mode=$1
    awk -v mode="$mode" '
        function fail(message) {
            print mode ": " message > "/dev/stderr"
            failed = 1
        }
        NR == FNR {
            if ($0 in expected) fail("duplicate fixture " $0)
            expected[$0] = 1
            next
        }
        {
            if (!match($0, /:[0-9]+:[0-9]+: (fatal error|error|warning|note|remark): /)) {
                if ($0 ~ /^(clang[^:]*: )?(fatal error|error): /) fail($0)
                next
            }
            file = substr($0, 1, RSTART - 1)
            sub(/^\.\//, "", file)
            name = substr(file, 1, index(file, "/") - 1)
            if (!(name in expected)) {
                fail("diagnostic outside the fixture inventory: " $0)
                next
            }
            diagnosis = substr($0, RSTART)
            if (file == name "/entered" && diagnosis ~ /warning: k7-proof-entered$/) {
                entered[name]++
            } else if (diagnosis ~ /: (fatal error|error): /) {
                if (mode != "PROOF+B" || diagnosis ~ /: fatal error: /) fail($0)
                if (file == name "/proof.h" &&
                    diagnosis ~ /error: static assertion failed.*binds Base::X$/) {
                    proved[name]++
                }
            }
        }
        END {
            for (name in expected) {
                if (entered[name] != 1) fail("expected one entry marker for " name)
                if (mode == "PROOF+B" && proved[name] != 1) {
                    fail("expected one binding error for " name ", found " (proved[name] + 0))
                }
            }
            exit failed
        }
    ' cohort.txt diagnostics.log
}

check_macros() {
    local mode=$1
    shift
    local baseline="macros-${mode}.baseline"
    if (( first_cohort )); then
        clang++-19 -std=c++20 -E -dM -x c++ "$@" /dev/null >"$baseline"
    fi
    if ! clang++-19 -std=c++20 -E -dM -x c++ "$@" cohort.cpp >macros.log 2>macro-diagnostics.log; then
        printf '%s: clang++-19 macro dump failed\n' "$mode" >&2
        cat macro-diagnostics.log >&2
        return 1
    fi
    awk -v mode="$mode" '
        function fail(kind, definition) {
            print mode ": " kind " macro: " definition > "/dev/stderr"
            failed = 1
        }
        FILENAME == ARGV[1] { expected[$0] = 1; next }
        $0 in expected { delete expected[$0]; next }
        { fail("unexpected", $0) }
        END {
            for (definition in expected) fail("missing", definition)
            exit failed
        }
    ' "$baseline" macros.log
}

check_fixture_macros() {
    local mode=$1
    shift
    if ! clang++-19 -std=c++20 -E -dD -x c++ "$@" cohort.cpp >macro-regions.log 2>macro-diagnostics.log; then
        printf '%s: clang++-19 macro region dump failed\n' "$mode" >&2
        cat macro-diagnostics.log >&2
        return 1
    fi
    awk -v mode="$mode" -v isolated="${fixture_macros[*]}" '
        function fail(message) {
            print mode ": " message > "/dev/stderr"
            failed = 1
        }
        BEGIN {
            n = split(isolated, names, " ")
            for (i = 1; i <= n; i++) protected[names[i]] = 1
        }
        FILENAME == ARGV[1] { expected[$0] = 1; next }
        /^# 1 "[A-Za-z0-9_-]+\/macro-region"$/ {
            split($3, path, "/")
            name = substr(path[1], 2)
            if (active != "" || !(name in expected) || ++entered[name] != 1)
                fail("unexpected macro region for " name)
            active = name
        }
        /^# 1 "[A-Za-z0-9_-]+\/entered"$/ {
            split($3, path, "/")
            name = substr(path[1], 2)
            if (active != name || ++left[name] != 1)
                fail("unexpected end of macro region for " name)
            for (macro in defined) {
                fail(name ": unexpected macro: " defined[macro])
                delete defined[macro]
            }
            active = ""
        }
        active != "" && $1 == "#define" {
            macro = $2
            sub(/\(.*/, "", macro)
            if (!(macro in protected)) defined[macro] = $0
        }
        active != "" && $1 == "#undef" { delete defined[$2] }
        END {
            for (name in expected)
                if (entered[name] != 1 || left[name] != 1)
                    fail("expected one complete macro region for " name)
            exit failed
        }
    ' cohort.txt macro-regions.log
}

compile_mode() {
    local mode=$1 wanted=$2 status=0
    shift 2
    check_fixture_macros "$mode" "$@"
    # A short template backtrace avoids Clang 19 crashing while rendering
    # the variable-template binding failures. It leaves the error intact.
    clang++-19 -std=c++20 -fsyntax-only -ferror-limit=0 -ftemplate-backtrace-limit=1 \
        -fno-caret-diagnostics \
        -fno-color-diagnostics -fno-diagnostics-show-option -Werror=macro-redefined \
        "$@" cohort.cpp >diagnostics.log 2>&1 || status=$?
    if (( status != wanted )); then
        printf '%s: clang++-19 exit %s, expected %s\n' "$mode" "$status" "$wanted" >&2
        cat diagnostics.log >&2
        exit 1
    fi
    check_diagnostics "$mode"
    check_macros "$mode" "$@"
}

# All macros defined by the fixture sources, including the included header.
# The command-line B and PROOF definitions are shared by the entire cohort.
fixture_macros=(CALL F MX MX2 MX3 MXH OPEN PARM PARTIAL PASTE Q TN TX TX_OF WRAP WT XN)

write_case() {
    local name=$1 index=$2 macro
    printf 'namespace k7_case_%s {\n' "$index"
    for macro in "${fixture_macros[@]}"; do
        printf '#undef %s\n' "$macro"
    done
    # Clang's entry and exit markers bracket the includes and their nested
    # headers, so a later fixture cannot discharge this region's defines.
    printf '#line 1 "%s/macro-region"\n#include "%s/proof.h"\n#include "%s/main.cpp"\n' "$name" "$name" "$name"
    for macro in "${fixture_macros[@]}"; do
        printf '#undef %s\n' "$macro"
    done
    printf '}\n#line 1 "%s/entered"\n#pragma message("k7-proof-entered")\n' "$name"
}

# Build each macro baseline once with the same command-line definitions as
# its proof mode. Compare Clang's final macro state after every cohort.
first_cohort=1
run_cohort() {
    local name index=0
    printf '%s\n' "$@" >cohort.txt
    {
        # Clang's macro dumps omit the stack. Ban its two pragma identifiers
        # in fixture inputs, including when Clang expands the _Pragma operator.
        printf '#pragma GCC poison push_macro pop_macro\n'
        for name in "$@"; do
            write_case "$name" "$index"
            index=$((index + 1))
        done
    } >cohort.cpp
    compile_mode A 0
    compile_mode B 0 -DB
    compile_mode PROOF 0 -DPROOF
    compile_mode PROOF+B 1 -DPROOF -DB
    first_cohort=0
}

fixture_names=()
while IFS= read -r name; do
    case "$name" in
        ''|*[!A-Za-z0-9_-]*) printf 'invalid proof fixture name %s\n' "$name" >&2; exit 1 ;;
    esac
    fixture_names+=("$name")
done <cases.txt
shopt -s nullglob
sources=(*/main.cpp)
if (( ${#fixture_names[@]} != expected_count || ${#sources[@]} != expected_count )); then
    printf 'expected %s proof inputs, found %s registered and %s on disk\n' \
        "$expected_count" "${#fixture_names[@]}" "${#sources[@]}" >&2
    exit 1
fi

if ! cmp -s <(sort cases.txt) <(printf '%s\n' "${sources[@]%/main.cpp}" | sort); then
    printf 'registered proof fixtures differ from the on-disk inputs\n' >&2
    exit 1
fi

# Bound Clang's diagnostic recovery work per translation unit.
cohort_size=64
cohort=()
for name in "${fixture_names[@]}"; do
    if [[ "$name" == ours_class_qualifier_mx ]]; then
        # Clang's typo correction suggests a sibling's W::v after the
        # binding error when this case shares a translation unit.
        run_cohort "$name"
        continue
    fi
    cohort+=("$name")
    if (( ${#cohort[@]} == cohort_size )); then
        run_cohort "${cohort[@]}"
        cohort=()
    fi
done
if (( ${#cohort[@]} )); then
    run_cohort "${cohort[@]}"
fi
printf 'clang++-19 proved %s changed bindings\n' "$expected_count"
