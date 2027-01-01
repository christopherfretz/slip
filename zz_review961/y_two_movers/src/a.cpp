#include <topic.h>
#include "util.h"
#include "other.h"
namespace legacy::proj::rx {
SET_TOPIC("UTIL")
int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - legacy::proj::other::one(); }
int p1() { return TOPIC()[0] - 85; }
int p2() { return TOPIC()[0] - 85; }

}
int main() { return legacy::proj::rx::Util::read() + legacy::proj::rx::p1() + legacy::proj::rx::p2(); }
