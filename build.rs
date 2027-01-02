fn main() {
    // Passkeys: old versions of Windows have no webauthn.dll, and must still start termshare.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/DELAYLOAD:webauthn.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
    }
    tauri_build::build();
}
