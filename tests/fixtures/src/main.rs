//! CLI entry point for the NEXUS FILES test fixture generator.

#![deny(unsafe_op_in_unsafe_fn)]

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use nexus_fixtures::{FixtureKind, FixtureOutcome, create_fixture, verify_fixture};

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  nexus-fixtures create <root_dir> [fixture_name|all]");
    eprintln!("  nexus-fixtures verify <root_dir> [fixture_name|all]");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        print_usage();
        return ExitCode::FAILURE;
    }

    let mode = args[1].as_str();
    let root = PathBuf::from(&args[2]);
    let target = args.get(3).map(String::as_str).unwrap_or("all");

    let kinds: Vec<FixtureKind> = if target == "all" {
        FixtureKind::ALL.to_vec()
    } else {
        match FixtureKind::parse(target) {
            Ok(k) => vec![k],
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
    };

    for kind in kinds {
        match mode {
            "create" => match create_fixture(&root, kind) {
                Ok(res) => match res.outcome {
                    FixtureOutcome::Passed { detail } => {
                        println!("[CREATE OK] {kind}: {detail}");
                    }
                    FixtureOutcome::Skipped { reason } => {
                        println!("[CREATE SKIP] {kind}: {reason}");
                    }
                },
                Err(e) => {
                    eprintln!("[CREATE FAIL] {kind}: {e}");
                    return ExitCode::FAILURE;
                }
            },
            "verify" => match verify_fixture(&root, kind) {
                Ok(FixtureOutcome::Passed { detail }) => {
                    println!("[VERIFY OK] {kind}: {detail}");
                }
                Ok(FixtureOutcome::Skipped { reason }) => {
                    println!("[VERIFY SKIP] {kind}: {reason}");
                }
                Err(e) => {
                    eprintln!("[VERIFY FAIL] {kind}: {e}");
                    return ExitCode::FAILURE;
                }
            },
            _ => {
                print_usage();
                return ExitCode::FAILURE;
            }
        }
    }

    ExitCode::SUCCESS
}
