namespace legacy __attribute__((visibility("hidden"))) { struct S { friend int ff(S) { return 1; } }; }
int u() { return ff(legacy::S()); }
