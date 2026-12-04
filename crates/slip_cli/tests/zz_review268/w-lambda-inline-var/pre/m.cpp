namespace legacy __attribute__((visibility("hidden"))) { inline auto lam = [] { return 1; }; }
int u() { return legacy::lam(); }
