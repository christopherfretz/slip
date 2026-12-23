namespace std { struct strong_ordering { int v; static const strong_ordering equal, less, greater; friend constexpr bool operator==(strong_ordering, int) { return true; } friend constexpr bool operator<(strong_ordering, int) { return false; } }; inline constexpr strong_ordering strong_ordering::equal{0}, strong_ordering::less{-1}, strong_ordering::greater{1}; }
template<class T> concept C = sizeof(T) > 0;
template<class T> struct W { T v; std::strong_ordering operator<=>(const W&) const requires C<T> = default; };
bool e = W<int>{1} == W<int>{1};
