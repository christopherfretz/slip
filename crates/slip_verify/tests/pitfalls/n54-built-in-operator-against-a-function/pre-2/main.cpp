#include "dep.h"

namespace legacy {
enum E { e0 };
char a[sizeof(E() + E())];
}
