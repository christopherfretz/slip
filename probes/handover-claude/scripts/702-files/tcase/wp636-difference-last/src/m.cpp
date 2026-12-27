#include "dep/d.h"
#include "dep/kit.h"
#include "a.h"
namespace legacy { static int q() { return kit::show(Info{3}); } }
int main() { return legacy::q(); }
