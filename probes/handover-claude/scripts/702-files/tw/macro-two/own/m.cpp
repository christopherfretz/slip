#include "t.h"
int main() { return TAKE(legacy::Arg{2}) * 10 + TAKE(other::Else{5}); }
