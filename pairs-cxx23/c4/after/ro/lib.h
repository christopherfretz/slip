#pragma once
namespace vend {
template <class T> struct Opt {
  alignas(T) unsigned char buf[sizeof(T)];
  T& ref() { return *reinterpret_cast<T*>(buf); }
  void destroy_impl() { ref().T::~T(); }
};
template <class T> struct Box { T t; };
}
