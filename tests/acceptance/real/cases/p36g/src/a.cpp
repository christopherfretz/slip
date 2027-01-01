// p36g: p36 with the using-directive in an owned header.
#include "u.h"
int main() { return legacy::proj::unit::h() == 1 ? 0 : 1; }
