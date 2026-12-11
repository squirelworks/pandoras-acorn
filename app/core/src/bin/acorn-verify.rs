//! acorn-verify <disc-dir>... : verify directory-form discs and print a JSON report.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: acorn-verify <disc.acornbundle>...");
        std::process::exit(2);
    }
    let mut failed = false;
    for a in args {
        let report = match acorn_core::bundle::read_dir(std::path::Path::new(&a)) {
            Ok(fs) => acorn_core::verify(&fs),
            Err(e) => {
                eprintln!("{a}: {e}");
                failed = true;
                continue;
            }
        };
        failed |= !report.ok;
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    }
    std::process::exit(if failed { 1 } else { 0 });
}
