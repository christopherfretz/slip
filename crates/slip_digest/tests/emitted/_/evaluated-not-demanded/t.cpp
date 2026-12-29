#include "side.h"
// WP-903: Kiln finds a value for each initialiser below, and g++ runs `pick`
// at start-up: it gives up a loop of more than 262144 turns. Such a value
// takes the mark away only where the program demands a constant (`constexpr`,
// `constinit`, a `const` integral member initialised in its class).
constexpr int pick(int v) { for (int i = 0; i < 300000; ++i) {} return v; }
constexpr int one() { return 1; }
struct P { constexpr P(int v) : v(v) {} int v; };
template <class T> struct Tr {
  static int member;
  static const int constant;
  static inline int in_class = pick(1);
  static thread_local int thread;
  static P array[2];
  static constexpr int demanded = one();
  static constinit int initialised;
  static const int integral = one();
};
template <class T> int Tr<T>::member = pick(1);
template <class T> const int Tr<T>::constant = pick(1);
template <class T> thread_local int Tr<T>::thread = pick(1);
template <class T> P Tr<T>::array[2] = {1, 2};
template <class T> constinit int Tr<T>::initialised = one();
template <class T> int variable = pick(1);
template <class T> int local() { static int v = pick(1); return v; }
#ifndef B
template <class T> auto use() {
  (void)&Tr<T>::member; (void)&Tr<T>::constant; (void)&Tr<T>::in_class;
  (void)&Tr<T>::thread; (void)&Tr<T>::array; (void)&Tr<T>::demanded;
  (void)&Tr<T>::initialised; (void)&Tr<T>::integral; (void)&variable<T>;
  return local<T>();
}
#endif
unsigned long n = sizeof(int);
#ifndef B
decltype(use<int>()) *p;
#endif
