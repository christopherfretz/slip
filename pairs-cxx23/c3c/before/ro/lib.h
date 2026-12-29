#pragma once
#if !defined(VEND_USER_CONFIG) && !defined(VEND_NO_USER_CONFIG)
#  define VEND_USER_CONFIG <user.h>
#endif
#ifdef VEND_USER_CONFIG
#  include VEND_USER_CONFIG
#endif
namespace vend { template <class T> struct Box { T t; }; }
