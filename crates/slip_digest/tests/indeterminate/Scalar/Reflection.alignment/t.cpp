// std: c++26
// A reflected aligned typedef is still unsupported as a value.
typedef int Aligned __attribute__((aligned(16)));
template <auto V> struct Holder;
Holder<^^Aligned> *value;
