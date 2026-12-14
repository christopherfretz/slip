#define DECLARE_BOTH() void retained(); struct Mover {};

namespace legacy {
DECLARE_BOTH()
}

void use() { legacy::retained(); }
