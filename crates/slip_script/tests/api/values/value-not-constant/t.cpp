int g = 5;
int runtime_fn(int x);
void sink(int);

void f(int p) {
  sink(p);
  sink(g);
  sink(p + 1);
  sink(runtime_fn(3));
}
