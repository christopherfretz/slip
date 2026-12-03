namespace legacy { static int s() { return 0; } int m(); } int ub() { return legacy::s() + legacy::m(); }
