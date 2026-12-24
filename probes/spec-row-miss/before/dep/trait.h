#pragma once
template <class R> struct Trait {
  struct No { char a[2]; };
  template <class T, class U> static No pick(T U::*);
  struct Base { int name; };
  template <class T> struct Join : Base, T {};
  template <class T> static decltype(pick(&Join<T>::name)) test(int);
  template <class T> static char test(...);
  static constexpr int value = sizeof(test<R>(0));
};
struct Has { int name; };
