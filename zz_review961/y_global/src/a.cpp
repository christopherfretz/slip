#include <topic.h>
#include "util.h"
#include "other.h"
namespace legacy::proj::rx {
SET_TOPIC("UTIL")
int Util::read() { return legacy::proj::other::one() - 1; }
}
int g() { using namespace legacy::proj::rx; return TOPIC()[0] - 85; }
int main() { return legacy::proj::rx::Util::read() + g(); }
