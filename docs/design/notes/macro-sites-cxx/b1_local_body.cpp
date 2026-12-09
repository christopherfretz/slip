// Shape B, a TU-local macro: the name is written once, in the body, and every
// expansion parses it in the same scope. Only an edit of the body token can
// respell it; all expansions agree. Pre-image: t and h both in legacy, body `h(len)`.
// Post-image: t moved to acme, h stayed in legacy.
namespace legacy { inline int h(int x) { return x; } }
#if defined(BODY_EDITED)
#define F(len, expected) if (::legacy::h(len) != expected) return 1
#else  // NAIVE: body untouched, the test moved to acme, h unqualified
#define F(len, expected) if (h(len) != expected) return 1
#endif
namespace acme { int t() { F(0, 0); F(1, 1); F(2, 2); return 0; } }
int main() { return acme::t(); }
