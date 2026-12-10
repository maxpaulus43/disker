#[cfg(windows)]
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="maxpaulus43.Disker" version="1.0.0.0"/>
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
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=assets/disker.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon_with_id("assets/disker.ico", "1");
    resource.set("ProductName", "Disker");
    resource.set("FileDescription", "Disker");
    resource.set("LegalCopyright", "Copyright (c) 2026 maxpaulus43. MIT License.");
    resource.set_manifest(MANIFEST);
    resource.compile().expect("the icon and version resource must compile");
}

#[cfg(not(windows))]
fn main() {}
