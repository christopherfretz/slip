#include "call.h"
#include <bind.h>

namespace legacy::proj::calls {

int Call::run() { return 0; }

WRAPPERS(pt, add1);

}
int main() { return legacy::proj::calls::Call::run(); }
