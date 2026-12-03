#include "d.h"
namespace acme { inline namespace v1 { X mine() { return {}; } } }
int u() { acme::mine(); legacy::dep(); return 0; }
