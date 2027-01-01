//! CLI wrapper around the frozen ranking-quality fixtures.
use kanithanj_cli::run;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../eval/ranking-quality").canonicalize().unwrap()
}

#[test]
fn ranking_quality_prints_accuracy_and_every_why_line() {
    let dir = fixtures();
    let out = run(&["kanithanj", "ranking-quality", "--fixtures", dir.to_str().unwrap()]).unwrap();
    assert!(out.contains("pairwise accuracy 30/30"), "{out}");
    assert!(out.contains("n=30 pairs"), "{out}");
    assert!(out.contains("labels sha256:"), "{out}");
    assert!(out.contains("(ok)"), "{out}");
    for id in [
        "northwind-product-engineer",
        "quillmark-devtools",
        "marigold-fullstack",
        "brightline-staff-pe",
        "alder-frontend-staff",
        "finch-intern",
        "cobalt-embedded",
        "tailspin-account-exec",
        "harbor-sales-manager",
    ] {
        assert!(out.contains(id), "{id} missing in\n{out}");
    }
    assert!(out.contains("score "), "{out}");
    assert!(out.contains("(text_fit)"), "{out}");
}

#[test]
fn ranking_quality_help_explains_the_check() {
    let h = run(&["kanithanj", "ranking-quality", "--help"]).unwrap();
    assert!(h.to_lowercase().contains("inversion") || h.contains("pairwise"), "{h}");
    assert!(h.contains("fixtures"), "{h}");
}
