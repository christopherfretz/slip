#include "r.h"
namespace legacy {
bool eq() { Arg a, b; return oth::equal(&a, &b) && !text()[0]; }
}
