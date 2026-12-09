namespace llvm {
template <typename P> struct unit { static const int value; };
template <typename P> const int unit<P>::value = 0;
template <> struct unit<int> { static const int value; };
int f() { return unit<int>::value + unit<long>::value; }
}
