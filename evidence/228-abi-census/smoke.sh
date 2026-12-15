#!/usr/bin/env bash
# The caller supplies the probe build and an unused absolute scratch path.
# The provider is intentionally outside the observed plan.
set -euo pipefail
slip=$1
out=$2
mkdir "$out"
cd "$out"
mkdir pre post abi
cat >pre/api.h <<'CXX'
namespace legacy {
enum T { v };
T f(T x);
}
CXX
cat >post/api.h <<'CXX'
namespace acme { enum T { v }; }
namespace legacy { ::acme::T f(::acme::T x); }
CXX
printf '#include "api.h"\nint main() { return legacy::f(legacy::v); }\n' >pre/client.cpp
printf '#include "api.h"\nint main() { return legacy::f(acme::v); }\n' >post/client.cpp
printf '#include "api.h"\nnamespace legacy { T f(T x) { return x; } }\n' >provider.cpp
printf '[{"directory":"%s/pre","file":"client.cpp","command":"clang++-19 -std=c++20 -c client.cpp"}]\n' "$PWD" >cdb.json
"$slip" parse --db cdb.json --store store --owned "$PWD/pre" -j 1 >parse.log
plan=$(sed -n 's/^plan //p' parse.log)
key=$("$slip" units --plan "$plan" --store store --name legacy::f --fields | cut -f1)
test "${#key}" = 64
printf 'relocate legacy => :: acme\nstayer @%s\nenumerate\n' "$key" >declared.txt
"$slip" declare --plan "$plan" --store store --from declared.txt --out d.decl \
    --owned "$PWD/pre" --root "$PWD/pre" --post "$PWD/post"
SLIP_ABI_CENSUS_DIR="$PWD/abi" "$slip" verify --plan "$plan" --store store --round 228 \
    --declared d.decl --root "$PWD/pre" --post "$PWD/post" --report report.json
clang++-19 -std=c++20 -I pre -c provider.cpp -o provider.o
clang++-19 -std=c++20 pre/client.cpp provider.o -o pre-client
./pre-client
if clang++-19 -std=c++20 post/client.cpp provider.o -o post-client 2>post-link.log; then
    echo "the migrated client linked against the original provider unexpectedly" >&2
    exit 1
fi
rg -q 'legacy::f\(acme::T\)' post-link.log
