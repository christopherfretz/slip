namespace legacy { inline int v = 1; int m() { return 2; } } int u() { return legacy::v + legacy::m(); }
