namespace legacy __attribute__((visibility("hidden"))) { inline int iv = 3; }
int *p = &legacy::iv;
