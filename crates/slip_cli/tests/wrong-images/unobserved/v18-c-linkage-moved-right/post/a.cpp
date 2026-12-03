namespace acme { extern "C" int w(); int m(); } int ua() { return acme::w() + acme::m(); }
