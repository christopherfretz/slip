namespace old { struct Module { int k = 1; __attribute__((noinline)) int v() const { return k * 5; } }; }
int g(); int main() { return old::Module{}.v() + g(); }
