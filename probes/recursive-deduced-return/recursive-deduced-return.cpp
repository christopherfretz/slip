// Valid C++17 to C++26: g++ 13, 14, 16.1 and clang 19 accept this file, and
// calls of dup(1) and dup(char(1)). The front end rejects it at line 8:
//   function 'dup' with deduced return type cannot be used before it is defined
// The call stands in a branch that is discarded for the only type it deduces.
// Reduced from libstdc++ 16.1, <simd> (bits/simd_x86.h, __duplicate_each_bit).
template <class T> constexpr auto dup(T x) {
  if constexpr (sizeof(x) == 4) return 3;
  else return dup(unsigned(x));
}
int main() { return dup(1) + dup(char(1)) - 6; }
