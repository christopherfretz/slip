//! Module files for the tests: Kiln reads only its own.
use std::path::Path;

/// Compiles the interface unit `from` to the module file `to`.
pub fn precompile(standard: &str, options: &[&str], from: &Path, to: &Path) {
    let standard = format!("-std={standard}");
    let mut args = vec![standard.as_str(), "-fclang-compat=19"];
    args.extend(options);
    args.extend(["--precompile", from.to_str().unwrap(), "-o", to.to_str().unwrap()]);
    let args: Vec<String> = args.into_iter().map(str::to_owned).collect();
    let io = kiln_driver::Io {
        stdout: Box::new(std::io::sink()),
        stderr: kiln_driver::SharedWriter::new(std::io::sink()),
        stdin: Box::new(std::io::empty()),
    };
    assert_eq!(kiln_driver::run_as("kiln++", &args, io), 0, "{}", from.display());
}
