#include <random>

namespace legacy {
inline unsigned draw(unsigned seed) {
  std::seed_seq seq{seed};
  std::mt19937 engine(seq);
  return static_cast<unsigned>(engine() & 1u);
}
} // namespace legacy

int main() { return static_cast<int>(legacy::draw(7)); }
