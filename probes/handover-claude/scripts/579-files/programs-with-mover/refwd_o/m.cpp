#include "fwd.h"
namespace legacy { class S; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
