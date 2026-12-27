#define HEAD(x) const char *n = #x; template<> struct x { }
namespace legacy {
#define BOTH template<class T> struct V; void keep();
BOTH
}
