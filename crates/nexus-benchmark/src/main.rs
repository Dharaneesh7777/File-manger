//! CLI runner for `nexus-benchmark`.

#![deny(unsafe_op_in_unsafe_fn)]

use std::env;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::Duration;

use nexus_benchmark::dataset::{
    DatasetCreateOutcome, DatasetPreset, create_dataset, verify_dataset,
};
use nexus_benchmark::{ReadinessSignal, measure_launch, measure_launch_with_runs, measure_pid};

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  nexus-benchmark --pid <pid> --duration <seconds> [--interval-ms <ms>]");
    eprintln!("  nexus-benchmark --launch <exe> --runs <n>");
    eprintln!(
        "  nexus-benchmark --launch-window <exe> [--arg <arg>] --class <class_name> --runs <n>"
    );
    eprintln!(
        "  nexus-benchmark dataset create --name <small_100k|mixed_10k|large_files> --seed <u64> --root <path>"
    );
    eprintln!("  nexus-benchmark dataset verify --root <path>");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        return ExitCode::FAILURE;
    }

    match args[1].as_str() {
        "dataset" => handle_dataset(&args[2..]),
        "--pid" if args.len() >= 5 => {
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
            let mut interval_ms: u64 = 250;
            if args.len() >= 7 && args[5] == "--interval-ms" {
                interval_ms = match args[6].parse() {
                    Ok(v) if v > 0 => v,
                    _ => {
                        eprintln!("invalid interval-ms");
                        return ExitCode::FAILURE;
                    }
                };
            }
            let interval = Duration::from_millis(interval_ms).min(duration);
            match measure_pid(pid, duration, interval) {
                Ok(metrics) => print_json(&metrics),
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "--launch" if args.len() >= 5 => {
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
        "--launch-window" => handle_launch_window(&args[2..]),
        _ => {
            print_usage();
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug)]
#[cfg_attr(not(feature = "json"), allow(dead_code))]
#[cfg_attr(feature = "json", derive(serde::Serialize))]
struct LaunchWindowReport {
    summary: nexus_benchmark::StartupMetrics,
    raw_runs_ms: Vec<f64>,
}

fn handle_launch_window(args: &[String]) -> ExitCode {
    if args.is_empty() {
        print_usage();
        return ExitCode::FAILURE;
    }
    let exe = &args[0];
    let mut cmd_args: Vec<String> = Vec::new();
    let mut class_name: Option<String> = None;
    let mut runs: Option<usize> = None;

    let mut i = 1;
    while i + 1 < args.len() {
        match args[i].as_str() {
            "--arg" => cmd_args.push(args[i + 1].clone()),
            "--class" => class_name = Some(args[i + 1].clone()),
            "--runs" => {
                runs = match args[i + 1].parse() {
                    Ok(v) if v > 0 => Some(v),
                    _ => {
                        eprintln!("invalid runs count");
                        return ExitCode::FAILURE;
                    }
                };
            }
            other => {
                eprintln!("unknown flag: {other}");
                return ExitCode::FAILURE;
            }
        }
        i += 2;
    }

    let (Some(class_name), Some(runs)) = (class_name, runs) else {
        print_usage();
        return ExitCode::FAILURE;
    };

    let mut cmd = Command::new(exe);
    cmd.args(&cmd_args);
    match measure_launch_with_runs(
        &cmd,
        ReadinessSignal::NewWindow {
            class_name,
            timeout: Duration::from_secs(15),
        },
        runs,
    ) {
        Ok((summary, raw)) => {
            let raw_runs_ms = raw.into_iter().map(|d| d.as_secs_f64() * 1000.0).collect();
            print_json(&LaunchWindowReport {
                summary,
                raw_runs_ms,
            })
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn handle_dataset(args: &[String]) -> ExitCode {
    if args.is_empty() {
        print_usage();
        return ExitCode::FAILURE;
    }

    match args[0].as_str() {
        "create" => {
            let mut name: Option<&str> = None;
            let mut seed: Option<u64> = None;
            let mut root: Option<PathBuf> = None;

            let mut i = 1;
            while i + 1 < args.len() {
                match args[i].as_str() {
                    "--name" => name = Some(args[i + 1].as_str()),
                    "--seed" => {
                        seed = match args[i + 1].parse() {
                            Ok(v) => Some(v),
                            Err(e) => {
                                eprintln!("invalid seed: {e}");
                                return ExitCode::FAILURE;
                            }
                        };
                    }
                    "--root" => root = Some(PathBuf::from(&args[i + 1])),
                    other => {
                        eprintln!("unknown flag: {other}");
                        return ExitCode::FAILURE;
                    }
                }
                i += 2;
            }

            let (Some(name), Some(seed), Some(root)) = (name, seed, root) else {
                print_usage();
                return ExitCode::FAILURE;
            };
            let preset = match DatasetPreset::parse(name) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            };
            match create_dataset(&root, preset, seed) {
                Ok(DatasetCreateOutcome::Created(m)) => print_json(&m),
                Ok(DatasetCreateOutcome::AlreadyExists(m)) => print_json(&m),
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "verify" => {
            let mut root: Option<PathBuf> = None;
            let mut i = 1;
            while i + 1 < args.len() {
                if args[i] == "--root" {
                    root = Some(PathBuf::from(&args[i + 1]));
                } else {
                    eprintln!("unknown flag: {}", args[i]);
                    return ExitCode::FAILURE;
                }
                i += 2;
            }
            let Some(root) = root else {
                print_usage();
                return ExitCode::FAILURE;
            };
            match verify_dataset(&root) {
                Ok(m) => print_json(&m),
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
