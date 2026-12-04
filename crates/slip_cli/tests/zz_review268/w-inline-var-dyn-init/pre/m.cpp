namespace legacy __attribute__((visibility("hidden"))) { int seed(); inline int iv = seed(); }
int u() { return legacy::iv; }
