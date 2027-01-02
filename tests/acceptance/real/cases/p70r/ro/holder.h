#pragma once
#include <cassert>
namespace lib {
template <class T> struct Holder {
    T* p;
    T* operator->() const { assert(p != nullptr); return p; }
};
}
