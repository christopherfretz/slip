// p32c: p32 with the class template argument deduction inside legacy::proj.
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

struct Counter { int n = 0; void put(int v) { n += v; } };

int run() {
    Counter c;
    Writer w(c);
    w.write(1);
    return c.n == 1 ? 0 : 1;
}
}  // namespace legacy::proj

int main() { return legacy::proj::run(); }
