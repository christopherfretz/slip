#include "own.h"
#include "dep/b.h"
#include "dep/print.h"
int main() {
  using Printer = FindFirstPrinter<legacy::R, void, StreamPrinter, FallbackPrinter>::type;
  return Printer::value + legacy::one();
}
