#!/bin/sh
# Review-254 WA1: `slip migrate survey` reuses round-0 facts mapped by a pre-WP-254 slip
# (same `slip 0.0.0 (kiln ...)` banner), so bit 5 (`rebuilt_opening`) reads 0 and S1g is lost.
# Usage: stale_store_repro.sh <old slip (main before WP-254)> <new slip (WP-254)> <work dir>
set -e
OLD=$1; NEW=$2; Z=$3
mkdir -p "$Z/src" "$Z/build"
cat > "$Z/build/abi-breaking.h" <<'EOF'
namespace legacy {
extern int DisableABIBreakingChecks;
__attribute__((visibility("hidden"))) inline int *VerifyDisableABIBreakingChecks = &DisableABIBreakingChecks;
}
EOF
printf '#include "build/abi-breaking.h"\nnamespace legacy {\nint DisableABIBreakingChecks = 0;\n}\n' > "$Z/src/ABIBreak.cpp"
printf '[{"directory": "%s", "file": "%s/src/ABIBreak.cpp", "arguments": ["c++","-std=c++20","-I%s","-c","%s/src/ABIBreak.cpp"]}]\n' "$Z" "$Z" "$Z" "$Z" > "$Z/cdb.json"
cd "$Z"
args="migrate survey --db $Z/cdb.json --from legacy --to acme --owned $Z/src --rebuilt $Z/build --format json"
show() { python3 -I -c 'import sys,json; d=json.load(sys.stdin)["stay_set"]; print("S1", d["s1_dependency"], "S1g", d.get("s1g_generated"))'; }
echo "new, fresh store:";     "$NEW" $args --store "$Z/fresh" | show   # S1 0 S1g 2
echo "old, store:";           "$OLD" $args --store "$Z/store" | show   # S1 1
echo "new, same store:";      "$NEW" $args --store "$Z/store" | show   # S1 1 S1g 0  (stale reuse)
