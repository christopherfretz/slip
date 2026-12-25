#include "own/t.h"
int main() { constexpr int k = acme::combine(acme::Code(3)) * 100 + acme::combine(acme::Raw{}) * 10; legacy::Token t{7}; return k + acme::combine(t); }
