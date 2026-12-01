namespace other { struct legacy {}; struct acme {};
#define X struct S :
#include "b.h"
; static_assert(__is_base_of(legacy, S)); }
#include "b.h"
static_assert(legacy::g() == 2);
