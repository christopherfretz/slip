namespace acme { int m(); } namespace legacy { extern "C" int w(); } int ua() { return legacy::w() + acme::m(); }
