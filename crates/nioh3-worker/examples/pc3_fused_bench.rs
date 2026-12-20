fn main() -> std::process::ExitCode {
    match nioh3_worker::run_pc3_fused_bench(std::env::args().skip(1)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
