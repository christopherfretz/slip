#include "def.h"
#include "own.h"
namespace acme { int o() { return hv(::legacy::N{10}); } } namespace legacy { int (*keep())(N) { return &::acme::hv; } } namespace acme { }
