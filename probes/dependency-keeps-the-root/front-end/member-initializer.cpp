template <long N> struct number { static constexpr long value = N; };
template <long N> struct scale { static constexpr long value = number<N>::value; };
template <bool B, class T = void> struct when {};
template <class T> struct when<true, T> { using type = T; };
template <class P, class = typename when<P::value != 0>::type> struct reads {};
reads<scale<1000>> x;
