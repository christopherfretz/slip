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
        $0 == "cohort.cpp:1:41: warning: poisoning existing macro" { next }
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
                if (mode != "PROOF+B" || diagnosis ~ /: fatal error: / ||
                    file == name "/macro-boundary") fail($0)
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

# The dump supplies candidate names only. Clang tests their actual state at
# each fixture boundary, even if the dump also contains directive-like text.
collect_macro_guards() {
    local mode=$1 name
    shift
    : >macro-candidates.txt
    awk -v isolated="${fixture_macros[*]} push_macro pop_macro" '
        BEGIN {
            n = split(isolated, names, " ")
            for (i = 1; i <= n; i++) excluded[names[i]] = 1
        }
        $1 == "#define" {
            name = $2
            sub(/\(.*/, "", name)
            # Clang prints normalized names, including UTF-8 and dollar signs.
            # Reject tokens containing directive punctuation before emitting
            # them. In C++, the alternative operator tokens cannot be names.
            if (name !~ /^[_A-Za-z$\200-\377][_A-Za-z0-9$\200-\377]*$/ ||
                name ~ /^(and|and_eq|bitand|bitor|compl|not|not_eq|or|or_eq|xor|xor_eq)$/) next
            if (FILENAME == ARGV[1]) {
                baseline[name] = $0
            } else if (FILENAME == ARGV[2]) {
                preamble[name]++
            } else if (name in baseline) {
                # The empty Clang dump accounts for predefined occurrences.
                # A subsequent spelling adds the original definition as a guard.
                if (++seen[name] > preamble[name] && !(name in guarded)) {
                    printf "#ifndef %s\n#error k7-proof-macro-leak %s\n#endif\n%s\n", name, name, baseline[name]
                    guarded[name] = 1
                }
            } else if (!(name in excluded) && !(name in guarded)) {
                print name > "macro-candidates.txt"
                guarded[name] = 1
            }
        }
    ' "macros-${mode}.baseline" "macro-preamble-${mode}.log" macro-definitions.log || return 1
    if [[ ! -s macro-candidates.txt ]]; then
        return 0
    fi
    # Clang's special built-ins, such as __LINE__, are defined even though
    # the -dM baseline omits them. Query the remaining names in an empty TU.
    while IFS= read -r name; do
        # Have Clang validate undefined candidates as macro names too.
        printf '#ifndef %s\n#define %s\n"%s"\n#undef %s\n#endif\n' "$name" "$name" "$name" "$name"
    done <macro-candidates.txt >macro-baseline.cpp
    if ! clang++-19 -std=c++20 -E -P -x c++ "$@" macro-baseline.cpp >macro-baseline.log 2>macro-diagnostics.log; then
        printf '%s: clang++-19 macro baseline probe failed\n' "$mode" >&2
        cat macro-diagnostics.log >&2
        return 1
    fi
    awk -F '"' '
        FILENAME == ARGV[1] {
            if ($0 ~ /^"[^"]+"$/) absent[$2] = 1
            next
        }
        {
            directive = ($0 in absent) ? "ifdef" : "ifndef"
            printf "#%s %s\n#error k7-proof-macro-leak %s\n#endif\n", directive, $0, $0
        }
    ' macro-baseline.log macro-candidates.txt
}

compile_mode() {
    local mode=$1 wanted=$2 status=0 dump_status=0
    shift 2
    clang++-19 -std=c++20 -E -dD -ferror-limit=0 -Werror=builtin-macro-redefined \
        -x c++ "$@" cohort.cpp >macro-definitions.log 2>macro-diagnostics.log || dump_status=$?
    if (( dump_status != 0 )); then
        printf '%s: clang++-19 macro definition dump failed\n' "$mode" >&2
        cat macro-diagnostics.log >&2
        # A built-in redefinition may leave a recovered dump that supplies
        # names for the other fixtures' guards. This mode still fails.
        if [[ ! -s macro-definitions.log || $(<macro-diagnostics.log) != *-Wbuiltin-macro-redefined* ]]; then
            return 1
        fi
    fi
    if (( first_cohort )); then
        clang++-19 -std=c++20 -E -dM -x c++ "$@" /dev/null >"macros-${mode}.baseline"
        clang++-19 -std=c++20 -E -dD -x c++ "$@" /dev/null >"macro-preamble-${mode}.log"
    fi
    collect_macro_guards "$mode" "$@" >macro-guards.txt
    if [[ -s macro-guards.txt ]]; then
        mv cohort.cpp cohort-unguarded.cpp
        write_cohort "$(<macro-guards.txt)" >cohort.cpp
    fi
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
    if (( dump_status != 0 )); then
        return 1
    fi
    check_macros "$mode" "$@"
    if [[ -s macro-guards.txt ]]; then
        mv cohort-unguarded.cpp cohort.cpp
    fi
}

# Fixture macros whose boundary state the harness resets explicitly.
# The command-line B and PROOF definitions are shared by the entire cohort.
fixture_macros=(CALL F MX MX2 MX3 MXH OPEN PARM PARTIAL PASTE Q TN TX TX_OF WRAP WT XN)

write_case() {
    local name=$1 index=$2 guards=$3
    printf 'namespace k7_case_%s {\n' "$index"
    printf '#undef %s\n' "${fixture_macros[@]}"
    printf '#include "%s/proof.h"\n#include "%s/main.cpp"\n' "$name" "$name"
    printf '#undef %s\n' "${fixture_macros[@]}"
    if [[ -n "$guards" ]]; then
        printf '#line 1 "%s/macro-boundary"\n%s\n' "$name" "$guards"
    fi
    printf '}\n#line 1 "%s/entered"\n#pragma message("k7-proof-entered")\n' "$name"
}

write_cohort() {
    local guards=$1 name index=0
    # Clang's macro dumps omit the stack. Ban its two pragma identifiers
    # in fixture inputs, including when Clang expands the _Pragma operator.
    printf '#pragma GCC poison push_macro pop_macro __COUNTER__ import diagnostic\n'
    while IFS= read -r name; do
        write_case "$name" "$index" "$guards"
        index=$((index + 1))
    done <cohort.txt
}

# Build each macro baseline once with the same command-line definitions as
# its proof mode. Compare Clang's final macro state after every cohort.
first_cohort=1
run_cohort() {
    printf '%s\n' "$@" >cohort.txt
    write_cohort '' >cohort.cpp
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
