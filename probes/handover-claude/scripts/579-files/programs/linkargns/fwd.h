#define HEAD(x) x
namespace legacy {
#define BOTH int f(); inline int keep() { return f(); }
BOTH
}
