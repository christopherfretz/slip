#ifdef X
#define ATTR [[deprecated]]
#else
#define ATTR
#endif
namespace ATTR acme::v2 {
#ifndef X
inline int f() { return 1; }
#endif
}
