#!/usr/bin/env bash
set -euo pipefail

DEST="${1:-./el8-gts13}"
mkdir -p "$DEST"
DEST="$(cd "$DEST" && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# Public AlmaLinux 8.10 x86_64 packages matching RHEL 8.10 + gcc-toolset-13.
# Format: <nevra> <sha256> <url>
RPMS=(
  "gcc-toolset-13-libstdc++-devel-13.3.1-2.2.el8_10.x86_64 5d0a8e7231f2d970943b6faf44c64cb1130af1f041e85966a3d9e383c6c3943f https://repo.almalinux.org/almalinux/8.10/AppStream/x86_64/os/Packages/gcc-toolset-13-libstdc++-devel-13.3.1-2.2.el8_10.x86_64.rpm"
  "gcc-toolset-13-gcc-13.3.1-2.2.el8_10.x86_64 b6680896f26484930f5195af66539746196e32fdc3eb1e9c343c82be40fd3b36 https://repo.almalinux.org/almalinux/8.10/AppStream/x86_64/os/Packages/gcc-toolset-13-gcc-13.3.1-2.2.el8_10.x86_64.rpm"
  "glibc-devel-2.28-251.el8_10.55.1.x86_64 42e1c480cfc1f9910b88630749e1a356fae66c17c94e78943a1967473bb88e1d https://repo.almalinux.org/almalinux/8.10/BaseOS/x86_64/os/Packages/glibc-devel-2.28-251.el8_10.55.1.x86_64.rpm"
  "glibc-headers-2.28-251.el8_10.55.1.x86_64 d263805b18591869690384411976bff3d5265092dd7fe46b324690f185a8d318 https://repo.almalinux.org/almalinux/8.10/BaseOS/x86_64/os/Packages/glibc-headers-2.28-251.el8_10.55.1.x86_64.rpm"
  "kernel-headers-4.18.0-553.201.1.el8_10.x86_64 f3a97f68495fb4d897d7440f2412c74c45416929419662e30c0e79a4f46464cc https://repo.almalinux.org/almalinux/8.10/BaseOS/x86_64/os/Packages/kernel-headers-4.18.0-553.201.1.el8_10.x86_64.rpm"
)

for entry in "${RPMS[@]}"; do
  read -r nevra sha url <<< "$entry"
  rpm_file="$TMP/${nevra}.rpm"
  echo "Fetching ${nevra}..."
  curl -fsSL --retry 3 "$url" -o "$rpm_file"
  actual="$(sha256sum "$rpm_file" | awk '{print $1}')"
  if [ "$actual" != "$sha" ]; then
    echo "SHA256 mismatch for ${nevra}: expected ${sha}, got ${actual}" >&2
    exit 1
  fi
  echo "Unpacking ${nevra} into ${DEST}..."
  (cd "$DEST" && rpm2cpio "$rpm_file" | cpio -idmu --quiet)
done

echo "Done: ${DEST}"
