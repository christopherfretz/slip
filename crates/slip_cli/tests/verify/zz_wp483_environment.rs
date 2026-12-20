//! Review probe (WP-483): the front end reads the worker's environment
//! (`KILN_RESOURCE_DIR` selects Kiln's builtin headers, and so where the
//! lookups of `<stddef.h>` lead). A pre-image unit reused after that
//! environment changed must give what the ordinary parse gives.

use std::path::Path;

use slip_exec::pool::{self, JobExtra, Options, WorkerCommand};
use slip_exec::store::{Access, Store};
use slip_exec::worker::{ImageIdentity, Post, PostImage};
use slip_exec::{admission::Config, jobserver::Pool, process::ProcSampler};
use slip_model::declared::Declared;
use slip_model::{Digest, Shard, VerifyWork};

use super::{Fixture, SLIP};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn summary(shard: &Shard) -> String {
    let v = shard.verdict.as_ref().unwrap();
    format!("{:?} total={} reason={:?}", v.kind, v.total, v.reason)
}

#[test]
fn zz_wp483_resource_dir_change_after_a_warm_pre_image() {
    use std::os::unix::fs::MetadataExt;
    let f = Fixture::new("zz483-resdir");
    f.both("a.h", "#pragma once\n#include <stddef.h>\nint h(int);\nint h(char);\n");
    let pre = "#include \"a.h\"\nsize_t z = sizeof(int);\nint f0() { return h(1); }\n";
    f.both("u0.cpp", pre);
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    let store = Store::open(&f.path("store"), Access::Shared).unwrap();
    let declared = store.publish_declared(&Declared::none().to_bytes()).unwrap();
    let roots = PostImage::Tree(vec![(
        f.path("s").into_os_string().into_encoded_bytes(),
        f.path("post").into_os_string().into_encoded_bytes(),
    )]);
    let extra =
        JobExtra { post: Some(Post { pre: 0, declared, image: roots }), ..JobExtra::default() };
    let meta = std::fs::metadata(SLIP).unwrap();
    let digest = slip_model::hash::content_digest(&std::fs::read(SLIP).unwrap());
    let image = ImageIdentity { dev: meta.dev(), ino: meta.ino(), digest };
    // The worker runs in the environment `resource` names: none (the
    // process's), or `KILN_RESOURCE_DIR` set through env(1).
    let resource_env = std::cell::RefCell::new(None::<std::path::PathBuf>);
    let worker = || {
        let mut args: Vec<std::ffi::OsString> = Vec::new();
        let program: std::ffi::OsString = match &*resource_env.borrow() {
            None => SLIP.into(),
            Some(dir) => {
                let mut set = std::ffi::OsString::from("KILN_RESOURCE_DIR=");
                set.push(dir);
                args.push(set);
                args.push(SLIP.into());
                "/usr/bin/env".into()
            }
        };
        for a in ["__worker", "--worker-jobs", "1", "--worker-stack", "67108864"] {
            args.push(a.into());
        }
        WorkerCommand { program: program.into(), args, env_remove: vec![] }
    };
    let observers = f.plan(&plan).observers;
    let o = observers[0].id;
    let send = |hint: Option<ImageIdentity>| -> (Shard, VerifyWork) {
        let mut options = Options::new(1, Config::with_budget(0));
        options.image_identity = hint;
        let summary = pool::run_with(
            &store,
            &Digest::from_hex(&plan).unwrap(),
            &observers[..1],
            slip_model::Phase::Verify,
            0,
            &extra,
            &worker(),
            &options,
            &Pool::none().with_jobs(1),
            &ProcSampler,
        )
        .unwrap();
        let work = summary.run.jobs.last().unwrap().verify.unwrap();
        (f.shard(&plan, "verify", 0, &o).0, work)
    };
    f.write("post/u0.cpp", &pre.replace("h(1)", "h('1')"));
    let cold = send(Some(image));
    assert!(!cold.1.pre_cached);
    let warm = send(Some(image));
    assert!(warm.1.pre_cached, "the control must reuse the pre-image");
    assert_eq!(cold.0.to_bytes(), warm.0.to_bytes());
    eprintln!("env A, cold: {} ; warm: {}", summary(&cold.0), summary(&warm.0));

    // The same builtin headers, byte for byte, at another directory.
    let resource = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kiln/resource");
    let moved = f.path("resource-copy");
    copy_dir(&resource, &moved);
    *resource_env.borrow_mut() = Some(moved.clone());
    let ordinary = send(None);
    let reused = send(Some(image));
    eprintln!("env B, ordinary parse (no reuse): {} {:?}", summary(&ordinary.0), ordinary.1);
    eprintln!("env B, with reuse: {} {:?}", summary(&reused.0), reused.1);
    assert_eq!(
        summary(&ordinary.0),
        summary(&reused.0),
        "a pre-image reused after KILN_RESOURCE_DIR changed answers differently from a fresh parse"
    );
    assert!(!reused.1.pre_cached, "the environment the front end read is not in the key");
}
