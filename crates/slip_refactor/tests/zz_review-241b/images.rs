//! review-241b Q2 probe (not for merge): dump the converged pre and post images of the
//! three `relocate_render.p1` pins WP-241 removed (Kiln WP-4018), for clang 19.
use super::*;

fn dump(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) {
    let done = converge(tag, files, obs, policy);
    let out = std::path::Path::new("/Volumes/AgentWork/slip-helper/.build/review-241/b/images").join(tag);
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(&done, rel, pre, marks);
        for (side, text) in [("pre", pre.as_str()), ("post", post.as_str())] {
            let p = out.join(side).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }
    eprintln!("zz241b {tag}: {}", done.summary());
}

#[test]
fn zz_review_241b_dump_wp4018_images() {
    // c2v_friend_spec_owned_stay_class (the c2v loop's owned case, `stay legacy::FS`).
    let h = "namespace legacy {\n\
             template <class U> constexpr int fsp(U u) { return u.p; }\n\
             template <class T> struct FS { friend constexpr int $(fsp|legacy::fsp)<>(FS); private: int p = 10; };\n\
             struct Other {};\n}\n";
    let c = "#include \"h.h\"\nstatic_assert($(legacy::fsp)($(legacy::FS)<int>{}) == 10);\n$(legacy::Other) go;\n";
    dump("c2v_friend_spec_owned_stay_class", &[("h.h", h), ("c.cpp", c)], &one("c.cpp"), "stay legacy::FS\n");
    // wp232b_friend_split.
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { return u.p; }\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::C){}) == 1);\n";
    dump("wp232b_friend_split", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::C\n");
    // wp232r_var_friend_fn_stays.
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::C){}) == 1);\n";
    dump("wp232r_var_friend_fn_stays", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::g\n");
}
