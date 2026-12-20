//! CLI runner for `nexus-benchmark`.

#![deny(unsafe_op_in_unsafe_fn)]

use std::env;
use std::process::{Command, ExitCode};
use std::time::Duration;

use nexus_benchmark::{ReadinessSignal, measure_launch, measure_pid};

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  nexus-benchmark --pid <pid> --duration <seconds>");
    eprintln!("  nexus-benchmark --launch <exe> --runs <n>");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 5 {
        print_usage();
        return ExitCode::FAILURE;
    }

    match args[1].as_str() {
        "--pid" => {
            let pid: u32 = match args[2].parse() {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("invalid pid: {e}");
                    return ExitCode::FAILURE;
                }
            };
            if args[3] != "--duration" {
                print_usage();
                return ExitCode::FAILURE;
            }
            let secs: f64 = match args[4].parse() {
                Ok(v) if v > 0.0 => v,
                _ => {
                    eprintln!("invalid duration");
                    return ExitCode::FAILURE;
                }
            };
            let duration = Duration::from_secs_f64(secs);
            let interval = Duration::from_millis(250).min(duration);
            match measure_pid(pid, duration, interval) {
                Ok(metrics) => print_json(&metrics),
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "--launch" => {
            let exe = &args[2];
            if args[3] != "--runs" {
                print_usage();
                return ExitCode::FAILURE;
            }
            let runs: usize = match args[4].parse() {
                Ok(v) if v > 0 => v,
                _ => {
                    eprintln!("invalid runs count");
                    return ExitCode::FAILURE;
                }
            };
            let cmd = Command::new(exe);
            match measure_launch(
                &cmd,
                ReadinessSignal::ProcessIdle(Some(Duration::from_secs(10))),
                runs,
            ) {
                Ok(metrics) => print_json(&metrics),
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            print_usage();
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "json")]
fn print_json<T: serde::Serialize>(val: &T) -> ExitCode {
    match serde_json::to_string_pretty(val) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("failed to serialize JSON: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "json"))]
fn print_json<T: std::fmt::Debug>(val: &T) -> ExitCode {
    println!("{val:#?}");
    ExitCode::SUCCESS
}
