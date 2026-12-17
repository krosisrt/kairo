//! Builds PostgreSQL's regex engine (C) for the Regex Checker.
//! See src/regex_check/postgres/README.md.

fn main() {
    let root = std::path::Path::new("src/regex_check/postgres");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut b = cc::Build::new();
    b.include(root.join("include"))
        .include(root.join("backend"))
        .file(root.join("backend/regcomp.c"))
        .file(root.join("backend/regexec.c"))
        .file(root.join("backend/regerror.c"))
        .file(root.join("backend/regfree.c"))
        .file(root.join("kairo_pg.c"))
        .define("NDEBUG", None)
        .flag_if_supported("-std=gnu11")
        // PostgreSQL's own sources, as they are: their warnings are not ours to fix.
        .warnings(false)
        .opt_level(2);
    b.compile("kairo_pg_regex");
}
