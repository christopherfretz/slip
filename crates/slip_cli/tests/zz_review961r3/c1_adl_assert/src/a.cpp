#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_HELP()
int Util::read() { return HELP(Tag{}); }
int a() { return 1; }
static_assert(sizeof(HELP(Tag{})) > 0, "");
}
int main() { return legacy::proj::rx::Util::read() != 0 ? 0 : 1; }
