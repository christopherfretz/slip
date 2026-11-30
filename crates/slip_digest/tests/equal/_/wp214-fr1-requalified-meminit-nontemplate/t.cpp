#include "side.h"
// WP-214 fix round 1 control: the same requalification in a class that is no template (resolved list).
namespace legacy { struct X { X(int); };
#ifdef B
struct Mine : X { Mine() : legacy::X(1) {} };
#else
struct Mine : X { Mine() : X(1) {} };
#endif
}
