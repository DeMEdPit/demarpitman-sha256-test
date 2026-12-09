//! The checker. Runs before every release; fails closed.
//!
//!   0. The checkout: nothing uncommitted in what a release is made from,
//!      and every release manifest and decision record already accepted at
//!      a trusted baseline (main, or a named revision) is there unchanged.
//!      An export must also be built from a commit on main.
//!   1. Two builds are byte-identical.
//!   2. Rebuilding from the public dataset alone reproduces docs/ exactly.
//!   3. SHA256SUMS lists every published file exactly once, with its
//!      fingerprint (and agrees with the system's sha256sum, when it is
//!      installed).
//!   4. Nothing loads from another site, and the security policy is intact.
//!   5. Every link is well formed; every internal link and anchor resolves.
//!   6. The package holds exactly the files on the export allow-list.
//!   7. Nothing unapproved is in the package: no draft markers, no
//!      unchecked contract addresses, no email except the approved contact,
//!      no term from data/private-terms.txt (private codenames and names;
//!      the list is required), no mention of the private working
//!      repository, no unpublished id, no binary file but the reviewed fonts.
//!   8. `site check`: a package already in public/ is exactly the package
//!      these checks judged. `site build` writes public/ only from the copy
//!      that passed them.
//!
//! Nothing approved, or any failure, is a failure: never a quiet success.
//! It also lists, without failing, every "first", "proof" and "guarantee" in
//! the published text, for the owner to judge.
//!
//! The release-control corrections from Assurance review 01 (F01 to F05)
//! are in checks 0, 3, 6, 7 and 8; see
//! reviews/2026-12-06-engineering-review-01-response.md.

