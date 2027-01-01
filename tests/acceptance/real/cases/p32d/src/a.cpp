// p32d: control for p32: the template argument is written (legacy::proj::Writer<Counter>), no deduction.
//
#include <concepts>
namespace legacy::proj {
template <typename S>
concept Sink = requires(S s, int v) { s.put(v); };

template <Sink S>
class Writer {
  public:
    explicit Writer(S& s) : sink_(s) {}
    void write(int v) { sink_.put(v); }
  private:
    S& sink_;
};
}  // namespace legacy::proj

struct Counter { int n = 0; void put(int v) { n += v; } };

int main() {
    Counter c;
    legacy::proj::Writer<Counter> w(c);
    w.write(1);
    return c.n == 1 ? 0 : 1;
}
