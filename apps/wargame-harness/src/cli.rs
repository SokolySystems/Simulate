#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncChoice {
    Lockstep,
    Realtime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    VcrmCheck,
    BenchHardware { sync: SyncChoice, steps: u32 },
    Rollout { branches: usize, seed: u64 },
}

pub fn usage_text() -> &'static str {
    "Usage:\n  \
     wargame-harness vcrm-check\n  \
     wargame-harness bench-hardware [--sync lockstep|realtime] [--steps N]\n  \
     wargame-harness rollout [--branches N] [--seed N]\n  \
     wargame-harness --help"
}

pub fn parse_args(args: &[String]) -> Result<Command, String> {
    let Some(first) = args.first() else {
        return Ok(Command::Help);
    };
    if first == "--help" || first == "-h" {
        return Ok(Command::Help);
    }
    let tail = args.get(1..).unwrap_or(&[]);
    match first.as_str() {
        "vcrm-check" => {
            if tail.is_empty() {
                Ok(Command::VcrmCheck)
            } else {
                Err(format!(
                    "unexpected extra arguments for vcrm-check: {}",
                    tail.join(" ")
                ))
            }
        }
        "bench-hardware" => parse_bench(tail),
        "rollout" => parse_rollout(tail),
        other => Err(format!("unknown subcommand `{other}`\n{}", usage_text())),
    }
}

fn parse_bench(args: &[String]) -> Result<Command, String> {
    let mut sync = SyncChoice::Lockstep;
    let mut steps = 32_u32;
    let mut idx = 0_usize;
    while idx < args.len() {
        let flag = args.get(idx).ok_or_else(|| String::from("missing flag"))?;
        let val = args
            .get(idx.wrapping_add(1))
            .ok_or_else(|| format!("flag `{flag}` requires a value"))?;
        match flag.as_str() {
            "--sync" => {
                sync = match val.as_str() {
                    "lockstep" => SyncChoice::Lockstep,
                    "realtime" => SyncChoice::Realtime,
                    _ => {
                        return Err(format!(
                            "unsupported sync mode `{val}` (expected lockstep|realtime)"
                        ));
                    }
                };
            }
            "--steps" => {
                steps = val
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --steps value `{val}`"))?;
                if steps == 0 {
                    return Err(String::from("--steps must be > 0"));
                }
            }
            other => return Err(format!("unknown bench-hardware option `{other}`")),
        }
        idx = idx.wrapping_add(2);
    }
    Ok(Command::BenchHardware { sync, steps })
}

fn parse_rollout(args: &[String]) -> Result<Command, String> {
    let mut branches = 4_usize;
    let mut seed = 42_u64;
    let mut idx = 0_usize;
    while idx < args.len() {
        let flag = args.get(idx).ok_or_else(|| String::from("missing flag"))?;
        let val = args
            .get(idx.wrapping_add(1))
            .ok_or_else(|| format!("flag `{flag}` requires a value"))?;
        match flag.as_str() {
            "--branches" => {
                branches = val
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --branches value `{val}`"))?;
                if branches == 0 {
                    return Err(String::from("--branches must be > 0"));
                }
            }
            "--seed" => {
                seed = val
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --seed value `{val}`"))?;
            }
            other => return Err(format!("unknown rollout option `{other}`")),
        }
        idx = idx.wrapping_add(2);
    }
    Ok(Command::Rollout { branches, seed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_subcommands() -> Result<(), String> {
        assert_eq!(parse_args(&[])?, Command::Help);
        assert_eq!(
            parse_args(&[String::from("vcrm-check")])?,
            Command::VcrmCheck
        );
        assert_eq!(
            parse_args(&[
                String::from("bench-hardware"),
                String::from("--sync"),
                String::from("realtime"),
                String::from("--steps"),
                String::from("16"),
            ])?,
            Command::BenchHardware {
                sync: SyncChoice::Realtime,
                steps: 16
            }
        );
        assert_eq!(
            parse_args(&[
                String::from("rollout"),
                String::from("--branches"),
                String::from("6"),
                String::from("--seed"),
                String::from("99"),
            ])?,
            Command::Rollout {
                branches: 6,
                seed: 99
            }
        );
        Ok(())
    }
}
