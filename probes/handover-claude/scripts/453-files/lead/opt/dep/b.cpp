namespace acme { struct Module { int k = 1; __attribute__((noinline)) int v() const { return k * 7; } }; }

int g() { return acme::Module{}.v(); }
