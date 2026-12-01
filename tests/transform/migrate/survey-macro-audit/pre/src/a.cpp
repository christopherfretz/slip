#include "src/api.h"
#include "dep/macros.h"
#define GET_X() legacy::x
#define CALL_LEG(fn) legacy::fn()
int main() {
    return GET_X() + CALL_LEG(helper) + RO_USE_OWNED();
}
