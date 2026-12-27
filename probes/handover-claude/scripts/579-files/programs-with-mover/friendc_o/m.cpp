#include "fwd.h"
namespace legacy { class K { friend class S; }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
