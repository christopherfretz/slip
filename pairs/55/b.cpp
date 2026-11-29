int g(int);
void* operator new(decltype(sizeof 0), void*) noexcept;
int f(int* p) { g(1); return *new (p) int(2); }
