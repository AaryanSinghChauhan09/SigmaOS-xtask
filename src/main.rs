use std::env;
use std::fs;
use std::path::PathBuf;
fn state_path() -> PathBuf {
    dirs::state_dir()
        .map(|p| p.join("sigmaos/xtask.json"))
        .unwrap_or_else(|| PathBuf::from("/var/lib/sigmaos/xtask.json"))
}
fn load() -> sigmaos_xtask::XtaskConfig {
    let path = state_path();
    if path.exists() {
        sigmaos_xtask::XtaskConfig::from_json(&fs::read_to_string(&path).unwrap())
            .unwrap_or_else(|_| sigmaos_xtask::XtaskConfig::new())
    } else {
        sigmaos_xtask::XtaskConfig::new()
    }
}
fn save(cfg: &sigmaos_xtask::XtaskConfig) -> Result<(), Box<dyn std::error::Error>> {
    let path = state_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, cfg.to_json()?)?;
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!(
            "usage: sigmaos-xtask <command>\ncommands: add list remove run run-all order path"
        );
        return Ok(());
    }
    match args[0].as_str() {
        "add" => {
            if args.len() < 5 {
                return Err(
                    "usage: sigmaos-xtask add <id> <name> <command> <description> [dep1,dep2]"
                        .into(),
                );
            }
            let deps: Vec<String> = args
                .get(5)
                .map(|s| s.split(',').map(str::to_string).collect())
                .unwrap_or_default();
            let mut cfg = load();
            cfg.add_task(sigmaos_xtask::BuildTask {
                id: args[1].clone(),
                name: args[2].clone(),
                command: args[3].clone(),
                description: args[4..5].join(" "),
                depends_on: deps,
            })?;
            save(&cfg)?;
            println!("task '{}' added", args[1]);
        }
        "list" => {
            for task in load().list_tasks() {
                println!(
                    "{}: {} - {} (deps: {:?})",
                    task.id, task.name, task.description, task.depends_on
                );
            }
        }
        "remove" => {
            if args.len() != 2 {
                return Err("usage: sigmaos-xtask remove <id>".into());
            }
            let mut cfg = load();
            cfg.tasks.remove(&args[1]);
            save(&cfg)?;
            println!("task '{}' removed", args[1]);
        }
        "run" => {
            if args.len() != 2 {
                return Err("usage: sigmaos-xtask run <id>".into());
            }
            let cfg = load();
            let res = cfg.run(&args[1])?;
            print!("{}", res.stdout);
            eprint!("{}", res.stderr);
        }
        "run-all" => {
            let cfg = load();
            let results = cfg.run_all()?;
            for r in results {
                println!("{}: {}", r.task_id, if r.success { "ok" } else { "FAIL" });
            }
        }
        "order" => {
            let cfg = load();
            for id in cfg.execution_order()? {
                println!("{id}");
            }
        }
        "path" => println!("{}", state_path().display()),
        _ => return Err(format!("unknown command: {}", args[0]).into()),
    }
    Ok(())
}
