#include "fwd.h"
namespace legacy { class S *p; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
