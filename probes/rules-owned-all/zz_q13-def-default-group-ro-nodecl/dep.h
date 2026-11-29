#define X(n) #n,
namespace dep_ns { inline const char* names[] = {
#include "colors.def"
}; }
