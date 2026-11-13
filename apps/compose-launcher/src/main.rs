use std::{env, path::PathBuf, process::Command};

fn main() {
    let java_home = env::var_os("JAVA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Java\jdk-21"));
    let java = java_home.join("bin/java.exe");
    let distribution = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../compose/build/install/benchmark-compose/lib/*");
    let result = Command::new(java)
        .arg("-Dfile.encoding=UTF-8")
        .arg("-Xms256m")
        .arg("-Xmx2048m")
        .arg("-cp")
        .arg(distribution)
        .arg("BenchmarkKt")
        .args(env::args_os().skip(1))
        .status();
    match result {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("failed to launch Compose JVM: {error}");
            std::process::exit(1);
        }
    }
}
