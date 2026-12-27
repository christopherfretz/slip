. $ENV_FILE; while pgrep -f "^python3 $BUILD/784r/pt.py head " >/dev/null; do sleep 3; done
for r in 22-16-23 22-16-26; do J=4 python3 $BUILD/774r/hd.py H784 $BUILD/784r/slip-head $r all eng > $BUILD/774r/h/H784-$r.txt 2>&1; echo "hd $r rc $? $(date +%T)" >> $BUILD/784r/done; done
