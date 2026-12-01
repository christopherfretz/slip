#ifdef X
#define ATTR [[]]
#else
#define ATTR
#endif
namespace acme { namespace ATTR v2 {
inline int f() { return 1; }
} }
