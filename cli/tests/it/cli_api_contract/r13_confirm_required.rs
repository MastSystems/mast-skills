/// Tests for cli-api-contract#R13:
/// Destructive ops require --confirm; no --yes or --force alias accepted.
/// Constraints: spec_delete_only, no_y_alias, no_force_alias.
use clap::Parser;
use mast_cli::{run_spec_delete, Cli};

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
use mast_lang_testutil::{write_file, TempProject};
use std::path::Path;

fn make_spec(proj: &TempProject, id: &str) {
    write_file(
        &proj.path,
        &format!("{}.mspec", id),
        &format!(
            "lang: mast/2\nspec: {}\ntitle: {}\nstatus: draft\nversion: 1\n",
            id,
            id.to_ascii_uppercase()
        ),
    );
}

// ─── no_y_alias: --yes must be rejected at parse time ────────────────────────

#[test]
fn spec_delete_rejects_yes_alias_at_parse() {
    let result = Cli::try_parse_from(["mast", "spec", "delete", "my-spec", "--yes"]);
    assert!(
        result.is_err(),
        "--yes must be rejected at clap parse time (not a recognised flag)"
    );
}

// ─── no_force_alias: --force must be rejected at parse time ──────────────────

#[test]
fn spec_delete_rejects_force_alias_at_parse() {
    let result = Cli::try_parse_from(["mast", "spec", "delete", "my-spec", "--force"]);
    assert!(
        result.is_err(),
        "--force must be rejected at clap parse time (not a recognised flag)"
    );
}

// ─── spec_delete_only: --confirm is the accepted flag ────────────────────────

#[test]
fn spec_delete_confirm_flag_parses_correctly() {
    let cli = Cli::try_parse_from(["mast", "spec", "delete", "my-spec", "--confirm"]).unwrap();
    use mast_cli::Commands;
    let Commands::Spec(spec_args) = cli.command else {
        panic!("expected Spec command");
    };
    use mast_cli::SpecCommand;
    let SpecCommand::Delete { spec_id, confirm } = spec_args.subcommand else {
        panic!("expected Delete subcommand");
    };
    assert_eq!(spec_id, "my-spec");
    assert!(confirm, "--confirm must set the confirm field to true");
}

#[test]
fn spec_delete_without_confirm_exits_nonzero_and_preserves_file() {
    let proj = TempProject::new();
    make_spec(&proj, "target");
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(&proj.path, "target", false, &mut out, &mut err, EXEC);
    assert_ne!(code, 0, "delete without --confirm must fail");
    assert!(
        String::from_utf8_lossy(&err).contains("confirm"),
        "--confirm mentioned in diagnostic: {}",
        String::from_utf8_lossy(&err)
    );
    assert!(
        Path::new(&proj.path).join("target.mspec").exists(),
        "file must remain on disk when --confirm is absent"
    );
}

#[test]
fn spec_delete_with_confirm_removes_file() {
    let proj = TempProject::new();
    make_spec(&proj, "doomed");
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(&proj.path, "doomed", true, &mut out, &mut err, EXEC);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(
        !Path::new(&proj.path).join("doomed.mspec").exists(),
        "file must be removed when --confirm is present"
    );
}
