#include "t.h"
int main() { legacy::Out o; o << legacy::Arg{2} << legacy::Arg{4}; return o.n * 10 + legacy::beside(); }
