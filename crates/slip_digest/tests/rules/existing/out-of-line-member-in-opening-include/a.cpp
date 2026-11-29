namespace acme { int x() { return 0; } }
namespace legacy {
struct C { int f(); };
#include "def.h"
}
