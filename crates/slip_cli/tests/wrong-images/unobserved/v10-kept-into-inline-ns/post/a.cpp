namespace legacy { inline namespace v2 { int s() { return 0; } } } namespace acme { int m() { return 1; } } int u() { return legacy::s() + acme::m(); }
