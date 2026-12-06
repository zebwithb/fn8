//! The tests of this crate delay-load `sherpa-onnx-c-api.dll`. A test program lives in a
//! build folder without the DLLs, so Windows would take the `onnxruntime.dll` of `System32`
//! (Windows ML, an other version) for the import of sherpa-onnx at the start. With the delay,
//! `runtime::prepare` loads both DLLs by their full path before the first call.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Only the programs of this package (its unit tests) take these link arguments; a
    // dependent program such as `fn8-ui.exe` imports the DLLs at its start from its own folder.
    println!("cargo:rustc-link-arg=/DELAYLOAD:sherpa-onnx-c-api.dll");
    println!("cargo:rustc-link-arg=delayimp.lib");
}
