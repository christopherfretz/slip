#include "r.h"
namespace legacy {
void show(const Arg &a) { if (false) a.print(); }
bool right() { Arg a, b; oth::iter_swap(&a, &b); return swaps == 1; }
}
int main() { return legacy::right() ? 7 : 50; }
