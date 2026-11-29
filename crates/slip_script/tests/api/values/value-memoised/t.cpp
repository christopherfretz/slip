void sink(int);

constexpr int sq(int x) { return x * x; }

void f() { sink(sq(7)); }
