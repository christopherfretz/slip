#define HEAD(x) const char *n = #x; enum class x : int
namespace legacy {
#define BOTH enum class E : int; void keep();
BOTH
}
