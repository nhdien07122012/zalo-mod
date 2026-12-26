fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    println!("cargo:rerun-if-changed=packaging/windows/zalux-r.rc");
    println!("cargo:rerun-if-changed=assets/zalux.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".to_string());
        let major = std::env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "1".to_string());
        let minor = std::env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "0".to_string());
        let patch = std::env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".to_string());
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string());
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR must be set by Cargo");
        let ico_path = format!("{manifest_dir}/assets/zalux.ico").replace('\\', "/");
        let rc_content = format!(
            "// Auto-generated from Cargo.toml by build.rs\n\
1 ICON \"{ico_path}\"\n\
\n\
1 VERSIONINFO\n\
FILEVERSION {major},{minor},{patch},0\n\
PRODUCTVERSION {major},{minor},{patch},0\n\
FILEFLAGSMASK 0x3fL\n\
FILEFLAGS 0x0L\n\
FILEOS 0x40004L\n\
FILETYPE 0x1L\n\
FILESUBTYPE 0x0L\n\
BEGIN\n\
  BLOCK \"StringFileInfo\"\n\
  BEGIN\n\
    BLOCK \"040904B0\"\n\
    BEGIN\n\
      VALUE \"CompanyName\", \"nhdien07122012/zalo-mod (GPL-3.0)\"\n\
      VALUE \"FileDescription\", \"Zalo\"\n\
      VALUE \"FileVersion\", \"{major}.{minor}.{patch}.0\"\n\
      VALUE \"InternalName\", \"zalux-r\"\n\
      VALUE \"LegalCopyright\", \"GPL-3.0-only (Independent client, not affiliated with VNG)\"\n\
      VALUE \"OriginalFilename\", \"zalux-r.exe\"\n\
      VALUE \"ProductName\", \"Zalo\"\n\
      VALUE \"ProductVersion\", \"{ver}\"\n\
    END\n\
  END\n\
  BLOCK \"VarFileInfo\"\n\
  BEGIN\n\
    VALUE \"Translation\", 0x0409, 1200\n\
  END\n\
END\n"
        );
        let out_rc = std::path::Path::new(&out_dir).join("zalux-r.rc");
        std::fs::write(&out_rc, rc_content).expect("failed to write generated zalux-r.rc");
        embed_resource::compile(&out_rc, embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }

    #[cfg(target_os = "linux")]
    {
        use std::path::Path;
        // On Fedora/RHEL systems without `libxkbcommon-x11-devel`, the runtime shared object
        // `/usr/lib64/libxkbcommon-x11.so.0` is present while the unversioned `.so` linker symlink
        // is missing. Expose a local symlink in `OUT_DIR` so `-lxkbcommon-x11` resolves cleanly
        // without requiring root or modifying system directories.
        let candidates = [
            "/usr/lib64/libxkbcommon-x11.so.0",
            "/usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0",
            "/usr/lib/libxkbcommon-x11.so.0",
        ];
        let has_unversioned = [
            "/usr/lib64/libxkbcommon-x11.so",
            "/usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so",
            "/usr/lib/libxkbcommon-x11.so",
        ]
        .iter()
        .any(|p| Path::new(p).exists());

        if !has_unversioned {
            if let Some(target) = candidates.iter().find(|p| Path::new(p).exists()) {
                if let Ok(out_dir) = std::env::var("OUT_DIR") {
                    let link_path = Path::new(&out_dir).join("libxkbcommon-x11.so");
                    let _ = std::fs::remove_file(&link_path);
                    #[cfg(unix)]
                    if std::os::unix::fs::symlink(target, &link_path).is_ok() {
                        println!("cargo:rustc-link-search=native={out_dir}");
                    }
                }
            }
        }
    }
}