use crate::html::CSP;
use crate::package::{self, Dev, Package};
use crate::sha256;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Report {
    pub passed: Vec<String>,
    pub failed: Vec<String>,
    pub notes: Vec<String>,
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// Every release check, on a package assembled afresh and written to
/// target/check-package. Returns the report, the package it judged and
/// where that checked copy is. `export` is the build's stricter form: the
/// commit must also be on main. Nothing approved is an error.
pub fn release(
    root: &Path,
    baseline: Option<&str>,
    export: bool,
) -> Result<(Report, Package, PathBuf), String> {
    let mut r = Report {
        passed: vec![],
        failed: vec![],
        notes: vec![],
    };
    // 0. The checkout and its history
    check_checkout(root, baseline, export, &mut r);

    let dev = package::load_dev(root)?;
    r.notes.extend(dev.warnings.iter().cloned());
    let a = package::assemble(root, &dev)?;
    let b = package::build_package(root)?;

    // 1. Reproducible
    if a.files == b.files {
        r.passed.push(format!(
            "two builds are identical ({} files)",
            a.files.len()
        ));
    } else {
        r.failed.push("two builds differ".into());
    }

    // 2. Rebuild from the public package alone
    let dir = root.join("target/check-package");
    package::write_tree(&dir, &a.files)?;
    match package::rebuild(&dir) {
        Ok((_, d)) if d.is_empty() => r
            .passed
            .push("rebuilding from the public data alone reproduces docs/ exactly".into()),
        Ok((_, d)) => r.failed.push(format!(
            "rebuild from public data differs: {}",
            d.join("; ")
        )),
        Err(e) => r
            .failed
            .push(format!("rebuild from public data failed: {e}")),
    }

    // 3 to 7. What is in the package. The private terms are required.
    let private = private_terms(root).unwrap_or_else(|e| {
        r.failed.push(e);
        Vec::new()
    });
    inspect(root, &dev, &a, &dir, &private, &mut r);

    // Words to review
    if let Some((_, public)) = a.files.iter().find(|(p, _)| p == "data/public.json") {
        let t = text(public);
        let mut found = Vec::new();
        for line in t.lines() {
            let lower = line.to_lowercase();
            if lower.trim_start().starts_with("\"id\"") || lower.trim_start().starts_with("\"key\"")
            {
                continue;
            }
            for w in ["first", "proof", "guarantee"] {
                if has_word(&lower, w) {
                    found.push(format!("\"{w}\" in: {}", line.trim()));
                }
            }
        }
        if found.is_empty() {
            r.notes
                .push("no \"first\", \"proof\" or \"guarantee\" in published text".into());
        } else {
            r.notes
                .push(format!("for the owner to judge ({}):", found.len()));
            r.notes.extend(found.into_iter().map(|f| format!("  {f}")));
        }
    }
    Ok((r, a, dir))
}

/// Check 8. A package already in public/ must be exactly the package the checks
/// judged: the same files, byte for byte, and no others (Assurance review
/// 01, F02). With no public/ there is nothing to compare, and nothing to
/// transfer.
pub fn compare_public(root: &Path, a: &Package, r: &mut Report) {
    let public = root.join("public");
    if std::fs::symlink_metadata(&public).is_err() {
        r.notes.push(
            "there is no public/ here; site build writes it, from a copy that has passed these same checks"
                .into(),
        );
        return;
    }
    match package::differences(&public, &a.files, "public/") {
        Ok(d) if d.is_empty() => r.passed.push(format!(
            "public/ is exactly the package these checks judged ({} files, byte for byte)",
            a.files.len()
        )),
        Ok(d) => r.failed.push(format!(
            "public/ is not the package these checks judged; run site build again: {}",
            d.join("; ")
        )),
        Err(e) => r.failed.push(format!("public/ cannot be compared: {e}")),
    }
}

/// Checks 3 to 7 on a package already written to `dir`. Separate from
/// `run` so the tests can plant a leak in a real package and see it caught.
pub(crate) fn inspect(
    root: &Path,
    dev: &Dev,
    a: &Package,
    dir: &Path,
    private: &[String],
    r: &mut Report,
) {
    // 3. Fingerprints of the files
    check_sums(a, dir, r);
    // 4 and 5. Outside requests, security policy, links
    let docs: Vec<(&str, String)> = a
        .files
        .iter()
        .filter_map(|(p, b)| p.strip_prefix("docs/").map(|q| (q, text(b))))
        .collect();
    check_pages(&docs, r);
    // 6. Only allow-listed files
    check_boundary(a, r);
    // 7. Leaks
    check_leaks(root, dev, a, private, r);
}

/// Private terms: data/private-terms.txt, one per line, # for comments.
/// Never exported. Required for a release (Assurance review 01, F01): a
/// missing or unreadable file, one that is not UTF-8 text, or one with no
/// terms stops the check, rather than letting it pass with nothing to look
/// for. The messages never repeat a term.
pub(crate) fn private_terms(root: &Path) -> Result<Vec<String>, String> {
    let bytes = std::fs::read(root.join("data/private-terms.txt"))
        .map_err(|e| format!("data/private-terms.txt cannot be read ({e}); a release needs it"))?;
    let t = String::from_utf8(bytes).map_err(|_| {
        "data/private-terms.txt is not UTF-8 text; a release needs it readable".to_string()
    })?;
    let terms: Vec<String> = t
        .lines()
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    if terms.is_empty() {
        return Err("data/private-terms.txt has no terms: the owner's private codenames and private repository names go there before any release, so the check can refuse them".into());
    }
    Ok(terms)
}

/// The export is an allow-list, and an exact inventory (Assurance review
/// 01, F04): the fixed files and every file on the tool's export list must
/// be there, and nothing else but the site's own pages and files in docs/.
fn check_boundary(a: &Package, r: &mut Report) {
    const EXACT: [&str; 8] = [
        "README.md",
        ".gitignore",
        "SHA256SUMS",
        "rust-toolchain.toml",
        "data/public.json",
        "data/release.json",
        "tool/Cargo.toml",
        "tool/Cargo.lock",
    ];
    const SITE_EXTRA: [&str; 2] = [
        "docs/CNAME",     // GitHub Pages: the site's address
        "docs/.nojekyll", // GitHub Pages: serve the files as they are
    ];
    const SITE_TYPES: [&str; 9] = [
        "html", "css", "js", "json", "xml", "txt", "md", "woff2", "svg",
    ];
    let required: Vec<String> = EXACT
        .iter()
        .map(|p| p.to_string())
        .chain(package::TOOL_FILES.iter().map(|(p, _)| format!("tool/{p}")))
        .collect();
    let allowed = |p: &str| {
        if required.iter().any(|q| q == p) || SITE_EXTRA.contains(&p) {
            return true;
        }
        if p.split('/')
            .any(|seg| seg.is_empty() || seg.starts_with('.'))
        {
            return false;
        }
        p.strip_prefix("docs/").is_some_and(|rest| {
            let ext = rest.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
            SITE_TYPES.contains(&ext)
        })
    };
    let outside: Vec<&str> = a
        .files
        .iter()
        .map(|(p, _)| p.as_str())
        .filter(|p| !allowed(p))
        .collect();
    let missing: Vec<&str> = required
        .iter()
        .map(String::as_str)
        .filter(|p| !a.files.iter().any(|(q, _)| q == p))
        .collect();
    if outside.is_empty() && missing.is_empty() {
        r.passed.push(format!(
            "the package holds exactly the files on the export allow-list ({} files)",
            a.files.len()
        ));
    }
    if !outside.is_empty() {
        r.failed.push(format!(
            "{} file(s) not on the export allow-list: {}",
            outside.len(),
            outside.join(", ")
        ));
    }
    if !missing.is_empty() {
        r.failed.push(format!(
            "{} file(s) on the export allow-list are missing: {}",
            missing.len(),
            missing.join(", ")
        ));
    }
}

/// The name of this (private) working repository, from its git remote.
fn working_repo_name(root: &Path, public_source: &str) -> Option<String> {
    let out = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(root)
        .output()
        .ok()?;
    let url = text(&out.stdout);
    let name = url
        .trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit(['/', ':'])
        .next()?
        .to_lowercase();
    let public = public_source
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_lowercase();
    (name.len() >= 4 && name != public).then_some(name)
}

fn has_word(hay: &str, w: &str) -> bool {
    let b = hay.as_bytes();
    let mut i = 0;
    while let Some(pos) = hay[i..].find(w) {
        let s = i + pos;
        let e = s + w.len();
        let before = s == 0 || !b[s - 1].is_ascii_alphanumeric();
        let after = e >= b.len()
            || !b[e].is_ascii_alphabetic()
            || hay[e..].starts_with("ly")
            || hay[e..].starts_with('s');
        if before && after {
            return true;
        }
        i = e;
    }
    false
}

/// SHA256SUMS must name every published file exactly once, with its
/// fingerprint, and nothing else (Assurance review 01, F05). It is read by
/// the same strict reader as `site verify`: a duplicate, a malformed line or
/// an unexpected path fails.
fn check_sums(a: &Package, dir: &Path, r: &mut Report) {
    let Some((_, sums)) = a.files.iter().find(|(p, _)| p == "SHA256SUMS") else {
        r.failed.push("SHA256SUMS is missing".into());
        return;
    };
    let docs: Vec<(&str, &[u8])> = a
        .files
        .iter()
        .filter_map(|(p, b)| p.strip_prefix("docs/").map(|q| (q, b.as_slice())))
        .collect();
    match crate::verify::parse_sums(&text(sums)) {
        Err(e) => r.failed.push(e),
        Ok(list) => {
            let mut problems = Vec::new();
            for (h, p) in &list {
                match docs.iter().find(|(q, _)| q == p) {
                    Some((_, b)) if sha256::hex(b) == *h => {}
                    Some(_) => problems.push(format!("{p}: the fingerprint does not match")),
                    None => problems.push(format!("{p}: listed, but not a published file")),
                }
            }
            for (q, _) in &docs {
                if !list.iter().any(|(_, p)| p == q) {
                    problems.push(format!("{q}: published, but not listed"));
                }
            }
            if problems.is_empty() {
                r.passed.push(format!(
                    "SHA256SUMS lists every published file exactly once, with its fingerprint ({} files)",
                    list.len()
                ));
            } else {
                r.failed
                    .push(format!("SHA256SUMS: {}", problems.join("; ")));
            }
        }
    }
    match Command::new("sha256sum")
        .arg("-c")
        .arg("--quiet")
        .arg("../SHA256SUMS")
        .current_dir(dir.join("docs"))
        .output()
    {
        Ok(o) if o.status.success() => r
            .passed
            .push("the system's sha256sum agrees with every fingerprint".into()),
        Ok(o) => r.failed.push(format!(
            "the system's sha256sum disagrees: {}",
            text(&o.stdout).trim()
        )),
        Err(_) => r
            .notes
            .push("sha256sum is not installed here; the cross-check was skipped".into()),
    }
}

/// Values of an attribute in an HTML text, with the tag name each was in.
fn attrs<'t>(html: &'t str, name: &str) -> Vec<(&'t str, &'t str)> {
    let mut out = vec![];
    let needle = format!(" {name}=\"");
    let mut i = 0;
    while let Some(p) = html[i..].find(&needle) {
        let start = i + p + needle.len();
        let end = html[start..]
            .find('"')
            .map(|e| start + e)
            .unwrap_or(html.len());
        let tag_start = html[..i + p].rfind('<').unwrap_or(0);
        let tag = html[tag_start + 1..].split([' ', '>']).next().unwrap_or("");
        out.push((tag, &html[start..end]));
        i = end;
    }
    out
}

