#!/usr/bin/env bash
# make-wide.sh ROOT [--no-patch]
#
# The wide stand-in: one gnu++23 compile database of ALL of LLVM + clang
# 19.1.7 (GCC 13, libstdc++ 13), with every generated header its units read,
# and without compiling the libraries. It needs a machine of the project's
# recipe: `source <recipe>/env.sh` first (it reads $SLIP_CORPUS_DIR and uses
# the functions tm_build, tm_slots and tm_fixed). No hand step.
#
#   ROOT/src                         a plain copy of the corpus source
#   ROOT/build                       the build folder (Makefiles, Release)
#   ROOT/wide/compile_commands.json  the database
#   ROOT/wide/missing-headers.txt    the check: units that miss a header
#   ROOT/wide/logs                   one log for each step
#
# The source gets `three-headers.patch` of the public branch
# probes/closure-run-3 (read with git from this checkout): the front end needs
# it at C++23, it refuses std::unique_ptr of a type that is incomplete where a
# constructor of three headers is written; g++ 13 accepts them. --no-patch
# leaves the source as it is.
#
# Every step leaves a stamp in ROOT/wide/done, so a second start goes on where
# the first one ended. ROOT must be new or made by this script.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ "$#" -ge 1 ] || { echo "usage: make-wide.sh ROOT [--no-patch]" >&2; exit 2; }
ROOT="$(realpath -m "$1")"; shift
PATCH=origin/probes/closure-run-3:three-headers.patch
while [ "$#" -gt 0 ]; do
  case "$1" in
    --no-patch) PATCH=; shift ;;
    *) echo "make-wide.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
: "${SLIP_CORPUS_DIR:?source the recipe env.sh first}"
declare -F tm_build >/dev/null || { echo "make-wide.sh: source the recipe env.sh first" >&2; exit 2; }
GXX=/usr/bin/g++-13
GCC=/usr/bin/gcc-13
SRC="$ROOT/src" BUILD="$ROOT/build" W="$ROOT/wide"
mkdir -p "$W/logs" "$W/done"

step() {  # step NAME FUNCTION
  local t0 t1
  if [ -e "$W/done/$1" ]; then echo "step $1: done before ($(cat "$W/done/$1") s)"; return; fi
  t0=$(date +%s)
  "$2" > "$W/logs/$1.log" 2>&1 || { echo "step $1 FAILED, see $W/logs/$1.log" >&2; tail -20 "$W/logs/$1.log" >&2; exit 1; }
  t1=$(date +%s)
  echo $((t1 - t0)) > "$W/done/$1"
  echo "step $1: $((t1 - t0)) s"
}

copy_source() {
  [ ! -e "$SRC" ] || { echo "$SRC exists without its stamp: use a new ROOT"; return 1; }
  cp -a "$SLIP_CORPUS_DIR/llvm/src" "$SRC"
  chmod -R u+w "$SRC"
  if [ -n "$PATCH" ]; then
    git -C "$here" show "$PATCH" > "$W/source.patch"
    patch -d "$SRC" -p1 --batch --forward < "$W/source.patch"
  fi
}

configure() {
  tm_build cmake -S "$SRC/llvm" -B "$BUILD" -G "Unix Makefiles" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_C_COMPILER="$GCC" -DCMAKE_CXX_COMPILER="$GXX" -DCMAKE_CXX_STANDARD=23 \
    -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
    -DLLVM_ENABLE_PROJECTS=clang '-DLLVM_TARGETS_TO_BUILD=X86;AArch64' \
    -DLLVM_INCLUDE_TESTS=ON -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF \
    -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF \
    -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF
}

# The generating targets. The TableGen tools (llvm-min-tblgen, llvm-tblgen,
# clang-tblgen) and the few libraries they link are built because these need
# them; nothing else is compiled.
GENERATORS=(
  # llvm: headers under build/include
  intrinsics_gen omp_gen acc_gen vt_gen llvm_vcsrevision_h
  AArch64TargetParserTableGen ARMTargetParserTableGen RISCVTargetParserTableGen
  # llvm: the two targets, the library option tables
  AArch64CommonTableGen X86CommonTableGen
  JITLinkTableGen LibOptionsTableGen DllOptionsTableGen
  # llvm: the tools' option tables
  BitcodeStripOptsTableGen CvtResTableGen CxxfiltOptsTableGen DebugInfodOptsTableGen
  DsymutilTableGen DwarfutilTableGen DwpOptsTableGen GSYMUtilOptsTableGen IFSOptsTableGen
  InstallNameToolOptsTableGen LibtoolDarwinOptsTableGen LipoOptsTableGen MLTableGen
  MtTableGen NmOptsTableGen ObjcopyOptsTableGen ObjdumpOptsTableGen OtoolOptsTableGen
  RcOptsTableGen ReadTAPIOptsTableGen ReadobjOptsTableGen SancovOptsTableGen
  SizeOptsTableGen StringsOptsTableGen StripOptsTableGen SymbolizerOptsTableGen
  TLICheckerOptsTableGen WindresOptsTableGen
  # llvm: the unit tests' tables
  AutomataTestTableGen OptsTestTableGen
  # clang: every table of its libraries, then those outside that list
  clang-tablegen-targets ClangDriverOptions StmtDataCollectors Opcodes
  ClangAttrDocTable ClangOpenCLBuiltinsImpl
  clangAnalysisFlowSensitiveResources
  InstallAPIDriverOptions LinkerWrapperOpts NVLinkWrapperOpts ScanDepsOptsTableGen
)

generate() {
  tm_build make -C "$BUILD" --output-sync=target "${GENERATORS[@]}"
  # clang's revision header has no target of its own: it is a rule inside the
  # library clangBasic. Its rule file is asked for that one file.
  tm_build make -C "$BUILD" -f tools/clang/lib/Basic/CMakeFiles/obj.clangBasic.dir/build.make \
    tools/clang/lib/Basic/VCSVersion.inc
}

database() { python3 -I "$here/wide_db.py" write "$BUILD" "$SRC" "$W/compile_commands.json" "$GXX"; }

# The check: every command with -M under the real compiler.
check_headers() {
  local k; k="$(tm_slots 512)"
  tm_fixed "$k" sh -c 'exec python3 -I "$1" check "$2" "$3" "${TM_JOBS_SLOTS:-1}"' _ \
    "$here/wide_db.py" "$W/compile_commands.json" "$W/missing-headers.txt"
}

step copy copy_source
step configure configure
step generate generate
step database database
step check-headers check_headers
cat "$W/logs/database.log"
tail -3 "$W/logs/check-headers.log"
echo "size of ROOT: $(du -sm "$ROOT" | cut -f1) MiB"
