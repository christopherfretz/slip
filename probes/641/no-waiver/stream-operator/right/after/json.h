namespace mason { namespace json { struct Value { int k; template <class T, class = std::enable_if_t<std::is_integral_v<T> && std::is_unsigned_v<T> && sizeof(T) == 8>, bool = false> Value(T) : k(1) { } };
inline llvm::raw_ostream &operator<<(llvm::raw_ostream &OS, const Value &) { OS.n = 50; return OS; } } }
