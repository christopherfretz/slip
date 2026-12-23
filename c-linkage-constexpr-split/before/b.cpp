#include "def.h"
#include "own.h"
namespace legacy { int o() { return hv(N{10}); } int (*keep())(N) { return &hv; } }
