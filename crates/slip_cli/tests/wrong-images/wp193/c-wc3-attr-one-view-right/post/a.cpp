#ifdef X
#define ATTR [[deprecated]]
#else
#define ATTR
#endif
namespace acme { namespace ATTR v2 {
#ifndef X
inline int f() { return 1; }
#endif
} }
