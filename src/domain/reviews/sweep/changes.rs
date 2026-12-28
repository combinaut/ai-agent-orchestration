use serde::Serialize;
#[derive(Serialize)]
pub(crate) struct Change {
    pub path: String,
    pub old: Option<String>,
    pub status: char,
    pub lines: Option<u64>,
}
impl Change {
    pub(crate) fn parse(names: &str, numstat: &str) -> Option<Vec<Self>> {
        let mut fields = names.split_terminator('\0');
        let mut counts = numstat.split_terminator('\0');
        let mut files = vec![];
        while let Some(kind) = fields.next() {
            let status = kind.chars().next()?;
            let old = if matches!(status, 'R' | 'C') {
                Some(fields.next()?.to_owned())
            } else {
                None
            };
            let path = fields.next()?.to_owned();
            let lines = changed(&mut counts, &path).ok()?;
            files.push(Self {
                path,
                old,
                status,
                lines,
            });
        }
        counts.next().is_none().then_some(files)
    }
}
fn changed<'a>(counts: &mut impl Iterator<Item = &'a str>, path: &str) -> Result<Option<u64>, ()> {
    let mut row = counts.next().ok_or(())?.splitn(3, '\t');
    let (add, del, name) = (
        row.next().ok_or(())?,
        row.next().ok_or(())?,
        row.next().ok_or(())?,
    );
    let name = if name.is_empty() {
        counts.nth(1).ok_or(())?
    } else {
        name
    };
    if name != path {
        return Err(());
    }
    let lines = if add == "-" {
        None
    } else {
        Some(
            add.parse::<u64>()
                .map_err(|_| ())?
                .checked_add(del.parse().map_err(|_| ())?)
                .ok_or(())?,
        )
    };
    Ok(lines)
}
#[test]
fn related_tests_and_renames_share_a_slice() {
    let files = Change::parse(
        "R100\0before\0src/file.rs\0A\0test/file_test.rs\0A\0x\0",
        "0\t0\t\0before\0src/file.rs\x002\t0\ttest/file_test.rs\0-\t-\tx\0",
    )
    .unwrap();
    let plan = super::plan(files).unwrap();
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[0].lines, 2);
    assert_eq!(plan[0].files.len(), 2);
    assert_eq!(plan[1].name, "binary");
}
