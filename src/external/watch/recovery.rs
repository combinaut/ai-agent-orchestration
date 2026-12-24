use super::{
    Alert, Connection, Duration, Error, File, Immediate, OpenOptionsExt, Path, Result, Transaction,
    fs, queue,
};
use rusqlite::ErrorCode;

fn connect(dir: &Path) -> Result<Connection> {
    let file = dir.join("state.db");
    File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&file)?;
    let conn = Connection::open(file)?;
    conn.busy_timeout(Duration::from_secs(2))?;
    let tx = Transaction::new_unchecked(&conn, Immediate)?;
    tx.execute_batch(include_str!("schema.sql"))?;
    tx.commit()?;
    Ok(conn)
}

fn corrupt(error: &Error) -> bool {
    matches!(error,Error::Sql(rusqlite::Error::SqliteFailure(e,_)) if matches!(e.code,ErrorCode::NotADatabase|ErrorCode::DatabaseCorrupt))
}

pub(super) fn open(dir: &Path) -> Result<Connection> {
    match connect(dir) {
        Err(e) if corrupt(&e) && std::env::var_os("ORCH_WATCH_PREVIEW").is_none() => recover(dir),
        other => other,
    }
}

fn recover(dir: &Path) -> Result<Connection> {
    let _guard = super::lock(dir, "state-reset")?;
    match connect(dir) {
        Err(e) if corrupt(&e) => (),
        other => return other,
    }
    let stamp = jiff::Timestamp::now();
    let backup = dir.join(format!("state.db.corrupt.{}", stamp.as_nanosecond()));
    for suffix in ["-wal", "-shm", "-journal"] {
        let path = dir.join(format!("state.db{suffix}"));
        if path.try_exists()? {
            fs::rename(
                path,
                backup.with_extension(format!("{}{suffix}", stamp.as_nanosecond())),
            )?;
        }
    }
    fs::rename(dir.join("state.db"), &backup)?;
    let conn = connect(dir)?;
    let tx = Transaction::new_unchecked(&conn, Immediate)?;
    let message = format!("STATE RESET corrupt database saved at {}", backup.display());
    eprintln!("{message}");
    queue::enqueue(&tx, "inbox", &[Alert::start(&message)], stamp.as_second())?;
    tx.commit()?;
    Ok(conn)
}
