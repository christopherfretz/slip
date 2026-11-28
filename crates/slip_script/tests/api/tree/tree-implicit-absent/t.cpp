struct Box {
  Box() = default;
  Box(int x) : v(x) {}
  operator int() const { return v; }
  int v = 0;
  int read() const { return v; }
};

void sink_double(double d, int def = 42);
void sink_box(Box b);

void f(int i, Box b, int* ptr) {
  [[maybe_unused]] double d = i;
  if (ptr) {}
  sink_double(i);
  sink_box(7);
  [[maybe_unused]] int k = b;
  [[maybe_unused]] Box empty;
}
