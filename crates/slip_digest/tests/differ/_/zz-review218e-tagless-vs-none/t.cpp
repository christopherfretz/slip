#include "side.h"
// re-check e probe: Kiln WP-3844 keeps a tag-less abi_tag on an inline namespace
// (the tag is the namespace's name; g is _Z1gB2v1v). Side B has no abi_tag (_Z1gv).
#ifdef B
inline namespace v1 { struct S { }; }
#else
inline namespace v1 __attribute__((abi_tag)) { struct S { }; }
#endif
S g() { return S(); }
