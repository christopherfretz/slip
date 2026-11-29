#include "dep.h"

namespace acme {
enum E { e0 };
char a[sizeof(E() + E())];
}
