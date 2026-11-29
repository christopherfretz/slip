#include "dep.h"

namespace legacy {
int g(decltype(make(0)));
int g(int x) { return x; }
}
