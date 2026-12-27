# sides.sh: the harness rename on the patched copy; the control = the unchanged sources, the same harness rename, and the owned files renamed by text
A=$BUILD/755-accept; S=$BUILD/corpus755/llvm/src; cd $A; rm -f literals.after literals.control
mkdir -p control; [ -z "$(ls -A control)" ] || find control -mindepth 1 -delete
for d in cmake third-party llvm runtimes; do cp -a $S/$d control/; done
(cd after && python3 $A/ren.py -l $A/literals.after llvm mason $(cat $A/harness.lst $A/unread.lst))
(cd control && python3 $A/ren.py -l $A/literals.control llvm mason $(sort -u $A/harness.lst $A/unread.lst $A/control.lst))
