namespace ns {
void first_in_main();
template <class T> struct H {
    friend void pf1(int);
    friend void pf2(int);
};
H<int> hi;
void g() {
    extern void block_ext(int);
    extern int block_var;
}
static void sg() { extern void block_ext2(); }
}
#include "b.h"
