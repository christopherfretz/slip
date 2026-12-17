namespace legacy { extern "C" int w(); int m() { return 1; } } int ua() { return legacy::w() + legacy::m(); }
