mod cli;

use std::env;
use std::process;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Err(err) = cli::dispatch(&args) {
        let color = zen_lang::core::color::stderr_color();
        eprintln!("{}", zen_lang::core::color::cargo_err(&err, color));
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::cli::build::{can_run_native, push_unique_path};
    use super::cli::flags::parse_common_flags;
    use std::path::PathBuf;
    use zen_lang::llvmz::TargetPlatform;

    #[test]
    fn only_runs_a_linked_executable_for_the_host_target() {
        let host = TargetPlatform::host_default();
        assert!(can_run_native(host, true));
        assert!(!can_run_native(host, false));
        let non_host = if host == TargetPlatform::WindowsX64 {
            TargetPlatform::LinuxX64
        } else {
            TargetPlatform::WindowsX64
        };
        assert!(!can_run_native(non_host, true));
    }

    #[test]
    fn llvm_zen_separates_modules_from_native_arguments() {
        let args = vec![
            "--bootstrap".to_string(),
            "--run".to_string(),
            "Main.zen".to_string(),
            "Fixture.zen".to_string(),
            "--".to_string(),
            "zen-backend-argument".to_string(),
        ];
        let flags = parse_common_flags(&args);
        assert_eq!(flags.file, Some("Main.zen".into()));
        assert_eq!(flags.extra_args, vec!["Fixture.zen"]);
        assert_eq!(flags.native_args, vec!["zen-backend-argument"]);
        assert!(flags.run_native);
        assert!(flags.bootstrap);
    }

    #[test]
    fn discovered_module_paths_are_deduplicated() {
        let mut paths = Vec::<PathBuf>::new();
        push_unique_path(&mut paths, PathBuf::from("Fixture.zen"));
        push_unique_path(&mut paths, PathBuf::from("Fixture.zen"));
        push_unique_path(&mut paths, PathBuf::from("Other.zen"));
        assert_eq!(
            paths,
            vec![PathBuf::from("Fixture.zen"), PathBuf::from("Other.zen")]
        );
    }
}
