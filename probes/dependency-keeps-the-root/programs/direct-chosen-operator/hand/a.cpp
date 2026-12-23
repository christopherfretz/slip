#include "d.h"
#include "a.h"
int main() { kit::sink s; legacy::operator<<(s, acme::Info{3}); return s.n; }
