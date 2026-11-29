
namespace b1 { struct B1 {}; }
namespace b2 { struct B2 {}; }
namespace b3 { struct B3 {}; }
namespace n1 {
namespace n2 {
struct L1 : b1::B1 {
    struct L2 : b2::B2 {
        struct L3 : b3::B3 {
            enum DeepE { de = 1 };
            enum class DeepScoped { ds = 1 };
            template <class T> struct DeepTpl { T t; };
        };
    };
};
}
}

namespace top_d { struct Top { int t; }; }
namespace left_d { struct Left : virtual top_d::Top { int l; }; }
namespace right_d { struct Right : virtual top_d::Top { int r; }; }
namespace bot_d {
struct Diamond : left_d::Left, right_d::Right { int d; };
struct NVLeft : top_d::Top {};
struct NVRight : top_d::Top {};
struct NVDiamond : NVLeft, NVRight { int x; };
}

n1::n2::L1::L2::L3::DeepE de_v;
n1::n2::L1::L2::L3::DeepScoped ds_v;
n1::n2::L1::L2::L3::DeepTpl<n1::n2::L1::L2> dt_l2;
n1::n2::L1::L2::L3::DeepTpl<int> dt_int;
n1::n2::L1::L2::L3 l3_v;
int bot_d::Diamond::* pm_vdiamond = nullptr;
int bot_d::NVDiamond::* pm_nvdiamond = nullptr;
