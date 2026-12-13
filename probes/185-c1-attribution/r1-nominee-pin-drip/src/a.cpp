#include "own.h"
using namespace legacy;
using namespace sys;
namespace legacy { namespace sys { int a() { return 1; } int b() { return 2; } int c() { return 3; } int d() { return 4; } } }
int user() { return dep_anchor() + stays_sys() + a() + b() + c() + d(); }
