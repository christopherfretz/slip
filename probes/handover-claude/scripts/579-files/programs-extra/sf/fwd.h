#define HEAD(x) const char *n = #x; int x()
namespace legacy {
#define BOTH int f(); void keep();
BOTH
}
