use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTC");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let output = Command::new(rustc)
        .arg("-vV")
        .output()
        .expect("failed to query rustc -vV");
    let version = String::from_utf8_lossy(&output.stdout);
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in version.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
    println!("cargo:rustc-env=SWC_NEXT_RUSTC_HASH={hash}");
}
