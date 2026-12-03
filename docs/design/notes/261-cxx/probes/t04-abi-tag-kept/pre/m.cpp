#include "d.h"
namespace legacy { inline namespace v1 { X mine() { return {}; } } }
int u() { legacy::mine(); legacy::dep(); return 0; }
