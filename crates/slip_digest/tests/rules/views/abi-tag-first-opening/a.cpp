#include "dep.h"
struct __attribute__((abi_tag("T1"))) X {};
namespace b { inline namespace v1 { X f() { return {}; } } }
namespace b { inline namespace v1 __attribute__((abi_tag("T1"))) { X g() { return {}; } } }
namespace legacy { int mine() { return 1; } }
int u() { return legacy::mine(); }
