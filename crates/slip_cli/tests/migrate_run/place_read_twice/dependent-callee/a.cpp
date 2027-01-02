#include "a.h"
#include "b.h"
namespace legacy { int pick(int i, int) { return i; } }
int a() { return legacy::A<int>::get(1) + legacy::B<int>::get(2); }
