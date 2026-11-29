namespace acme { int x() { return 0; } }
namespace legacy { namespace d { struct C { friend int g(C); }; int g(C); } int d::g(C) { return 1; } }
int u() { return g(legacy::d::C{}); }
