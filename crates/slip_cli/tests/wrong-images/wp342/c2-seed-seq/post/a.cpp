#include <random>

namespace acme {
inline unsigned draw(unsigned seed) {
  std::seed_seq seq{seed};
  std::mt19937 engine(seq);
  return static_cast<unsigned>(engine() & 1u);
}
} // namespace acme

int main() { return static_cast<int>(acme::draw(7)); }
