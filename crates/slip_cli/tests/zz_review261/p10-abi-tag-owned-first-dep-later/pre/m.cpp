struct __attribute__((abi_tag("T1"))) X {};
namespace legacy { inline namespace v1 __attribute__((abi_tag("T1"))) { X mine() { return {}; } } }
#include "d.h"
int u() { legacy::mine(); legacy::dep(); return 0; }
