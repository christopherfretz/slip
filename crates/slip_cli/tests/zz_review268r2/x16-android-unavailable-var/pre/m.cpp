namespace legacy { extern int v; int v = 1; }
int u() { return legacy::v; }