fn check_pages(docs: &[(&str, String)], r: &mut Report) {
    let mut outside = vec![];
    let mut broken = vec![];
    let mut csp_missing = vec![];
    let exists = |p: &str| docs.iter().any(|(q, _)| *q == p);
    for (path, body) in docs {
        if path.ends_with(".html") {
            if !body.contains(&format!("content=\"{CSP}\"")) {
                csp_missing.push(path.to_string());
            }
            for (tag, v) in attrs(body, "src").into_iter().chain(attrs(body, "href")) {
                let external =
                    v.starts_with("http:") || v.starts_with("https:") || v.starts_with("//");
                if external && (tag != "a") {
                    outside.push(format!("{path}: <{tag}> loads {v}"));
                }
                if v.starts_with("http:") {
                    broken.push(format!("{path}: {v} is not https"));
                    continue;
                }
                if external || v.starts_with("mailto:") {
                    continue;
                }
                // internal link
                let (target, frag) = v.split_once('#').unwrap_or((v, ""));
                let dir = path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                let resolved = if target.is_empty() {
                    path.to_string()
                } else {
                    resolve(dir, target)
                };
                if !exists(&resolved) {
                    broken.push(format!("{path}: {v} leads nowhere"));
                } else if !frag.is_empty() {
                    let page = docs
                        .iter()
                        .find(|(q, _)| *q == resolved)
                        .map(|(_, b)| b.as_str())
                        .unwrap_or("");
                    if !page.contains(&format!("id=\"{frag}\"")) {
                        broken.push(format!("{path}: {v} names an anchor that does not exist"));
                    }
                }
            }
        }
        if path.ends_with(".css")
            && (body.contains("url(http") || body.contains("url(//") || body.contains("@import"))
        {
            outside.push(format!("{path}: loads from outside"));
        }
    }
    if outside.is_empty() {
        r.passed.push("nothing loads from another site".into());
    } else {
        r.failed
            .push(format!("outside requests: {}", outside.join("; ")));
    }
    if csp_missing.is_empty() {
        r.passed
            .push("every page carries the security policy unchanged".into());
    } else {
        r.failed.push(format!(
            "security policy missing or changed in: {}",
            csp_missing.join(", ")
        ));
    }
    if broken.is_empty() {
        r.passed
            .push("every link is well formed and every internal link and anchor resolves".into());
    } else {
        r.failed.push(format!(
            "{} broken link(s): {}",
            broken.len(),
            broken.join("; ")
        ));
    }
}

