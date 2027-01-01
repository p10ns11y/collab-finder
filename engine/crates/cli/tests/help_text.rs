//! Design principles (docs/design-principles.md): intuitive, honest, thorough. Every command explains itself.
use kanithanj_cli::run;

fn help() -> String {
    run(&["kanithanj", "--help"]).unwrap()
}

#[test]
fn every_command_has_a_help_line() {
    let h = help();
    let blank: Vec<&str> = h
        .lines()
        .skip_while(|l| !l.starts_with("Commands:"))
        .skip(1)
        .take_while(|l| !l.trim().is_empty())
        .filter(|l| l.split_whitespace().count() == 1)
        .collect();
    assert!(blank.is_empty(), "commands without help: {blank:?}");
}

#[test]
fn top_level_says_what_it_is() {
    assert!(help().contains("never submits"), "{}", help());
}

#[test]
fn home_flag_is_explained() {
    let h = help();
    let line = h.lines().find(|l| l.contains("--home")).unwrap();
    assert!(line.split_whitespace().count() > 2, "{line}");
}

#[test]
fn help_has_no_internal_ticket_ids() {
    let h = help();
    for bad in ["KSP-", "S1 extract"] {
        assert!(!h.contains(bad), "{bad} in help");
    }
}

#[test]
fn help_and_version_are_success_not_errors() {
    assert!(run(&["kanithanj", "--help"]).is_ok(), "--help must exit 0");
    assert!(run(&["kanithanj", "cv", "build", "--help"]).is_ok(), "subcommand --help must exit 0");
    assert!(run(&["kanithanj", "no-such-cmd"]).is_err(), "bad args still fail");
}
