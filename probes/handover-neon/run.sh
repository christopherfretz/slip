#!/usr/bin/env bash
# Timed corpus target runner wrapper.
# Usage: run.sh <job> <worktree> <target> [extra args...]
# Optional env:
#   SLIP_WORK_ROOT  root directory for target/ and runs/ (default: $PWD/.slip-runs)
#   SLIP_ENV_SH     optional env script to source before running cargo/xtask
set -u

if [ "$#" -lt 3 ]; then
  echo "usage: $0 <job> <worktree> <target> [extra...]" >&2
  exit 2
fi

job="$1"
worktree="$2"
target="$3"
shift 3

work_root="${SLIP_WORK_ROOT:-$PWD/.slip-runs}"
if [ -n "${SLIP_ENV_SH:-}" ] && [ -f "$SLIP_ENV_SH" ]; then
  # shellcheck disable=SC1090
  source "$SLIP_ENV_SH"
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${work_root}/target/${job}}"

mkdir -p "${work_root}/runs"
log="${work_root}/runs/${job}.log"
time_file="${work_root}/runs/${job}.time"

cd "$worktree" || exit 2
slip_sha="$(git rev-parse HEAD)"
kiln_sha="$(git -C kiln rev-parse HEAD 2>/dev/null || echo unknown)"

{
  printf 'HEAD job=%s slip=%s kiln=%s target=%s flags=%s\n' \
    "$job" "$slip_sha" "$kiln_sha" "$target" "$*"
  printf 'START %s\n' "$(TZ=America/New_York date)"
} > "$log"

/usr/bin/time -v -o "$time_file" \
  cargo xtask corpus target run "$target" --keep --verify-timeout 3600 "$@" \
  >> "$log" 2>&1
rc=$?

end_ts="$(TZ=America/New_York date)"
printf 'END %s rc=%d\n' "$end_ts" "$rc" >> "$log"
printf 'DONE job=%s rc=%d end=%s log=%s time=%s\n' \
  "$job" "$rc" "$end_ts" "$log" "$time_file"
exit "$rc"
