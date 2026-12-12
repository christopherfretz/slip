template <bool Valid, class T> struct enable { using type = T; };
template <class T> struct is_char { static constexpr bool value = true; };
template <class T> typename enable<is_char<T>::value, int>::type read(T);

template <class C> struct S {
    template <class T> friend typename enable<is_char<T>::value, int>::type read(T);
};
S<int> s;
