
namespace ptr_ns { struct P {}; }
namespace arr_ns { struct A {}; }
namespace ret_ns { struct R {}; }
namespace par_ns { struct Q {}; }
namespace mem_ns { struct M {}; }
namespace fld_ns { struct F {}; }

ptr_ns::P* p_v;
arr_ns::A a_v[4];
ret_ns::R (*fn_v)(par_ns::Q&);
fld_ns::F mem_ns::M::* mp_v;
