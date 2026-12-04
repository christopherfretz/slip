#!/usr/bin/env bash
# A volume that folds case for the gate on a hosted runner
# (.github/workflows/ci.yml, spec/harness.md §2.1 "CI"):
#
#   .github/scripts/folding-volume.sh
#
# The tests about a volume that folds case make their trees under
# `$CARGO_TARGET_TMPDIR/folding` (`target/tmp/folding`; the test support's
# `folding_root_or`) and skip where it does not fold. The runner's disk does
# not, so this makes one: an ext4 image with the casefold feature,
# loop-mounted (the job's container is privileged), a directory on it with
# the casefold attribute (`chattr +F`, inherited by what is made under it),
# and `target/tmp/folding` a symbolic link to that directory, as
# scripts/env.sh links it on the development host. It then checks that the
# link folds, so a mount that does not fold fails here; the job also sets
# SLIP_CI_REQUIRE_NO_SKIPS so a test that still skips fails the gate.
# FOLDING_IMAGE and FOLDING_MOUNT move the image and the mount point (for
# `ci_github`'s test of the check, which runs this with stand-ins for
# mkfs.ext4, mount and chattr on a volume that does not fold).
set -euo pipefail
img="${FOLDING_IMAGE:-/var/tmp/slip-folding.img}"
mnt="${FOLDING_MOUNT:-/mnt/slip-folding}"
link=target/tmp/folding
truncate -s 8G "$img"
mkfs.ext4 -q -F -O casefold -E encoding=utf8 "$img"
mkdir -p "$mnt"
mount -o loop "$img" "$mnt"
mkdir -p "$mnt/fold"
chattr +F "$mnt/fold"
mkdir -p "$(dirname "$link")"
ln -sfn "$mnt/fold" "$link"
touch "$link/folding-probe"
if [ "$(stat -c %i "$link/folding-probe")" != "$(stat -c %i "$link/FOLDING-PROBE")" ]; then
  echo "folding-volume: $link does not fold case" >&2
  exit 1
fi
rm "$link/folding-probe"
echo "folding-volume: $link -> $mnt/fold folds case"
