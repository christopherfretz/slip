namespace acme __attribute__((visibility("hidden"))) { template <class T> T tf(T t) { return t; } }
namespace acme { template int tf<int>(int); }
