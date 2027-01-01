#pragma once
namespace legacy::proj::greens {
struct Base { enum Result { OK = 0 }; };
}
#define DEFINE_HANDLERS(P)                                    \
legacy::proj::greens::Base::Result handle##P()                \
{                                                             \
    return P().run();                                         \
}
