namespace acme { template <class T> T tf(T t) { return t; } }
namespace acme __attribute__((visibility("hidden"))) { template int tf<int>(int); }
