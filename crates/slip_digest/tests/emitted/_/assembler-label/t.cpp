#include "side.h"
// WP-609: another declaration, here or in another unit, may have the same
// assembler label, and so refer to what one image alone instantiates.
extern "C" __attribute__((weak)) int hook();
template <class T> struct Reg {
    static int r() __asm__("hook") { return 1; }
    static int v __asm__("value");
};
template <class T> int Reg<T>::v = 2;
#ifndef B
int use() { return Reg<int>::r() + Reg<int>::v; }
#endif
