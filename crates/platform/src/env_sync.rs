//! What a program started by Arke gets when the system or user environment variables changed
//! while Arke ran (Windows: `windows/env_sync.rs`, #1568): which of the process's own variables
//! to set or remove, kept pure so it can be tested.

/// A variable: its name as spelled, and its value.
pub type Var = (String, String);

/// A change to make to the process's own environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Gives the variable this value.
    Set(String, String),
    /// Takes the variable away.
    Remove(String),
}

/// What to change in the process's environment now that the system's variables went from `before`
/// to `after`. `process` reads a variable of the process as it is now.
#[must_use]
pub fn plan(
    _before: &[Var],
    _after: &[Var],
    _process: &dyn Fn(&str) -> Option<String>,
) -> Vec<Change> {
    Vec::new()
}

/// The variables of an environment block (`NAME=value` entries, each ended by a NUL, the last by
/// a second one). The entries that belong to drives (`=C:=C:\x`) are left out.
#[must_use]
pub fn parse_block(_block: &[u16]) -> Vec<Var> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(list: &[(&str, &str)]) -> Vec<Var> {
        list.iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect()
    }

    /// A process whose variables are `list`; names compare without case, as on Windows.
    fn process(list: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        let list = list.to_vec();
        move |name| {
            list.iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| (*v).to_owned())
        }
    }

    /// #1568: a changed variable, a new one and a removed one reach the process; one that didn't
    /// change, a variable Arke was given that the system doesn't have, and a program's own
    /// additions to PATH stay as they are.
    #[test]
    fn changes_reach_the_process_and_the_rest_stays() {
        let before = vars(&[
            ("Path", r"C:\sys;C:\old"),
            ("JAVA_HOME", r"C:\j8"),
            ("GONE", "x"),
            ("SAME", "1"),
        ]);
        let after = vars(&[
            ("Path", r"C:\sys;C:\new"),
            ("JAVA_HOME", r"C:\j21"),
            ("SAME", "1"),
            ("FRESH", "y"),
        ]);
        let now = process(&[
            ("PATH", r"C:\sys;C:\old;C:\dev-tool"),
            ("JAVA_HOME", r"C:\j8"),
            ("GONE", "x"),
            ("SAME", "1"),
            ("GIVEN", "by the program that started Arke"),
        ]);
        assert_eq!(
            plan(&before, &after, &now),
            [
                Change::Set("Path".into(), r"C:\sys;C:\new;C:\dev-tool".into()),
                Change::Set("JAVA_HOME".into(), r"C:\j21".into()),
                Change::Set("FRESH".into(), "y".into()),
                Change::Remove("GONE".into()),
            ]
        );
    }

    #[test]
    fn nothing_changed_nothing_to_do() {
        let same = vars(&[("A", "1"), ("Path", r"C:\x")]);
        assert!(plan(&same, &same, &process(&[("A", "2")])).is_empty());
    }

    /// A variable the process already has the new value of isn't set again, and one the process
    /// changed itself isn't taken away.
    #[test]
    fn the_process_is_left_alone_where_it_already_differs() {
        let before = vars(&[("A", "1"), ("B", "1")]);
        let after = vars(&[("A", "2")]);
        let now = process(&[("A", "2"), ("B", "mine")]);
        assert!(plan(&before, &after, &now).is_empty());
    }

    /// What Arke itself is configured by, and where it keeps its files, don't follow the system's
    /// variables while it runs.
    #[test]
    fn arke_s_own_variables_are_left_alone() {
        let before = vars(&[("ARKE_THEME", "dark"), ("TEMP", r"C:\a"), ("tmp", r"C:\a")]);
        let after = vars(&[("Arke_Theme", "light"), ("TEMP", r"C:\b"), ("TMP", r"C:\b")]);
        assert!(plan(&before, &after, &process(&[])).is_empty());
    }

    #[test]
    fn an_environment_block_is_read_entry_by_entry() {
        let text = "A=1\0=C:=C:\\x\0B=two words\0C=a=b\0\0";
        let wide: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(
            parse_block(&wide),
            vars(&[("A", "1"), ("B", "two words"), ("C", "a=b")])
        );
        assert!(parse_block(&[0, 0]).is_empty());
        assert!(parse_block(&[]).is_empty());
    }
}
