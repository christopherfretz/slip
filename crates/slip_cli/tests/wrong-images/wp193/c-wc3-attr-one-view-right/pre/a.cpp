#ifdef X
#define ATTR [[deprecated]]
#else
#define ATTR
#endif
namespace ATTR legacy {
#ifndef X
inline int f() { return 1; }
#endif
}
