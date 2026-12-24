#include "s.h"
int main() { legacy::S a, b; b.n = 1; return acme::operator==(a, b) ? 2 : 1; }
