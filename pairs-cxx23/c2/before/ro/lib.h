#pragma once
namespace acme { namespace vend {            // the read-only foundation library declares into the to-namespace
template <class T, class D> struct Rep { virtual ~Rep() {} void release(); };
template <class T, class D> void Rep<T, D>::release() { this->Rep<T, D>::~Rep(); }
template <class T> struct Box { T t; };
} }
