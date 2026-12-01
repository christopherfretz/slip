#include "common.h"
namespace legacy { namespace d { TagF f(int); } }
namespace acme { namespace d {} using namespace d; auto u() { return f(1); } }
