#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_TOPIC("UTIL")
int Util::read() { return TOPIC()[0]; }
int a() { return 0; }
static_assert(sizeof(topic_slot(0)) > 0, "");
}
int main() { return legacy::proj::rx::Util::read() + legacy::proj::rx::a() != 0 ? 0 : 1; }
