#pragma once
namespace legacy {
class Module;
}
namespace acme {
class Function;
template <class T> struct Parent {};
template <> struct Parent<Function> { using type = ::legacy::Module; };
// The list traits: reads the private lists of the owner and the private link of the node.
template <class T> class ListTraits {
  using Owner = typename Parent<T>::type;

public:
  void add(Owner *o, T *t) {
    t->parent = o;
    o->functions += 1;
  }
};
} // namespace acme
