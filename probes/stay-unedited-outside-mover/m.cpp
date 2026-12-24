#include "h.h"

int main() {
  legacy::C a(3), b(5);
  return legacy::operator+(a, b) + legacy::operator+(b, a);
}
