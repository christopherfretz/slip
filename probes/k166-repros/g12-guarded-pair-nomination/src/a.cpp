#include "own.h"
using namespace legacy;
using namespace sys;
namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }
int user() { return owned_fn() + stays_sys() + moving_sys(); }
