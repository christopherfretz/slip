namespace legacy __attribute__((visibility("hidden"))) { thread_local int tv = 1; }
int u() { return legacy::tv; }
