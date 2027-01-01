pub fn without_large_cache() {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::process::CommandExt;
        const VAR: &str = "MallocLargeCache";
        if std::env::var_os(VAR).is_some() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut args = std::env::args_os();
        let mut command = std::process::Command::new(exe);
        if let Some(name) = args.next() {
            command.arg0(name);
        }
        let _ = command.args(args).env(VAR, "0").exec();
    }
}
