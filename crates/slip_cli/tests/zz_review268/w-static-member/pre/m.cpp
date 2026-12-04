namespace legacy __attribute__((visibility("hidden"))) { struct S { static int sm; }; int S::sm = 4; }
int *p = &legacy::S::sm;
