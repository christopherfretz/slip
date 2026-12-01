#include "common.h"
// root = outer::legacy (inline); found outer::f is Fixed (outside the root); bringer B is keyed
namespace outer { inline namespace legacy { struct B {}; } TagF f(legacy::B); }
static_assert(same<decltype(f(outer::B{})), TagF>::v);
