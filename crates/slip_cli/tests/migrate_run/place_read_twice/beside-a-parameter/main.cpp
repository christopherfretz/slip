#include "ab.h"
#include <cstdio>
int u();
int main() { std::printf("%d %d %d %d\n", legacy::A().get(), legacy::B().get(), legacy::C<7>().get(), u()); }
