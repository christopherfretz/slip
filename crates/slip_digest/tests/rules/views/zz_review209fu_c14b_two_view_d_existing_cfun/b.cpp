namespace acme { namespace d { int x() { return 0; } extern "C" int cfun(); } int d::cfun() { return 1; } int y() { return 0; } }
