#pragma once
namespace moved { inline int x() { return 1; } }
namespace acme { int first(); }
namespace legacy {
namespace moved { int y(); }
}
namespace acme {
#ifdef V
inline int use() { return moved::x(); }
#endif
}
