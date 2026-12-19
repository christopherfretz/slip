#pragma once
namespace moved { inline int x() { return 1; } }
namespace acme { int first(); }
namespace acme {
namespace moved { int y(); }
}
namespace acme {
#ifdef V
inline int use() { return ::moved::x(); }
#endif
}
