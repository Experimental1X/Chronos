//! Build script staging the self-contained Windows App SDK runtime,
//! customizing the embedded reg-free WinRT manifest with Chronos Navi
//! metadata, and compiling Win32 VersionInfo when `rc.exe` is available.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    windows_reactor_setup::as_self_contained();

    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    customize_manifest(&out_dir);
    compile_version_resource(&out_dir);
}

fn customize_manifest(out_dir: &Path) {
    let manifest_path = out_dir.join("app.manifest");
    let Ok(mut manifest) = fs::read_to_string(&manifest_path) else {
        return;
    };

    // Preserve `windows-reactor-self-contained` marker inside `<description>`
    // while branding the assembly description and identity as Chronos Navi.
    manifest = manifest.replace(
        "<description>windows-reactor-self-contained</description>",
        "<description>Chronos Navi (windows-reactor-self-contained)</description>",
    );

    if let Some(pos) = manifest.find("<assemblyIdentity")
        && let Some(end) = manifest[pos..].find("/>")
    {
        let tag = &manifest[pos..pos + end];
        if !tag.contains("Chronos.Navi")
            && let Some(name_pos) = tag.find("name=\"")
        {
            let start = pos + name_pos + 6;
            if let Some(name_end) = manifest[start..].find('"') {
                manifest.replace_range(start..start + name_end, "Chronos.Navi");
            }
        }
    }

    let _ = fs::write(&manifest_path, manifest);
}

fn compile_version_resource(out_dir: &Path) {
    let rc_path = out_dir.join("chronos_navi.rc");
    let res_path = out_dir.join("chronos_navi.res");
    let rc_content = r#"1 VERSIONINFO
FILEVERSION 0,2,0,0
PRODUCTVERSION 0,2,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Chronos Navi\0"
      VALUE "FileDescription", "Chronos Navi\0"
      VALUE "FileVersion", "0.2.0.0\0"
      VALUE "InternalName", "chronos-navi.exe\0"
      VALUE "OriginalFilename", "chronos-navi.exe\0"
      VALUE "ProductName", "Chronos Navi\0"
      VALUE "ProductVersion", "0.2.0.0\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#;
    if fs::write(&rc_path, rc_content).is_err() {
        return;
    }

    let ok = Command::new("rc.exe")
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .output()
        .is_ok_and(|out| out.status.success());
    if ok && res_path.is_file() {
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    }
}
