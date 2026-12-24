pub fn check_project_name<'a>(
    name: &str,
    others: impl IntoIterator<Item = &'a str>,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a name for the project.".into());
    }
    let lower = name.to_lowercase();
    if others
        .into_iter()
        .any(|other| other.to_lowercase() == lower)
    {
        return Err(format!("{name} already exists. Choose another name."));
    }
    Ok(name.to_string())
}

pub fn copy_name<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: Vec<_> = taken.into_iter().map(str::to_lowercase).collect();
    let first = format!("{name} copy");
    std::iter::once(first.clone())
        .chain((2..).map(|n| format!("{first} {n}")))
        .find(|name| !taken.contains(&name.to_lowercase()))
        .unwrap_or(first)
}

pub fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_get_a_free_name() {
        assert_eq!(copy_name("Staging", ["Staging"]), "Staging copy");
        let taken = ["Staging", "staging COPY", "Staging copy 2"];
        assert_eq!(copy_name("Staging", taken), "Staging copy 3");
    }

    #[test]
    fn names_are_trimmed_and_unique() {
        assert_eq!(
            check_project_name("  Launch ", ["Staging"]).unwrap(),
            "Launch"
        );
        assert_eq!(
            check_project_name("staging", ["Staging"]).unwrap_err(),
            "staging already exists. Choose another name."
        );
        assert!(check_project_name("  ", []).is_err());
        assert_eq!(
            (count(1, "file"), count(0, "file")),
            ("1 file".into(), "0 files".into())
        );
    }
}
