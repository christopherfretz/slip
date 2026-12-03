#include "gen/m.h"
GEN_DECLS
namespace LEGACY_NAME { int h(); }
namespace acme { int mv(); inline int use() { return legacy::g() + legacy::h(); } }
