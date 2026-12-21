//! A warm pre-image must agree with a fresh parse in the worker's
//! actual environment, even when the command and recorded files agree.

use std::ffi::OsString;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use slip_exec::pool::{self, JobExtra, Options, WorkerCommand};
use slip_exec::store::{Access, Store};
use slip_exec::worker::{ImageIdentity, Post, PostImage};
use slip_exec::{admission::Config, jobserver::Pool, process::ProcSampler};
use slip_model::declared::Declared;
use slip_model::{Digest, Shard, VerifyWork};

use super::{Fixture, SLIP, VerdictKind};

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

#[test]
fn wp483_environment_change_after_a_warm_pre_image() {
    let f = Fixture::new("wp483-env");
    f.both("a.h", "#pragma once\n#include <stddef.h>\nint h(int);\nint h(char);\n");
    let pre = "#include \"a.h\"\nsize_t z = sizeof(int);\nint f0() { return h(1); }\n";
    f.both("u0.cpp", pre);
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    let store = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    store.enable_verify_pre().unwrap();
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
    let observers = f.plan(&plan).observers;
    let send = |env: &[OsString], hint: Option<ImageIdentity>| -> (Shard, VerifyWork) {
        let mut args = env.to_vec();
        args.extend(
            [SLIP, "__worker", "--worker-jobs", "1", "--worker-stack", "67108864"]
                .map(OsString::from),
        );
        let worker = WorkerCommand {
            program: "/usr/bin/env".into(),
            args,
            env_remove: vec!["SLIP_TEST_UNRELATED".into()],
        };
        let mut options = Options::new(1, Config::with_budget(0));
        options.image_identity = hint;
        let summary = pool::run_with(
            &store,
            &Digest::from_hex(&plan).unwrap(),
            &observers,
            slip_model::Phase::Verify,
            0,
            &extra,
            &worker,
            &options,
            &Pool::none().with_jobs(1),
            &ProcSampler,
        )
        .unwrap();
        let work = summary.run.jobs.last().unwrap().verify.unwrap();
        (f.shard(&plan, "verify", 0, &observers[0].id).0, work)
    };
    f.write("post/u0.cpp", &pre.replace("h(1)", "h('1')"));
    let initial = [OsString::from("SLIP_TEST_UNRELATED=one")];
    let cold = send(&initial, Some(image));
    assert!(!cold.1.pre_cached);
    assert_eq!(cold.0.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    let warm = send(&initial, Some(image));
    assert!(warm.1.pre_cached);
    assert_eq!(cold.0.to_bytes(), warm.0.to_bytes());

    // Same builtin headers, byte for byte, at another directory. The
    // old files are still present, so checking them alone misses G2.
    let resource = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kiln/resource");
    let moved = f.path("resource-copy");
    copy_dir(&resource, &moved);
    let mut set = OsString::from("KILN_RESOURCE_DIR=");
    set.push(moved);
    let changed = [initial[0].clone(), set];
    let ordinary = send(&changed, None);
    let reused = send(&changed, Some(image));
    let verdict = ordinary.0.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Unverifiable);
    assert!(verdict.reason.contains("changed since the map phase"));
    assert_eq!(ordinary.0.to_bytes(), reused.0.to_bytes());
    assert!(!reused.1.pre_cached);
    assert_eq!(reused.1.frontend_runs, 2);

    // Even an unrelated variable changes the key. Empty and absent
    // must remain distinct. Each new environment then warms normally.
    for env in [vec!["SLIP_TEST_UNRELATED=two".into()], vec!["SLIP_TEST_UNRELATED=".into()], vec![]]
    {
        let (shard, work) = send(&env, Some(image));
        assert!(!work.pre_cached, "{env:?}");
        assert_eq!(shard.to_bytes(), cold.0.to_bytes());
        assert!(send(&env, Some(image)).1.pre_cached);
    }
}
