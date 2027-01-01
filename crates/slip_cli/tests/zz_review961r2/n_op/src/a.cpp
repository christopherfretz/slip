#include "util.h"
#include <topic.h>
namespace legacy::proj::rx {
SET_OP(Tag)
int Util::read() { return (Tag{} + 1) - legacy::proj::other::one(); }
}
int main() { return legacy::proj::rx::Util::read(); }
