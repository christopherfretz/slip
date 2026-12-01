#ifdef X
#define ATTR [[]]
#else
#define ATTR
#endif
namespace ATTR legacy {
inline int f() { return 1; }
}
