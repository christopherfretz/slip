namespace legacy __attribute__((visibility("hidden"))) { enum E { x }; }
void g() { throw legacy::x; }
