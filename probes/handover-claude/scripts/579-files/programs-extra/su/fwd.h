#define USE(x) const char *n = #x; class x *p;
namespace legacy {
#define BOTH class S; void keep();
BOTH
}
