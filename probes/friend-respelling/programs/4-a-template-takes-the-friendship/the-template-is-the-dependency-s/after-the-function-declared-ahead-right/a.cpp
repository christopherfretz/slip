#include "s.h"
int main() { legacy::S s; return acme::f<legacy::S>(s) * 10 + acme::f(s); }
