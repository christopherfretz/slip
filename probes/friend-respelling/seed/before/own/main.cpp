#include "module.h"
int main() {
  legacy::Module m;
  legacy::Function f;
  legacy::ListTraits<legacy::Function>().add(&m, &f);
  legacy::Loose l;
  return m.roll() + f.getParent()->size() + l.n; // 12 + 1 + 1
}
