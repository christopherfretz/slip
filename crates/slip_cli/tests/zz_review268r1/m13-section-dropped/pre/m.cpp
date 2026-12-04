namespace legacy { __attribute__((section(".mysec"))) int v = 1; }
int u() { return legacy::v; }
