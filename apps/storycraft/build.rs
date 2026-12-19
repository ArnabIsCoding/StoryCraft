//! Windows only: embed the app icon, version info (VERSIONINFO), and application manifest
//! (`asInvoker`) into `storycraft.exe`, so Windows Explorer, SmartScreen, and antivirus scanners
//! see proper PE metadata instead of an anonymous console binary.
//!
//! On every other target this does nothing. A missing resource compiler is a warning so a
//! cross-compile from macOS or Linux still links, unless `SCRIPTCRAFT_REQUIRE_WINRES=1` turns it
//! into an error (set in Windows release builds).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="StoryCraft.App" type="win32"/>
  <description>StoryCraft screenwriting application</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/StoryCraft.ico");
    println!("cargo:rerun-if-env-changed=SCRIPTCRAFT_REQUIRE_WINRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/StoryCraft.ico")
        .set("ProductName", "StoryCraft")
        .set("FileDescription", "StoryCraft screenwriting application")
        .set("CompanyName", "StoryCraft Contributors")
        .set("LegalCopyright", "Copyright (c) StoryCraft Contributors. MIT OR Apache-2.0.")
        .set("OriginalFilename", "storycraft.exe")
        .set("InternalName", "storycraft")
        .set_manifest(MANIFEST);

    if let Err(e) = res.compile() {
        if std::env::var_os("SCRIPTCRAFT_REQUIRE_WINRES").is_some() {
            eprintln!("embedding Windows resources failed: {e}");
            std::process::exit(1);
        }
        println!("cargo:warning=storycraft.exe built without icon/version resources: {e}");
    }
}
