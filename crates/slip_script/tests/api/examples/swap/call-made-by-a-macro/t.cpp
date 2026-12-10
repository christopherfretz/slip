// §10.1, a call that a macro's replacement list writes: it has no extent
// (all of the list, tier 2) and its callee none; reported for review, at
// the invocation (`attached`).
#define CALL lib::foo(1, 2)
namespace lib {
int foo(int a, int b);
int bar(int a, int b);
}
int use() { return CALL; }
