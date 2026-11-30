// errors: yes
#include "side.h"
// §4.3 TypeFlags `0-contains-error`: pointer to error type.
decltype(undeclared) *v;
