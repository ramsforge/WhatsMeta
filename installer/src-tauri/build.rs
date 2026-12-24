use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

fn main() {
    let payload_dir = Path::new("payload");
    let payload_zip = payload_dir.join("whatsmeta-payload.zip");
    println!("cargo:rerun-if-changed=payload/whatsmeta-payload.zip");

    if !payload_zip.exists() {
        let _ = fs::create_dir_all(payload_dir);
        // Minimal valid empty ZIP EOCD header so `cargo check` compiles before release packing
        let empty_zip: [u8; 22] = [
            0x50, 0x4B, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        if let Ok(mut f) = File::create(&payload_zip) {
            let _ = f.write_all(&empty_zip);
        }
    }

    tauri_build::build();
}
