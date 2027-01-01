#include <topic.h>
#include "util.h"
#include "other.h"
namespace legacy::proj::rx {
SET_TOPIC("UTIL")
int a() { return 0; }
static_assert(sizeof(topic_slot(0)) > 0, "");
int Util::read() { return (topic_slot(0)[0] == 'U' ? 1 : 0) - legacy::proj::other::one(); }

}
int main() { return legacy::proj::rx::Util::read() + legacy::proj::rx::a(); }
