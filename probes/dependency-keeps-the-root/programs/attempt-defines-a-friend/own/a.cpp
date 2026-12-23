#include "d.h"
#include "a.h"
static_assert(sizeof(touch(legacy::Info{})) == 4, "");
int main() { return seen<int>(0); }
