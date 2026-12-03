#include "d.h"
namespace acme { inline namespace v1 __attribute__((abi_tag("T1"))) { X mine() { return {}; } } }
int u() { acme::mine(); legacy::dep(); return 0; }
