#include <cstring>
#include <utility>
#include <vector>

namespace legacy::proj {
struct Cmp {
    struct Field {
        int meta;
        long value;
        friend bool operator==(const Field& l, const Field& r)
        {
            return l.meta == r.meta && std::memcmp(&l.value, &r.value, sizeof l.value) == 0;
        }
    };
    using Diff = std::pair<Field, Field>;
    static bool isEqual(const char* a, const char* b);
    static std::vector<Diff> diffs(const char* a, const char* b);
};
}
