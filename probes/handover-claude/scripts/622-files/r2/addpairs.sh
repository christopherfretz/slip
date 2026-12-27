D=$BUILD/wt/622/crates/slip_digest/tests/differ/_
mkdir -p $D/default-argument-at-block-scope-in-a-namespace $D/default-argument-of-the-other-parameter
cat > $D/default-argument-at-block-scope-in-a-namespace/t.cpp <<'X'
#include "side.h"
// digest-kinds §5.6 (WP-622): a default argument of a declaration at block scope is the block's, not the function's, though the namespace around it is one that declares the function.
#ifdef B
#define V 8
#else
#define V 7
#endif
extern "C" int c(int v) { return v; }
namespace y { extern "C" { int g() { int c(int = [] { return V; }()); return c(1); } } }
X
echo 'changed y::g()' > $D/default-argument-at-block-scope-in-a-namespace/expect.txt
cat > $D/default-argument-of-the-other-parameter/t.cpp <<'X'
#include "side.h"
// digest-kinds §5.6 (WP-622): the defaults 5 and 6 of the namespace's two declarations are given to the other parameter each. No call takes them.
extern "C" int c(int v, int w) { return v + w; }
#ifdef B
namespace y { extern "C" int c(int = 5, int = 6); extern "C" int c(int, int); }
#else
namespace y { extern "C" int c(int, int = 5); extern "C" int c(int = 6, int); }
#endif
int f() { return y::c(1, 2); }
X
echo 'changed c(int, int)' > $D/default-argument-of-the-other-parameter/expect.txt
