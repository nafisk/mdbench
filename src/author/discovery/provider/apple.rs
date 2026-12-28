//! Fixed local system model. No process, external endpoint or plugin loading.
use super::*;

pub(super) const MODEL: &str = "Apple SystemLanguageModel.default (on device)";

pub const ENABLED: bool = cfg!(all(
    feature = "on-device",
    target_os = "macos",
    target_arch = "aarch64"
));

#[cfg(not(all(feature = "on-device", target_os = "macos", target_arch = "aarch64")))]
pub(super) fn generate(_: &str, _: &str, _: Stage, _: &AtomicBool) -> Result<Vec<u8>> {
    Err(Problem::invalid(
        "model",
        "Build with --features on-device on Apple Silicon with macOS 26 or later.",
    ))
}

#[cfg(all(feature = "on-device", target_os = "macos", target_arch = "aarch64"))]
pub(super) fn generate(
    instructions: &str,
    input: &str,
    stage: Stage,
    stop: &AtomicBool,
) -> Result<Vec<u8>> {
    use std::ffi::{CString, c_char};
    unsafe extern "C" {
        fn mdbench_generate(
            policy: *const c_char,
            input: *const c_char,
            stage: u8,
            buffer: *mut u8,
            capacity: usize,
            stopped: extern "C" fn(&AtomicBool) -> bool,
            context: &AtomicBool,
        ) -> isize;
    }
    extern "C" fn stopped(flag: &AtomicBool) -> bool {
        flag.load(Ordering::Acquire)
    }
    let instructions = CString::new(instructions).map_err(|_| input::Error::InvalidText)?;
    let input = CString::new(input).map_err(|_| input::Error::InvalidText)?;
    let mut result = vec![0; 65536];
    // The synchronous Swift bridge copies both strings before launching a task.
    // It only touches the flag and bounded output on the calling thread.
    let n = unsafe {
        mdbench_generate(
            instructions.as_ptr(),
            input.as_ptr(),
            stage as u8,
            result.as_mut_ptr(),
            result.len(),
            stopped,
            stop,
        )
    };
    match n {
        -1 => Err(Problem::invalid(
            "model",
            "The Apple on-device model is unavailable. Check Apple Intelligence or choose a recorded pack.",
        )),
        -2 => Err(cancelled()),
        -5 => Err(Problem::invalid(
            "context",
            "The skill and response exceed the local model's context. Shorten the input.",
        )),
        -6 => Err(Problem::invalid(
            "declined",
            "The on-device model declined this request.",
        )),
        -7 => Err(Problem::failed(
            "The local model reached its request limit. Try later.",
        )),
        -8 => Err(invalid()),
        -3 => Err(Problem::failed("The on-device model timed out.")),
        n if n > 0 && n as usize <= result.len() => {
            result.truncate(n as usize);
            Ok(result)
        }
        -4 => Err(Problem {
            code: "generation",
            message: "The on-device model could not finish this request.".into(),
            status: Status::Failed,
        }),
        _ => Err(invalid()),
    }
}
