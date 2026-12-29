//! Packs the finished programs into one compressed file, which the installer carries inside it.
use windows::{Win32::Storage::Compression::*, core::*};

const FILES: [&str; 6] = ["bubble-bar.exe", "bubble-guard.exe", "bubble-tide.exe", "LICENSE.txt", "THIRD-PARTY-LICENSES.txt", "RUST-LIBRARY-NOTICES.html"];

fn main() {
    println!("cargo:rerun-if-env-changed=BUBBLE_FILES");
    println!("cargo:rerun-if-changed=../assets");
    let dir = std::path::PathBuf::from(std::env::var("BUBBLE_FILES").expect("build this with release.py, which sets BUBBLE_FILES to the folder of finished programs"));
    let mut all = vec![];
    for f in FILES {
        let p = dir.join(f);
        println!("cargo:rerun-if-changed={}", p.display());
        let b = std::fs::read(&p).unwrap_or_else(|e| panic!("{f}: {e}"));
        all.extend((f.len() as u32).to_le_bytes());
        all.extend(f.as_bytes());
        all.extend((b.len() as u32).to_le_bytes());
        all.extend(b);
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("files.bin"), squeeze(&all).expect("compress")).unwrap();

    let mut r = winresource::WindowsResource::new();
    r.set_icon("../assets/bubble-bar.ico").set("FileDescription", "Bubble Bar installer").set("ProductName", "Bubble Bar").set("LegalCopyright", "MIT licence");
    // asks for no administrator rights, and for Windows' current kind of buttons, which its message windows need
    r.set_manifest(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
</assembly>"#);
    r.compile().expect("Microsoft's resource compiler, part of the Windows SDK, is needed for the installer");
}

fn squeeze(b: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let mut h = COMPRESSOR_HANDLE::default();
        CreateCompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h)?;
        let mut out = vec![0u8; b.len() + 65536];
        let mut n = 0;
        let r = Compress(h, Some(b.as_ptr().cast()), b.len(), Some(out.as_mut_ptr().cast()), out.len(), &mut n);
        let _ = CloseCompressor(h);
        r?;
        out.truncate(n);
        Ok(out)
    }
}