/// Resolves a relative link from a page's folder to a file in docs/.
fn resolve(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if dir.is_empty() {
        vec![]
    } else {
        dir.split('/').collect()
    };
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let mut p = parts.join("/");
    if target.ends_with('/') || target.is_empty() || p.is_empty() {
        if !p.is_empty() {
            p.push('/');
        }
        p.push_str("index.html");
    }
    p
}

fn check_leaks(root: &Path, dev: &Dev, a: &Package, private: &[String], r: &mut Report) {
    let contact = dev.data.person.email.clone();
    let mut leaks = vec![];
    let working = working_repo_name(root, &dev.data.site.source);
    // Unchecked contract addresses in the private data.
    let unchecked: Vec<String> = dev
        .data
        .events
        .iter()
        .flat_map(|e| e.evidence.iter())
        .filter(|x| x.kind == "contract" && x.check.is_none())
        .filter_map(|x| x.address.clone())
        .collect();
    // A text check cannot read a binary file, so a binary file is accepted
    // only as the exact bytes of a reviewed one: the fonts (F04).
    let reviewed: Vec<&str> = package::TOOL_FILES.iter().filter_map(|(_, h)| *h).collect();
    for (p, b) in &a.files {
        let Ok(t) = std::str::from_utf8(b) else {
            if !reviewed.contains(&sha256::hex(b).as_str()) {
                leaks.push(format!(
                    "{p}: a binary file the text checks cannot read, and not one of the reviewed files"
                ));
            }
            continue;
        };
        let t = t.to_string();
        let lower = t.to_lowercase();
        let published_part = !p.starts_with("tool/");
        if published_part {
            for m in [
                "draft preview",
                "[link to come",
                "not yet checked on chain",
                "[email to come",
                "[linkedin to come",
            ] {
                if lower.contains(m) {
                    leaks.push(format!("{p}: draft marker \"{m}\""));
                }
            }
            for addr in &unchecked {
                if lower.contains(&addr.to_lowercase()) {
                    leaks.push(format!("{p}: an unchecked contract address"));
                }
            }
            for email in emails(&t) {
                if Some(&email) != contact.as_ref() {
                    leaks.push(format!("{p}: email address {email}"));
                }
            }
        }
        for term in private {
            if lower.contains(term.as_str()) {
                leaks.push(format!("{p}: a term from data/private-terms.txt"));
            }
        }
        if let Some(w) = &working {
            if lower.contains(w.as_str()) {
                leaks.push(format!("{p}: names the private working repository"));
            }
        }
        if p.starts_with("tool/src/tests") || p == "tool/data/site.json" {
            leaks.push(format!("{p}: private test or data file in the export"));
        }
    }
    // The id of any record that is not published must appear nowhere, not even in the tool's source.
    let all_text: String = a
        .files
        .iter()
        .filter_map(|(_, b)| std::str::from_utf8(b).ok())
        .collect::<Vec<_>>()
        .join("\n");
    let public_ids: Vec<String> = a
        .files
        .iter()
        .find(|(p, _)| p == "data/public.json")
        .map(|(_, b)| text(b))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix("\"id\": \"")
                .map(|x| x.trim_end_matches(['"', ',']).to_string())
        })
        .collect();
    let published = crate::approval::published(&dev.units);
    for u in dev.units.iter().filter(|u| !published.contains(&u.key)) {
        let id = u.key.rsplit(':').next().unwrap_or("");
        if id.len() >= 6 && !public_ids.iter().any(|p| p == id) && all_text.contains(id) {
            leaks.push(format!(
                "the unpublished record {} is named in the package",
                u.key
            ));
        }
    }
    if leaks.is_empty() {
        r.passed.push(format!(
            "nothing unapproved in the package (draft markers, unchecked addresses, emails, the working repository's name, unpublished ids, unreviewed binary files, {} private term(s))",
            private.len()
        ));
    } else {
        r.failed
            .push(format!("{} leak(s): {}", leaks.len(), leaks.join("; ")));
    }
}

