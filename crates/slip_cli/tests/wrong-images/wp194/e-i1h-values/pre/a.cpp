namespace other { struct legacy {}; struct acme {};
#define X struct S :
#include "b.h"
; constexpr bool zz_check_0 = __is_base_of(legacy, S); }
#include "b.h"
constexpr bool zz_check_1 = legacy::g() == 2;
