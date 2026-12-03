#include "gen/m.h"
GEN_DECLS
namespace LEGACY_NAME { int h(); }
namespace legacy { int mv(); inline int use() { return g() + h(); } }
