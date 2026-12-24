namespace legacy { extern "C" int cf() { return 1; } int g() { return 2; } }
int u() { return legacy::cf() + legacy::g(); }
