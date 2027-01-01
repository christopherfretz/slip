#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_TOPIC("UTIL");
int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - legacy::proj::other::one(); }
}
namespace legacy::proj::rx { int a() { return 0; } static_assert(sizeof(topic_slot(0)) > 0, ""); }
int main() { return legacy::proj::rx::Util::read() + legacy::proj::rx::a(); }
