#include "h.h"
void legacy::initializeDomPass(PassRegistry &) {}
int legacy::moving() { return 0; }
int main() { legacy::PassRegistry r; legacy::initializeDomPass(r); return legacy::moving(); }
