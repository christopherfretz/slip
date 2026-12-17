namespace acme { extern "C" int w(); int m() { return 1; } } int ua() { return acme::w() + acme::m(); }
