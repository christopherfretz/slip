#include "d.h"
#include "a.h"
int weigh(...);
int main() { return sizeof(legacy::weigh(acme::Info{4})) == 1 ? 5 : 6; }
