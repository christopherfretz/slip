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

compile_mode() {
    local mode=$1 wanted=$2 status=0
    shift 2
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
}

# All macros defined by the fixture sources, including the included header.
# The command-line B and PROOF definitions are shared by the entire cohort.
fixture_macros=(CALL F MX MX2 MX3 MXH OPEN PARM PARTIAL PASTE Q TN TX TX_OF WRAP WT XN)

write_case() {
    local name=$1 index=$2 macro
    printf 'namespace k7_case_%s {\n' "$index"
    for macro in "${fixture_macros[@]}"; do
        printf '#pragma push_macro("%s")\n#undef %s\n' "$macro" "$macro"
    done
    printf '#include "%s/proof.h"\n#include "%s/main.cpp"\n' "$name" "$name"
    for macro in "${fixture_macros[@]}"; do
        printf '#pragma pop_macro("%s")\n' "$macro"
    done
    printf '}\n#line 1 "%s/entered"\n#pragma message("k7-proof-entered")\n' "$name"
}

run_cohort() {
    local name index=0
    printf '%s\n' "$@" >cohort.txt
    {
        for name in "$@"; do
            write_case "$name" "$index"
            index=$((index + 1))
        done
    } >cohort.cpp
    compile_mode A 0
    compile_mode B 0 -DB
    compile_mode PROOF 0 -DPROOF
    compile_mode PROOF+B 1 -DPROOF -DB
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
