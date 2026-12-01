#include "side.h"
// re-check e probe: the valid tag-less abi_tag shapes at Kiln 49015a109 (WP-3844).
namespace v15 __attribute__((abi_tag)) { int k15; }
inline namespace __attribute__((abi_tag)) { int k16; }
inline namespace v17 {} namespace v17 __attribute__((abi_tag)) { struct S17 {}; } S17 g17() { return {}; }
inline namespace v18 __attribute__((abi_tag, abi_tag("x"))) { struct S18 {}; } S18 g18() { return {}; }
inline namespace [[gnu::abi_tag]] v19 { struct S19 {}; } S19 g19() { return {}; }
inline namespace v20 __attribute__((abi_tag)) { struct S20 {}; template <class T> T t20() { return T(); } }
S20 u20 = t20<S20>();
