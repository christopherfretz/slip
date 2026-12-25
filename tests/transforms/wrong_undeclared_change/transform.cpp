// The shipped swap_arguments.cpp with its declaration of the change cut out:
// it rewrites the same calls and says nothing of it.

#include <slip/meta.h>

#define expect_changed(call, why) static_cast<void>(0)
#include "../../../resource/examples/swap_arguments.cpp"
