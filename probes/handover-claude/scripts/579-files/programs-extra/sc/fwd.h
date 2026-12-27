#define HEAD(x) class x { public: const char *n() { return #x; } }
namespace legacy {
#define BOTH class S; void keep();
BOTH
}
