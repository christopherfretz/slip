#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_TOPIC("UTIL");
int Util::read() { return (IN_RX topic_slot(0)[0] == 'U' ? 1 : 0) - legacy::proj::other::one(); }
}
int main() { return legacy::proj::rx::Util::read(); }
