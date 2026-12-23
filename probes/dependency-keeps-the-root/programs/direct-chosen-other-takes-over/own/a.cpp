#include "d.h"
#include "a.h"
int weigh(...);
int main() { return sizeof(weigh(legacy::Info{4})) == 1 ? 5 : 6; }
