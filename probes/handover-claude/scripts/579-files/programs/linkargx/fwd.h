#define HEAD(x) x
namespace legacy {
#define BOTH extern int v; inline int keep() { return v; }
BOTH
}
