namespace legacy {
template <class T> struct Trait {};
enum class Bits { First = 1 };
}

#define SPECIALIZE(T) template <> struct legacy::Trait<T> {};
SPECIALIZE(legacy::Bits)
