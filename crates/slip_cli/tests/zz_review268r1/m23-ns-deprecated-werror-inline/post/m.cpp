namespace acme { inline namespace [[deprecated("x")]] v1 { int a() { return 1; } } }
int u() { return acme::v1::a(); }
