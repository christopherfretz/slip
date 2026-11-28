void sink_b(bool);
void sink_i(long long);
void sink_s(const char*);

constexpr char kArr[] = {'x', '\0', 'y', '\0'};

void f() {
  sink_b(true);
  sink_b(false);
  sink_b(2 < 5);

  sink_i(0);
  sink_i(-42);
  sink_i(100 + 23);
  sink_i(-9223372036854775807LL - 1);
  sink_i(9223372036854775807LL);

  sink_s("hello");
  sink_s("");
  sink_s("a\0b");
  sink_s(kArr);
}
