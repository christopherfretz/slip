#pragma once
#include <ostream>
#include <utility>
struct StreamPrinter {
  static constexpr int value = 1;
  template <typename T, typename = decltype((void)(std::declval<std::ostream &>() << std::declval<const T &>()))>
  static void PrintValue(const T &value, std::ostream *os) { *os << value; }
};
struct FallbackPrinter {
  static constexpr int value = 2;
  template <typename T>
  static void PrintValue(const T &, std::ostream *) {}
};
template <typename T, typename E, typename Printer, typename... Printers>
struct FindFirstPrinter : FindFirstPrinter<T, E, Printers...> {};
template <typename T, typename Printer, typename... Printers>
struct FindFirstPrinter<T, decltype(Printer::PrintValue(std::declval<const T &>(), nullptr)), Printer, Printers...> {
  using type = Printer;
};
