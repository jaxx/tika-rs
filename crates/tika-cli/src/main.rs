// SPDX-License-Identifier: Apache-2.0

//! The `tika-rs` binary: `java -jar tika-app.jar` as a native program.

use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let result = tika_cli::main(&args, &mut out, Box::new(io::stdin()));
    let _ = out.flush();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            // what the JVM prints for an exception thrown out of main()
            eprintln!("Exception in thread \"main\" {}", e.java_to_string());
            ExitCode::FAILURE
        }
    }
}
