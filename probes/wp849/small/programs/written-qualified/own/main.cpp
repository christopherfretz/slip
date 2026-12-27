#include <cstring>
namespace legacy {
struct Opts { int id = 0; };
struct Other { int id = 1; };
enum Kind {
OMPC_one, OMPC_two
};
int parse(const char *s, const Opts &o) {
  if (!std::strcmp(s, "one")) return static_cast<int>(OMPC_one) + o.id;
  if (!std::strcmp(s, "two")) return static_cast<int>(OMPC_two) + o.id;
  return -1;
}
}
int main() { return legacy::parse("two", legacy::Opts()) - legacy::Other().id; }