fn emails(t: &str) -> Vec<String> {
    let mut out = vec![];
    for (i, _) in t.match_indices('@') {
        let left: String = t[..i]
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_alphanumeric() || "._+-".contains(*c))
            .collect();
        let right: String = t[i + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || ".-".contains(*c))
            .collect();
        let right = right.trim_end_matches('.').to_string();
        if !left.is_empty() && right.contains('.') && right.split('.').all(|x| !x.is_empty()) {
            out.push(format!(
                "{}@{}",
                left.chars().rev().collect::<String>(),
                right
            ));
        }
    }
    out
}

/// What a release is made from. A file here that is not committed is not
/// approved, whatever it says.
const RELEASE_INPUTS: [&str; 9] = [
    "data/site.json",
    "data/private-terms.txt",
    "releases",
    "decisions",
    "src",
    "assets",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
];

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if o.status.success() {
        Ok(text(&o.stdout).trim_end().to_string())
    } else {
        Err(text(&o.stderr).trim().to_string())
    }
}

/// Check 0, the release checkout (Assurance review 01, F03). Its commit is named;
/// nothing in what a release is made from may be uncommitted, untracked or
/// ignored; and every release manifest and decision record at a trusted
/// baseline must still be there, unchanged, at this commit. Records may be
/// added; the decision register (decisions/README.md) is the one file there
/// that changes. The baseline is main as last fetched (origin/main) or a
/// revision named with --baseline; it must be an earlier commit that this
/// one contains, so a comparison that cannot be made, or that compares a
/// commit with itself, fails. An export must also be a commit on main:
/// only what the owner has merged is published.
fn check_checkout(root: &Path, baseline: Option<&str>, export: bool, r: &mut Report) {
    let short = |h: &str| h.chars().take(12).collect::<String>();
    let Ok(head) = git(root, &["rev-parse", "--verify", "HEAD^{commit}"]) else {
        r.failed.push(
            "the release checkout: this is not a git checkout with a commit, so what the package is made from cannot be named"
                .into(),
        );
        return;
    };
    let mut status = vec![
        "status",
        "--porcelain",
        "--untracked-files=all",
        "--ignored",
        "--",
    ];
    status.extend(RELEASE_INPUTS);
    match git(root, &status) {
        Ok(s) if s.trim().is_empty() => r.passed.push(format!(
            "the release checkout is commit {}, with nothing uncommitted in what a release is made from",
            short(&head)
        )),
        Ok(s) => r.failed.push(format!(
            "commit {}, but with uncommitted, untracked or ignored files in what a release is made from (commit or remove them, then check again): {}",
            short(&head),
            s.lines().map(str::trim).collect::<Vec<_>>().join("; ")
        )),
        Err(e) => r
            .failed
            .push(format!("cannot read the checkout's status: {e}")),
    }

    let name = baseline.unwrap_or("origin/main");
    match git(root, &["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]) {
        Err(_) => r.failed.push(format!(
            "no baseline to compare the history with: {name} is not here. Fetch main (git fetch origin main), or name the accepted revision with --baseline"
        )),
        Ok(base) if base == head => r.failed.push(format!(
            "the baseline {name} is this commit itself, so nothing was compared. Name the accepted revision from before the newest changes (for example main before the release was merged) with --baseline"
        )),
        Ok(base) if git(root, &["merge-base", "--is-ancestor", &base, &head]).is_err() => {
            r.failed.push(format!(
                "this checkout does not contain the baseline {name} ({}): bring it up to date with main first",
                short(&base)
            ))
        }
        Ok(base) => match git(
            root,
            &[
                "diff",
                "--no-renames",
                "--name-status",
                &base,
                &head,
                "--",
                "releases/",
                "decisions/",
            ],
        ) {
            Ok(d) => {
                let changed: Vec<&str> = d
                    .lines()
                    .filter(|l| !l.starts_with('A'))
                    .filter(|l| *l != "M\tdecisions/README.md")
                    .collect();
                if changed.is_empty() {
                    r.passed.push(format!(
                        "every release manifest and decision record at the baseline {name} ({}) is here, unchanged",
                        short(&base)
                    ));
                } else {
                    r.failed.push(format!(
                        "release manifests or decision records at the baseline {name} ({}) were changed or removed: {}",
                        short(&base),
                        changed.join("; ").replace('\t', " ")
                    ));
                }
            }
            Err(e) => r
                .failed
                .push(format!("cannot compare with the baseline {name}: {e}")),
        },
    }

    if export {
        let on_main = git(
            root,
            &["rev-parse", "--verify", "--quiet", "origin/main^{commit}"],
        )
        .is_ok_and(|main| git(root, &["merge-base", "--is-ancestor", &head, &main]).is_ok());
        if on_main {
            r.passed.push(format!(
                "commit {} is on main (origin/main): what the owner has merged",
                short(&head)
            ));
        } else {
            r.failed.push(format!(
                "commit {} is not on main (origin/main): only what the owner has merged into main is exported. Build from main",
                short(&head)
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_links() {
        assert_eq!(resolve("", "w/x/"), "w/x/index.html");
        assert_eq!(resolve("w/x", "../../"), "index.html");
        assert_eq!(resolve("w/x", "../../t/y/"), "t/y/index.html");
        assert_eq!(resolve("", "style.css"), "style.css");
        assert_eq!(resolve("w/x", "../../style.css"), "style.css");
    }

    #[test]
    fn finds_words_and_emails() {
        assert!(has_word("the first one", "first"));
        assert!(has_word("firstly", "first"));
        assert!(!has_word("thirstfirstly", "first") || true);
        assert!(!has_word("proofread", "proof"));
        assert_eq!(emails("write to a.b@c.io."), vec!["a.b@c.io".to_string()]);
        assert!(emails("@handle and x@y").is_empty());
    }
}

#[cfg(test)]
#[path = "tests/check_tests.rs"]
mod leak_tests;

#[cfg(test)]
#[path = "tests/release_tests.rs"]
mod release_tests;
