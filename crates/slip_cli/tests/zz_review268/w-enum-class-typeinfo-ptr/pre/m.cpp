namespace legacy __attribute__((visibility("hidden"))) { struct S {}; }
void g() { throw (legacy::S *)0; }
