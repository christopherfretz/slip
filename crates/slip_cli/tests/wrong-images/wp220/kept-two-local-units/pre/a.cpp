namespace legacy { static int s() { return 0; } inline int m() { return 1; } }
int u_a() { return legacy::s() + legacy::m(); }
