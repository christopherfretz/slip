#include <cstring>
namespace legacy {
struct Opts { int id = 0; };
struct Other { int id = 1; };
enum Kind {
#define KIND(Name) OMPC_##Name,
#include "k.def"
};
int parse(const char *s, const Opts &o) {
#define KIND(Name) if (!std::strcmp(s, #Name)) return static_cast<int>(OMPC_##Name) + o.id;
#include "k.def"
  return -1;
}
}
int main() { return legacy::parse("two", legacy::Opts()) - legacy::Other().id; }
