namespace dep_ns { enum DC {
#define X(n) D##n,
#include "colors.def"
#undef X
}; }
