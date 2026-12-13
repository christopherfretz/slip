#include "str.h"
using namespace legacy;
#include "dep/lock.h"
int user() { int a = 0, b = 0; Ref r{""}; int x = 0; x += r; return stdx::try_all(a, b) + x; }
