struct Pair {
  int a;
  int b;
};

void sink_i(long long);
void sink_s(const char*);
void sink_d(double);
void sink_p(Pair);

void f() {
  sink_i(1);
  sink_i(1 + 0);
  sink_i(2);

  sink_s("hi");
  sink_s("hi");
  sink_s("ho");

  sink_d(1.5);
  sink_d(1.5);
  sink_d(2.5);

  sink_p(Pair{1, 2});
  sink_p(Pair{1, 2});
  sink_p(Pair{1, 3});
}
