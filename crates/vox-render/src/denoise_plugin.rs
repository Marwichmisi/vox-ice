//! OIDN plugin interface (REA `docs/reverse/08-rea-iso2d.md` §4).
//!
//! The reference dynamically loads `<plugin_dir>/intel_oidn.dll`
//! and calls its single export `denoise` with the 7-argument
//! MS-x64 signature
//! `int denoise(int w, int h, const float* color_in, NULL, NULL,
//! float* color_out, const char* mode /* "" */)` over tightly
//! packed RGB f32 buffers; a nonzero return means success. The
//! plugin is not shipped with the reference either (its `plugin/`
//! directory is empty), so callers fall back to the built-in
//! bilateral approximation when no compatible library is present.
//!
//! Trust model matches the reference: only a library the user
//! explicitly places in the plugin directory (or names) is loaded.

use std::path::{Path, PathBuf};

/// The reference plugin entry point signature (§4.2).
type DenoiseFn = unsafe extern "C" fn(
    i32,
    i32,
    *const f32,
    *const std::ffi::c_void,
    *const std::ffi::c_void,
    *mut f32,
    *const i8,
) -> i32;

/// Plugin directory: `$VOX_ICE_PLUGIN_DIR`, else `./plugin`.
pub fn plugin_dir() -> PathBuf {
    std::env::var_os("VOX_ICE_PLUGIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("plugin"))
}

/// Resolve a plugin file under `dir`: tries `name` verbatim, then
/// `name.so`, then `name.dll` (the reference appends an extension
/// when the given name has none). Returns the first existing file.
pub fn resolve_plugin(dir: &Path, name: &str) -> Option<PathBuf> {
    let candidates = [
        dir.join(name),
        dir.join(format!("{name}.so")),
        dir.join(format!("{name}.dll")),
        dir.join(format!("{name}.dylib")),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// Run the OIDN plugin at `path` over linear HDR RGBA samples:
/// RGB channels are denoised in place-copy (alpha preserved).
/// Returns false when the library/symbol is missing or reports
/// failure (caller keeps the input).
pub fn denoise_oidn(hdr: &mut [[f32; 4]], width: u32, height: u32, path: &Path) -> bool {
    if width == 0 || height == 0 || hdr.len() != (width * height) as usize {
        return false;
    }
    // SAFETY: `path` is a library the user installed in the plugin
    // directory; both buffers are tightly packed RGB f32 of exactly
    // width*height*3 elements and stay alive for the call.
    unsafe {
        let Ok(lib) = libloading::Library::new(path) else {
            return false;
        };
        let func: libloading::Symbol<DenoiseFn> = match lib.get(b"denoise\0") {
            Ok(f) => f,
            Err(_) => return false,
        };
        let mut inp = Vec::with_capacity(hdr.len() * 3);
        for px in hdr.iter() {
            inp.extend_from_slice(&px[..3]);
        }
        let mut out = inp.clone();
        let mode = b"\0";
        let rc = func(
            width as i32,
            height as i32,
            inp.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            out.as_mut_ptr(),
            mode.as_ptr() as *const i8,
        );
        if rc == 0 {
            return false;
        }
        for (px, rgb) in hdr.iter_mut().zip(out.as_chunks::<3>().0) {
            px[0] = rgb[0];
            px[1] = rgb[1];
            px[2] = rgb[2];
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_prefers_existing_candidate() {
        let dir = std::env::temp_dir().join("vox-ice-plugin-test");
        let _ = std::fs::create_dir_all(&dir);
        let so = dir.join("intel_oidn.so");
        let _ = std::fs::write(&so, b"not a real library");
        assert_eq!(resolve_plugin(&dir, "intel_oidn"), Some(so.clone()));
        assert_eq!(resolve_plugin(&dir, "intel_oidn.so"), Some(so));
        assert_eq!(resolve_plugin(&dir, "missing_plugin_xyz"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn denoise_rejects_garbage_library() {
        let dir = std::env::temp_dir().join("vox-ice-plugin-test");
        let _ = std::fs::create_dir_all(&dir);
        let bad = dir.join("bad.so");
        let _ = std::fs::write(&bad, b"this is not an ELF file");
        let mut px = vec![[0.5f32; 4]; 4];
        assert!(!denoise_oidn(&mut px, 2, 2, &bad));
        assert!(!denoise_oidn(&mut px, 2, 2, &dir.join("absent.so")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
