#include "fwd.h"
namespace legacy { class [[nodiscard]] S { }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
