#include "own.h"
#include "dep/b.h"
#include "dep/print.h"
int main() {
  using Printer = FindFirstPrinter<acme::R, void, StreamPrinter, FallbackPrinter>::type;
  return Printer::value + acme::one();
}
