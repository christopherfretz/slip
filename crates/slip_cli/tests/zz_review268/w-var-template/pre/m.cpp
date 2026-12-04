namespace legacy __attribute__((visibility("hidden"))) { template <class T> T vt = T(1); }
int *p = &legacy::vt<int>;
