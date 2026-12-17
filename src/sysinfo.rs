//! What the Compute page says about this machine and the user's SSH config.

fn sysctl(name: &str) -> Option<String> {
    let out = std::process::Command::new("/usr/sbin/sysctl").arg("-n").arg(name).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// "Apple M4 Pro · CPU cores: 12 · 24.0 GB", the reference card's format.
pub fn machine_summary() -> String {
    let chip = sysctl("machdep.cpu.brand_string").unwrap_or_else(|| std::env::consts::ARCH.to_string());
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let memory = sysctl("hw.memsize").and_then(|m| m.parse::<f64>().ok()).map(|b| b / 1024f64.powi(3));
    match memory {
        Some(gb) => format!("{chip} · CPU cores: {cores} · {gb:.1} GB"),
        None => format!("{chip} · CPU cores: {cores}"),
    }
}

/// Concrete `Host` aliases in `~/.ssh/config`; wildcard patterns are not hosts.
pub fn ssh_host_count() -> usize {
    let Some(home) = dirs::home_dir() else { return 0 };
    let Ok(text) = std::fs::read_to_string(home.join(".ssh").join("config")) else { return 0 };
    count_hosts(&text)
}

fn count_hosts(config: &str) -> usize {
    config
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let (key, rest) = line.split_once(char::is_whitespace)?;
            key.eq_ignore_ascii_case("host").then_some(rest)
        })
        .flat_map(str::split_whitespace)
        .filter(|alias| !alias.contains('*') && !alias.contains('?') && !alias.starts_with('!'))
        .count()
}

#[cfg(test)]
mod tests {
    #[test]
    fn wildcards_are_not_hosts() {
        let config = "Host *\n  ForwardAgent no\nHost gpu-box lab\n  HostName 1.2.3.4\nhost !bad dev?\n";
        assert_eq!(super::count_hosts(config), 2);
    }
}
