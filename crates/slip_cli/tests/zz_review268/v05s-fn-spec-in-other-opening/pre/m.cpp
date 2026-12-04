namespace legacy { template <class T> T tf(T t) { return t; } }
namespace legacy __attribute__((visibility("hidden"))) { template <> int tf<int>(int t) { return t + 1; } }
int u() { return legacy::tf(1); }
