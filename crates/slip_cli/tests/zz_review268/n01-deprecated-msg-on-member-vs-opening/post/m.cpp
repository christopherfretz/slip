namespace [[deprecated("m")]] acme { int a() { return 1; } int b() { return 2; } }
int u() { return acme::b(); }
