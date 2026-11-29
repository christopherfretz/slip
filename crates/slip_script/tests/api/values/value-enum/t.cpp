enum Color { Red = 0, Green = 7, Neg = -3 };
enum class Mode : unsigned int { Fast = 1, Big = 0xffffffffu };
enum class Wide : unsigned long long { Top = 0x8000000000000000ull };

void sink_c(Color);
void sink_m(Mode);
void sink_w(Wide);

void f() {
  sink_c(Red);
  sink_c(Green);
  sink_c(Neg);
  sink_m(Mode::Fast);
  sink_m(Mode::Big);
  sink_w(Wide::Top);
  sink_w(Wide::Top);
}
