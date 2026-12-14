#define DECLARE_BOTH(S, M) void S(); struct M {};

namespace legacy {
DECLARE_BOTH(retained, Mover)
}

void use() { legacy::retained(); }
