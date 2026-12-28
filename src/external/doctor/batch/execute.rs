use super::{Event, ExitCode, cleanup, command, fs, handoff, io, status, update};
fn label(args: &[String]) -> String {
    if cleanup(args) && args.len() > 1 {
        format!("{} {}", args[0], args[1])
    } else {
        command(args)
    }
}

pub(super) fn run(commands: Vec<Vec<String>>, status: &mut fs::File) -> io::Result<ExitCode> {
    let mut steps = commands.into_iter().enumerate().collect::<Vec<_>>();
    steps.sort_by_key(|(_, args)| handoff(args));
    let mut failures = vec![];
    for (index, args) in steps {
        let label = label(&args);
        println!("Running {label}");
        status::write(status, index, Event::Started)?;
        let event = match update(&args) {
            Ok(count) => completed(status, index, &label, count)?,
            Err(error) => failed(&label, &error, &mut failures),
        };
        status::write(status, index, event)?;
    }
    if !failures.is_empty() {
        println!("Failed fixes:\n{}", failures.join("\n"));
        return Ok(ExitCode::FAILURE);
    }
    println!("Updates finished.");
    Ok(ExitCode::SUCCESS)
}

fn completed(
    status: &mut fs::File,
    index: usize,
    label: &str,
    count: Option<usize>,
) -> io::Result<Event> {
    if let Some(count) = count {
        status::write(status, index, Event::Pruned { count })?;
    }
    println!("Completed {label}");
    Ok(Event::Completed)
}

fn failed(label: &str, error: &io::Error, failures: &mut Vec<String>) -> Event {
    let message = format!("{label} failed: {error}");
    println!("{message}");
    failures.push(message.chars().take(1024).collect());
    Event::Failed {
        reason: error.to_string().chars().take(1024).collect(),
    }
}
