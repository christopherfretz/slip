#include "own/own.h"
#include "own/hook.h"
int b();
inline int w() { return OWN_NS(2); }
int main() { return legacy::size(1) + b(); }
