using UQ = __typeof_unqual__(_Atomic int);
static_assert(__is_same(UQ, int));
using UQAS = __typeof_unqual__(__attribute__((address_space(1))) int);
static_assert(__is_same(UQAS, int));
_Atomic int ai;
using UQE = __typeof_unqual__(ai);
static_assert(__is_same(UQE, int));
