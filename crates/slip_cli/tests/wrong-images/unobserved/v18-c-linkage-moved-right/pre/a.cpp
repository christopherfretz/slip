namespace legacy { extern "C" int w(); int m(); } int ua() { return legacy::w() + legacy::m(); }
