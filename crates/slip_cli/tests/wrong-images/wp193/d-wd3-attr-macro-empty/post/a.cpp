#ifdef X
#define ATTR [[]]
#else
#define ATTR
#endif
namespace ATTR acme::v2 {
inline int f() { return 1; }
}
