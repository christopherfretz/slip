namespace legacy { extern "C" int cf() { return 1; } } namespace acme { int g() { return 2; } }
int u() { return legacy::cf() + acme::g(); }
