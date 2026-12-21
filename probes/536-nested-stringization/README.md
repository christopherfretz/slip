# Stringizing a call spelled in a replacement list

Parse m.cpp and b.cpp as separate C++20 translation units. Each includes
the same macro definition. Compare with the image that changes the
namespace definition in t.h from old::detail to acme::detail and calls
::acme::detail::take(e) in OUTER. As a control replace b.cpp with a
second ordinary function calling OUTER on an int.

The preprocessor reports both Stringized and Delivered at the original
body tokens. In b.cpp the pattern and specialization share ExprId(3)
for the literal. The digest stream has no array-to-pointer decay for the
pattern and does have it in the int specialization. The dependent
spelling result is a separate observation from the string payload.
