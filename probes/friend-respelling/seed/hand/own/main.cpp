#include "module.h"
int main() {
  legacy::Module m;
  acme::Function f;
  acme::ListTraits<acme::Function>().add(&m, &f);
  acme::Loose l;
  return m.roll() + f.getParent()->size() + l.n; // 12 + 1 + 1
}
