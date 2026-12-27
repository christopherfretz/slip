#!/bin/bash
# run.sh: fresh copy of the closure run's source, final.patch alone, build SupportTests with g++ 13 at gnu++23, run it. Marks in done.
. $ENV_FILE; A=$BUILD/713c-accept; D=$A/after; B=$D$BUILD-dir; C=$BUILD/corpus13gp/llvm; P=$BUILD/713c-scratch/r/713c-closure3b/final.patch
m(){ echo "$1 rc $2 ${3}s $(date +%T)" >> $A/done; [ $2 = 0 ] || [ -n "$4" ] || { echo "end" >> $A/done; exit 1; }; }
[ -e $D ] && { echo "$D exists"; exit 2; }; mkdir -p $D/image; T=$SECONDS
sha256sum $P > $A/patch.sha
cp -a $C/src $D/image/src; r=$?
grep '^+++ build/' $P | cut -c5- | cut -f1 > $D/generated.lst
while read -r f; do mkdir -p $D/image/$(dirname $f); cp $C/$f $D/image/$f; done < $D/generated.lst; m copy $r $((SECONDS-T))
T=$SECONDS; (cd $D/image && patch -p0 -F0 --verbose < $P) > $D/patch.log 2>&1; m patch $? $((SECONDS-T))
# tablegen: the tool of the unchanged source; a generated file that the patch has is taken as the patch writes it
cat > $D/tg.sh <<T
#!/bin/bash
$BUILD/752-accept23/beforep$BUILD/bin/llvm-min-tblgen "\$@" || exit \$?
while [ \$# -gt 0 ]; do [ "\$1" = -o ] && { o=\$(realpath "\$2"); f=build/\${o#$B/}; f=\${f%.tmp}; [ -f "$D/image/\$f" ] && { cat "$D/image/\$f" > "\$2"; echo "\$f" >> $D/taken.lst; }; exit 0; }; shift; done
T
chmod +x $D/tg.sh
T=$SECONDS; cmake -S $D/image/src/llvm -B $B -G 'Unix Makefiles' -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_COMPILER=/usr/bin/gcc-13 -DCMAKE_CXX_COMPILER=/usr/bin/g++-13 -DCMAKE_CXX_STANDARD=23 -DCMAKE_PROJECT_INCLUDE=$BUILD/752-accept23/gnu.cmake -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
 '-DLLVM_TARGETS_TO_BUILD=X86;AArch64' -DLLVM_INCLUDE_TESTS=ON -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF -DLLVM_TABLEGEN=$D/tg.sh > $D/configure.log 2>&1; m configure $? $((SECONDS-T))
while read -r f; do g=$B/${f#build/}; [ -f $g ] && { cat $D/image/$f > $g; echo "configure $f" >> $D/taken.lst; }; done < $D/generated.lst
T=$SECONDS; bash $BUILD/heavy.sh make -k -C $B SupportTests > $D$BUILD.log 2>&1; m SupportTests $? $((SECONDS-T))
T=$SECONDS; mkdir -p $B/tmp; (cd $B/unittests/Support && env -u MAKEFLAGS TMPDIR=$B/tmp GTEST_COLOR=no ./SupportTests) > $D/tests.log 2>&1; m tests-run $? $((SECONDS-T)) go
# the other targets whose units the run read
T=$SECONDS; bash $BUILD/heavy.sh make -k -C $B $(cat $A/targets.lst) > $D/rest.log 2>&1; m rest $? $((SECONDS-T)) go
echo end >> $A/done
