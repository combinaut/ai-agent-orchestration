use super::{
    Checkout, Pane, Read, Result, Snapshot, Task, command, evidence, history, mark, reviews, rows,
};
use crate::domain::reviews::gate::field;
pub(super) fn finish(
    task: &Task<'_>,
    api: &Read<'_>,
    checkout: &Checkout,
    pane: &Pane,
    before: &Snapshot,
    disabled: bool,
    completed: bool,
) -> Result<()> {
    let Ok(data) = reviews(task, api) else {
        println!(
            "VERIFY FAILED could not read the reviews of {}\nLEFT OPEN {}",
            task.url, pane.id
        );
        return Ok(());
    };
    let submitted = history::submitted(rows(&data), &before.me);
    let Some(last) = history::latest(&submitted, task.sha, &before.seen) else {
        println!(
            "INCOMPLETE no review of {}\nLEFT OPEN {}",
            task.sha, pane.id
        );
        return Ok(());
    };
    println!(
        "LASTREVIEW {} {} {}",
        field(last, "state"),
        field(last, "submitted_at"),
        field(last, "html_url")
    );
    if !disabled && last["state"] == "APPROVED" {
        let gate = evidence::gate(task, checkout)?;
        if gate.code != 0 {
            return rejected(task, checkout, pane, completed, &gate);
        }
    }
    mark(task, Some(pane), "done", None)?;
    if completed {
        pane.close(task, checkout)?;
    } else {
        println!("LEFT OPEN {}", pane.id);
    }
    Ok(())
}
fn rejected(
    task: &Task<'_>,
    checkout: &Checkout,
    pane: &Pane,
    completed: bool,
    gate: &command::Output,
) -> Result<()> {
    let why = gate
        .text
        .lines()
        .last()
        .unwrap_or_default()
        .trim_start_matches("ERROR: ");
    if gate.code == 1 {
        println!("GATE FAILED {} {why}", task.sha);
        mark(
            task,
            Some(pane),
            "blocked",
            Some(&format!("sweep gate failed: {why}")),
        )?;
        if completed {
            pane.close(task, checkout)?;
        }
        return Ok(());
    }
    println!("GATE UNAVAILABLE {} {why}", task.sha);
    if completed && pane.close(task, checkout)? {
        mark(task, Some(pane), "retry", None)?;
        println!("RETRYABLE {}", task.sha);
    }
    Ok(())
}
