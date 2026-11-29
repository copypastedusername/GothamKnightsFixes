// Embeds a Windows manifest: common controls v6 (native look) and per-monitor DPI awareness.
use embed_manifest::manifest::DpiAwareness;
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest(
            new_manifest("GothamKnightsFixes.Setup").dpi_awareness(DpiAwareness::PerMonitorV2),
        )
        .expect("unable to embed manifest");
    }
    // the payload is produced by build_release.py; rebuild when it changes
    println!("cargo:rerun-if-changed=../build/payload.zip");
    println!("cargo:rerun-if-changed=build.rs");
}
