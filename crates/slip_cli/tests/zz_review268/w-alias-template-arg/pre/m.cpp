namespace legacy __attribute__((visibility("hidden"))) { struct S {}; using A = S; }
template <class T> int tf() { return 1; } int u() { return tf<legacy::A>(); }
