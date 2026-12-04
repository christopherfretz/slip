namespace legacy __attribute__((visibility("hidden"))) { inline int &cnt() { static int c = 0; return c; } }
int u() { return legacy::cnt(); }
