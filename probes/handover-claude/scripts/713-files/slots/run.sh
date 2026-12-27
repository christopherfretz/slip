# small.cpp and the same with only the namespace renamed: g++ exchanges two spill slots
cd "$(dirname "$0")"
for c in "g++-13 -O2" "g++-14 -O2" "g++-13 -O3" "g++-13 -O2 -fno-gcse" "clang++-19 -O2"; do for s in 17 20 23; do
  for f in small small-renamed; do $c -std=c++$s -fPIC -S $f.cpp -o - | sed 's/6legacy/NS/g;s/4acme/NS/g' | grep -v '\.file' > /tmp/slots-$f.s; done
  echo "$c C++$s: $(diff /tmp/slots-small.s /tmp/slots-small-renamed.s | grep -c '^<') lines differ"
done; done
rm -f /tmp/slots-small.s /tmp/slots-small-renamed.s
