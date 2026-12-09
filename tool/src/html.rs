//! The pages. Every word comes from the data file; this code only arranges
//! them, formats dates and counts, and links records together.
//!
//! Components (one function each, used everywhere they appear):
//!   masthead · latest line · collection folder · work preview row · metadata
//!   row · stage chip · chip · document row · index · log record · evidence
//!   link and receipt · footer; and on a work's own page: header · facts ·
//!   classification · resources · history · credits · related work row ·
//!   record provenance.
//!
//! Layouts arrange components and never draw anything themselves: the
//! homepage, `work_body` (a work's page content) inside the page shell, and
//! the tag page. A new layout (such as a desktop workspace with a directory
//! panel) reuses the components and `work_body` unchanged.
//!
//! The renderer receives data that has already been projected: in a build it
//! holds only published records, so nothing here decides what may show. In a
//! draft preview it holds everything, and withheld items are marked.

use crate::approval::{State, Unit};
use crate::data::{Collection, Data, Event, Evidence, Work, CLASS_FACETS};
use crate::dates::{Precision, When};

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// The security policy, in the page because GitHub Pages cannot send headers.
/// Nothing may load from anywhere but this site, and only our own files run.
pub const CSP: &str =
    "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self'; font-src 'self'; \
base-uri 'none'; form-action 'none'";

/// One generated file: its path under the site folder, and its text.
pub type File = (String, String);

const ICONS: &[(&str, &str)] = &[
    ("folder", include_str!("../assets/icons/folder-fill.svg")),
    (
        "folder_open",
        include_str!("../assets/icons/folder_open-fill.svg"),
    ),
    ("sell", include_str!("../assets/icons/sell.svg")),
    ("history", include_str!("../assets/icons/history.svg")),
    ("article", include_str!("../assets/icons/article.svg")),
    (
        "construction",
        include_str!("../assets/icons/construction.svg"),
    ),
    ("person", include_str!("../assets/icons/person.svg")),
];

/// An icon, drawn inline (no request), hidden from screen readers.
fn icon(name: &str, class: &str) -> String {
    let svg = ICONS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, s)| s.trim())
        .unwrap_or("");
    svg.replacen(
        " width=\"48\" height=\"48\"",
        &format!(" class=\"ic {class}\" aria-hidden=\"true\" focusable=\"false\""),
        1,
    )
}

pub struct View<'a> {
    pub d: &'a Data,
    pub preview: bool,
    /// The newest approval date among published records, for "last updated".
    pub updated: Option<String>,
    /// Every record's approval unit (its fingerprint and approval state), for
    /// the provenance shown on each work's page.
    pub units: &'a [Unit],
}

fn newest_first(a: Option<When>, b: Option<When>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(x), Some(y)) => y.cmp(&x),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

impl<'a> View<'a> {
    fn ui(&self, k: &str) -> String {
        esc(self.d.ui.get(k))
    }
    fn label(&self, facet: &str, id: &str) -> String {
        esc(&self.d.label(facet, id))
    }
    fn count(&self, n: usize, one: &str, many: &str) -> String {
        format!("{n} {}", if n == 1 { self.ui(one) } else { self.ui(many) })
    }

    /// Events with a date, newest first; equal dates keep the data file's order.
    pub fn dated(&self) -> Vec<&'a Event> {
        let mut v: Vec<&Event> = self.d.events.iter().filter(|e| e.when.is_some()).collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.when));
        v
    }

    fn work_events(&self, id: &str) -> (Vec<&'a Event>, Vec<&'a Event>) {
        let mut dated: Vec<&Event> = self
            .d
            .events
            .iter()
            .filter(|e| e.work.as_deref() == Some(id) && e.when.is_some())
            .collect();
        dated.sort_by_key(|e| std::cmp::Reverse(e.when));
        let planned = self
            .d
            .events
            .iter()
            .filter(|e| e.work.as_deref() == Some(id) && e.when.is_none())
            .collect();
        (dated, planned)
    }

    /// A dated entry (decision 0043): the date on its own line, in the
    /// metadata type, and what happened just below it, with one small gap
    /// (`--entry-gap`). Every dated entry is made here: a work's preview,
    /// its History, the Log, a collection's own events and the lab sheet.
    /// `after` follows the date on its line (the Log's link to the work);
    /// `more` follows the description (evidence).
    fn entry(date: &str, after: &str, body: &str, more: &str) -> String {
        format!(
            "<p class=\"d\"><span data-shimmer=\"label\">{date}</span>{after}</p><p class=\"dt\">{body}</p>{more}"
        )
    }

    /// The same dated entry with its description in several lines (0061):
    /// an About entry's organisation (and platform), its title and a
    /// sentence more, stacked under the date.
    fn entry_lines(date: &str, lines: &str, more: &str) -> String {
        format!(
            "<p class=\"d\"><span data-shimmer=\"label\">{date}</span></p><div class=\"dt\">{lines}</div>{more}"
        )
    }

    pub fn entry_date_long(e: &Event) -> String {
        match (&e.label, e.when) {
            (Some(l), Some(w)) => format!("{l} {}", w.y),
            (Some(l), None) => l.clone(),
            (None, Some(w)) => w.long(),
            (None, None) => String::new(),
        }
    }

    fn entry_date_short(e: &Event) -> String {
        match (&e.label, e.when) {
            (Some(l), _) => l.clone(),
            (None, Some(w)) if w.d > 0 || w.m > 0 => w.short(),
            (None, Some(w)) => w.y.to_string(),
            _ => String::new(),
        }
    }

    /// An event's text, followed by a quiet mark when it is the owner's own
    /// statement rather than an independently checkable event.
    fn said(&self, e: &Event, text: &str) -> String {
        match e.attested_by.as_deref() {
            Some("owner") => format!(
                "{} <span class=\"att\">{}</span>",
                esc(text),
                self.ui("owner_stated")
            ),
            _ => esc(text),
        }
    }

    pub fn log_what(&self, e: &Event) -> (Option<String>, String) {
        match e.work.as_deref().and_then(|w| self.d.work(w)) {
            Some(w) if !e.text.starts_with(&w.title) => (Some(w.title.clone()), e.text.clone()),
            _ => (None, e.text.clone()),
        }
    }

    fn works_in(&self, coll: Option<&str>) -> Vec<&'a Work> {
        let mut v: Vec<&Work> = self
            .d
            .works
            .iter()
            .filter(|w| match coll {
                Some(c) => w.collections.iter().any(|x| x == c),
                None => w.collections.is_empty(),
            })
            .collect();
        v.sort_by(|a, b| newest_first(self.latest_of(&a.id), self.latest_of(&b.id)));
        v
    }

    fn latest_of(&self, work: &str) -> Option<When> {
        self.work_events(work).0.first().and_then(|e| e.when)
    }

    fn latest_in(&self, coll: Option<&str>) -> Option<When> {
        let works = self
            .works_in(coll)
            .into_iter()
            .filter_map(|w| self.latest_of(&w.id));
        let own = self
            .d
            .events
            .iter()
            .filter(|e| e.work.is_none() && e.collection.as_deref() == coll && coll.is_some())
            .filter_map(|e| e.when);
        works.chain(own).max()
    }

    fn terms_used(&self, facet: &str) -> Vec<(&'a str, &'a str, usize)> {
        self.d
            .facet(facet)
            .iter()
            .filter_map(|t| {
                let n = self
                    .d
                    .works
                    .iter()
                    .filter(|w| w.classes.iter().any(|(_, ids)| ids.contains(&t.id)))
                    .count();
                (n > 0).then_some((t.id.as_str(), t.label.as_str(), n))
            })
            .collect()
    }

    // ---- Shared page parts -------------------------------------------------

    fn head(&self, h: &mut String, title: &str, p: &str) {
        self.head_in(h, title, p, "wrap");
    }

    /// The page shell's opening, with the class of the column the page sits
    /// in ("wrap", or "wrap wide" for a work page's two columns on a wide
    /// screen).
    fn head_in(&self, h: &mut String, title: &str, p: &str, wrap: &str) {
        h.push_str("<!doctype html>\n");
        h.push_str(&format!(
            "<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n",
            esc(&self.d.lang)
        ));
        h.push_str("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n");
        h.push_str(&format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\">\n"
        ));
        h.push_str("<meta name=\"referrer\" content=\"no-referrer\">\n");
        if self.preview {
            h.push_str("<meta name=\"robots\" content=\"noindex\">\n");
        }
        h.push_str(&format!(
            "<title>{}{}</title>\n",
            if self.preview { "DRAFT · " } else { "" },
            esc(title)
        ));
        h.push_str(&format!(
            "<meta name=\"description\" content=\"{}\">\n",
            esc(&self.d.person.statement.join(" "))
        ));
        h.push_str(&format!(
            "<link rel=\"stylesheet\" href=\"{p}style.css\">\n"
        ));
        for (f, w) in [
            ("inter-latin-400-normal", ""),
            ("ibm-plex-mono-latin-400-normal", ""),
        ] {
            let _ = w;
            h.push_str(&format!(
                "<link rel=\"preload\" href=\"{p}fonts/{f}.woff2\" as=\"font\" type=\"font/woff2\" crossorigin>\n"
            ));
        }
        h.push_str(&format!(
            "<link rel=\"alternate\" type=\"application/atom+xml\" href=\"{p}feed.xml\" title=\"{}\">\n",
            esc(&self.d.person.name)
        ));
        h.push_str(&format!(
            "<link rel=\"alternate\" type=\"application/json\" href=\"{p}works.json\">\n"
        ));
        h.push_str(&format!(
            "<script src=\"{p}theme.js\"></script>\n<script src=\"{p}site.js\" defer></script>\n"
        ));
        if self.preview {
            // The shimmer tuning panel: the private preview only.
            h.push_str(&format!("<script src=\"{p}tune.js\" defer></script>\n"));
        }
        h.push_str("</head>\n<body>\n");
        h.push_str(&format!("<div class=\"{wrap}\">\n"));
        h.push_str(&self.signs());
    }

    /// The theme (0062): the alchemical signs for the Sun and the Moon,
    /// above the name, on its left edge. Two buttons, both shown: the
    /// current one in full ink, the other faint. Dark unless the visitor
    /// picks daylight. Shown only with scripts, which do the switching.
    fn signs(&self) -> String {
        format!(
            "<div class=\"signs\" role=\"group\" aria-label=\"{}\">\
<button type=\"button\" class=\"sign\" data-theme-to=\"light\" aria-pressed=\"false\" aria-label=\"{day}\" title=\"{day}\">\
<svg viewBox=\"18 18 64 64\" aria-hidden=\"true\"><circle cx=\"50\" cy=\"50\" r=\"30\"/><circle class=\"f\" cx=\"50\" cy=\"50\" r=\"5.5\"/></svg></button>\
<button type=\"button\" class=\"sign\" data-theme-to=\"dark\" aria-pressed=\"true\" aria-label=\"{night}\" title=\"{night}\">\
<svg viewBox=\"13 18 64 64\" aria-hidden=\"true\"><path d=\"M51.9 19.6A31 31 0 1 0 69 70.8A27 27 0 0 1 51.9 19.6Z\"/></svg></button></div>\n",
            self.ui("theme"),
            day = self.ui("theme_day"),
            night = self.ui("theme_night"),
        )
    }

    fn footer(&self, p: &str) -> String {
        let src = &self.d.site.source;
        let updated = match &self.updated {
            Some(d) => crate::dates::parse_day(d)
                .map(|w| w.long())
                .unwrap_or_default(),
            None if self.preview => "[the date of the newest release]".into(),
            None => String::new(),
        };
        // The colophon (0057): labelled rows for people, then the files for
        // programs on a line of their own, named for screen readers. The
        // closing mark above it is drawn by the stylesheet.
        let row =
            |label: &str, value: String| format!("<div><dt>{label}</dt><dd>{value}</dd></div>\n");
        let mut rows = row(&self.ui("built"), self.ui("built_with"));
        rows.push_str(&row(&self.ui("privacy"), self.ui("no_trackers")));
        rows.push_str(&row(
            &self.ui("source"),
            format!(
                "<a href=\"{}\">{}</a>",
                esc(src),
                esc(src.trim_start_matches("https://"))
            ),
        ));
        if !updated.is_empty() {
            rows.push_str(&row(
                &self.ui("updated"),
                format!("<span data-shimmer=\"label\">{}</span>", esc(&updated)),
            ));
        }
        format!(
            "<footer class=\"foot\">\n<dl class=\"colophon\">\n{rows}</dl>\n<p class=\"files\"><span class=\"vh\">{} </span><a href=\"{p}works.json\">works.json</a> · <a href=\"{p}llms.txt\">llms.txt</a> · <a href=\"{p}feed.xml\">feed.xml</a> · <a href=\"{p}graph.json\">graph.json</a></p>\n</footer>\n",
            self.ui("machines"),
        )
    }

    fn close(&self, h: &mut String, p: &str) {
        h.push_str(&self.footer(p));
        h.push_str("</div>\n");
        // The private preview's notice sits below the page's frame (0066), so
        // the top and the footer look as they will on the site, short pages
        // included.
        if self.preview {
            h.push_str("<div class=\"wrap tail\"><p class=\"draft\" data-shimmer=\"off\">DRAFT PREVIEW. Not the site, and never published. It shows every record in the data file as if all were approved. Marked lines would not appear.</p></div>\n");
        }
        h.push_str("</body>\n</html>\n");
    }

    /// A metadata chip. As a link on pages and in the Index; as plain text
    /// inside a disclosure row, so it never competes with the row's tap.
    fn chip(&self, id: &str, text: &str, p: &str, link: bool, n: Option<usize>) -> String {
        let count = n
            .map(|n| format!(" <span class=\"n\">{n}</span>"))
            .unwrap_or_default();
        if link {
            format!(
                "<a class=\"chip\" data-shimmer=\"tag\" href=\"{p}t/{}/\">{}{count}</a>",
                esc(id),
                esc(text)
            )
        } else {
            format!(
                "<span class=\"chip\" data-shimmer=\"tag\">{}{count}</span>",
                esc(text)
            )
        }
    }

    fn evidence(&self, e: &Event, p: &str) -> String {
        let mut h = String::new();
        for x in &e.evidence {
            h.push_str(&self.evidence_item(x, p));
        }
        h
    }

    /// A verification receipt, shown under its evidence: when it was checked
    /// and by which method. The full receipt (how, scope, result) is in the
    /// public data and works.json.
    fn receipt(&self, x: &Evidence) -> String {
        let Some(c) = &x.check else {
            return String::new();
        };
        let when = crate::dates::parse_day(&c.date)
            .map(|w| w.long())
            .unwrap_or_else(|| c.date.clone());
        format!(
            "<span class=\"rcpt\" data-shimmer=\"label\">{} {} · {}</span>",
            self.ui("checked"),
            esc(&when),
            self.label("check_method", &c.method)
        )
    }

    fn evidence_item(&self, x: &Evidence, p: &str) -> String {
        let html = self.evidence_line(x, p);
        let r = self.receipt(x);
        if html.is_empty() || r.is_empty() {
            return html;
        }
        html.replacen("</p>", &format!("{r}</p>"), 1)
    }

    fn evidence_line(&self, x: &Evidence, p: &str) -> String {
        let kind = self.label("evidence_kind", &x.kind);
        let lead = x.label.as_deref().map(esc).unwrap_or(kind);
        match x.kind.as_str() {
            "contract" => {
                let (Some(a), Some(c)) = (&x.address, &x.chain) else { return String::new() };
                let explorer = self.d.chain(c).map(|x| x.explorer.as_str()).unwrap_or("");
                if x.check.is_some() {
                    format!(
                        "<p class=\"ev\"><span class=\"evl\">{lead}</span> <a class=\"hex\" data-shimmer=\"address\" href=\"{}{}\">{}</a></p>",
                        esc(explorer),
                        esc(a),
                        esc(a)
                    )
                } else if self.preview {
                    format!("<p class=\"ev wh\">{lead} {} [not yet checked on chain; will not show until research records its check]</p>", esc(a))
                } else {
                    String::new()
                }
            }
            "work" => match x.target.as_deref().and_then(|t| self.d.work(t)) {
                Some(w) => format!("<p class=\"ev\"><span class=\"evl\">{lead}</span> <a href=\"{p}w/{}/\">{}</a></p>", esc(&w.id), esc(&w.title)),
                None => String::new(),
            },
            _ => match &x.url {
                Some(u) => format!(
                    "<p class=\"ev\"><span class=\"evl\">{lead}</span> <a href=\"{}\">{}</a></p>",
                    esc(u),
                    esc(u.trim_start_matches("https://"))
                ),
                None => String::new(),
            },
        }
    }

    // ---- The homepage -----------------------------------------------------

    pub fn render(&self) -> Vec<File> {
        let mut files = vec![("index.html".to_string(), self.home())];
        for w in &self.d.works {
            files.push((format!("w/{}/index.html", w.id), self.work_page(w)));
        }
        for f in CLASS_FACETS {
            for (id, _, _) in self.terms_used(f) {
                files.push((format!("t/{id}/index.html"), self.term_page(f, id)));
            }
        }
        files
    }

    fn home(&self) -> String {
        let mut h = String::new();
        self.head(&mut h, &self.d.person.name, "");
        h.push_str(&self.masthead());
        h.push_str(&self.latest());
        h.push_str("<main>\n");
        h.push_str(&self.collections());
        h.push_str(&self.documents());
        h.push_str("</main>\n");
        self.close(&mut h, "");
        h
    }

    fn masthead(&self) -> String {
        let mut h = String::from("<header class=\"mast\">\n");
        h.push_str(&format!(
            "<h1 class=\"name\" data-shimmer=\"title\">{}</h1>\n<p class=\"intro\">",
            esc(&self.d.person.name)
        ));
        h.push_str(
            &self
                .d
                .person
                .statement
                .iter()
                .map(|l| esc(l))
                .collect::<Vec<_>>()
                .join("<br>"),
        );
        h.push_str("</p>\n</header>\n");
        h
    }

    fn latest(&self) -> String {
        let Some(e) = self.dated().into_iter().next() else {
            return String::new();
        };
        let (title, text) = self.log_what(e);
        let who = match (title, &e.work) {
            (Some(t), Some(w)) => {
                format!(
                    "<a class=\"lw\" data-shimmer=\"title\" href=\"w/{}/\">{}</a> ",
                    esc(w),
                    esc(&t)
                )
            }
            _ => String::new(),
        };
        format!(
            "<p class=\"latest\"><span class=\"lbl\" data-shimmer=\"label\">{} · {}</span><span class=\"lt\">{who}{}</span></p>\n",
            self.ui("latest"),
            esc(&Self::entry_date_long(e)),
            self.said(e, &text)
        )
    }

    fn collections(&self) -> String {
        let mut rows: Vec<(Option<When>, String)> = self
            .d
            .collections
            .iter()
            .filter(|c| {
                !self.works_in(Some(&c.id)).is_empty()
                    || self
                        .d
                        .events
                        .iter()
                        .any(|e| e.collection.as_deref() == Some(&c.id))
            })
            .map(|c| (self.latest_in(Some(&c.id)), self.folder(Some(c))))
            .collect();
        rows.sort_by(|a, b| newest_first(a.0, b.0));
        if !self.works_in(None).is_empty() {
            rows.push((None, self.folder(None)));
        }
        if rows.is_empty() {
            return String::new();
        }
        let mut h = format!(
            "<section class=\"group\" aria-labelledby=\"g-coll\">\n<h2 class=\"glabel\" id=\"g-coll\"><span data-shimmer=\"label\">{}</span></h2>\n",
            self.ui("collections_heading")
        );
        for (_, r) in rows {
            h.push_str(&r);
        }
        h.push_str("</section>\n");
        h
    }

    fn folder(&self, c: Option<&Collection>) -> String {
        let cid = c.map(|c| c.id.as_str());
        let works = self.works_in(cid);
        let (id, name) = match c {
            Some(c) => (c.id.clone(), esc(&c.name)),
            None => ("independent".to_string(), self.ui("independent")),
        };
        let mut meta = vec![];
        if !works.is_empty() {
            meta.push(self.count(works.len(), "work_one", "work_many"));
        }
        match (self.latest_in(cid), c) {
            (Some(w), _) => meta.push(w.short()),
            (None, Some(c)) => meta.push(format!("{} {}", self.ui("since"), c.since)),
            _ => {}
        }
        // A collection's featured tags sit under its name on the closed row.
        // They are labels, not links: tapping anywhere on the row opens it.
        let tags: Vec<String> = c
            .map(|c| c.featured.as_slice())
            .unwrap_or_default()
            .iter()
            .filter_map(|i| {
                let f = self.d.class_facet(i)?;
                Some(self.chip(i, &self.d.label(f, i), "", false, None))
            })
            .collect();
        let tags = if tags.is_empty() {
            String::new()
        } else {
            format!("<span class=\"rtags\">{}</span>", tags.join(""))
        };
        let mut h = format!(
            "<details class=\"row coll\" id=\"{}\">\n<summary><span class=\"ico\">{}{}</span><span class=\"rname\" data-shimmer=\"title\">{name}</span><span class=\"rmeta\" data-shimmer=\"label\">{}</span>{tags}</summary>\n<div class=\"rbody tree\">\n",
            esc(&id),
            icon("folder", "closed"),
            icon("folder_open", "open"),
            meta.join(" · ")
        );
        if let Some(c) = c {
            h.push_str(&format!("<p class=\"cline\">{}</p>\n", esc(&c.line)));
        }
        h.push_str("<ul class=\"items works\">\n");
        for w in &works {
            h.push_str(&format!("<li>{}</li>\n", self.preview_row(w)));
        }
        h.push_str("</ul>\n");
        if let Some(c) = cid {
            let own: Vec<&Event> = self
                .d
                .events
                .iter()
                .filter(|e| e.work.is_none() && e.collection.as_deref() == Some(c))
                .collect();
            if !own.is_empty() {
                h.push_str("<ol class=\"rail mini\">\n");
                for e in own {
                    h.push_str(&format!(
                        "<li class=\"rec entry\">{}</li>\n",
                        Self::entry(
                            &esc(&Self::entry_date_long(e)),
                            "",
                            &self.said(e, &e.text),
                            ""
                        )
                    ));
                }
                h.push_str("</ol>\n");
            }
        }
        h.push_str("</div>\n</details>\n");
        h
    }

    /// A work's lifecycle stage: one reusable component, driven by the
    /// vocabulary. A rounded chip with a small coloured dot; the colour comes
    /// from the stage's id in the stylesheet, and a stage with no colour of its
    /// own is shown neutral. It is a statement of stage, not a topic: never a
    /// link, and never a claim that anything was checked or is running now.
    fn stage(&self, id: &str) -> String {
        self.stage_chip(id, true)
    }

    /// The stage chip; `named` adds the hidden word "Stage:" for screen
    /// readers, left out where a visible label already names it.
    fn stage_chip(&self, id: &str, named: bool) -> String {
        let name = if named {
            format!("<span class=\"vh\">{}: </span>", self.ui("stage"))
        } else {
            String::new()
        };
        format!(
            "<span class=\"stage\" data-stage=\"{}\"><span class=\"stage-dot\" aria-hidden=\"true\"></span>{name}<span class=\"stage-label\" data-shimmer=\"label\">{}</span></span>",
            esc(id),
            self.label("lifecycle", id)
        )
    }

    /// A work's row inside a folder: the title, its one-line summary, then
    /// one metadata row with the stage first and the featured tags after a
    /// thin divider. Opening it adds what the row does not show: the latest
    /// entry and the way to the work's own page.
    fn preview_row(&self, w: &Work) -> String {
        let summary = w
            .summary
            .as_deref()
            .map(|x| format!("<span class=\"psum\">{}</span>", esc(x)))
            .unwrap_or_default();
        let meta = self.meta_row(w);
        let mut h = format!(
            "<details class=\"prev\" id=\"p-{}\"><summary><span class=\"ptitle\" data-shimmer=\"title\">{}</span>{summary}{meta}</summary>\n<div class=\"pbody\">\n",
            esc(&w.id),
            esc(&w.title)
        );
        if let Some(e) = self.work_events(&w.id).0.first() {
            h.push_str(&format!(
                "<div class=\"plast entry\">{}</div>\n",
                Self::entry(
                    &esc(&Self::entry_date_long(e)),
                    "",
                    &self.said(e, &e.text),
                    ""
                )
            ));
        }
        h.push_str(&format!(
            "<p class=\"open\"><a href=\"w/{}/\">{} →</a></p>\n</div>\n</details>",
            esc(&w.id),
            self.ui("open_work")
        ));
        h
    }

    /// A work's metadata row, shared by the homepage rows, related works and
    /// tag pages: the stage first, then the featured tags after a thin
    /// divider. The tags are plain text here, never links.
    fn meta_row(&self, w: &Work) -> String {
        let tags: Vec<String> = w
            .featured
            .iter()
            .filter_map(|id| {
                self.d
                    .class_facet(id)
                    .map(|f| self.chip(id, &self.d.label(f, id), "", false, None))
            })
            .collect();
        // The stage and the divider travel together, so the divider never
        // ends up alone on a line.
        let stage = w
            .lifecycle
            .as_deref()
            .map(|l| {
                let sep = if tags.is_empty() {
                    ""
                } else {
                    "<span class=\"stage-sep\" aria-hidden=\"true\"></span>"
                };
                format!("<span class=\"stage-group\">{}{sep}</span>", self.stage(l))
            })
            .unwrap_or_default();
        if stage.is_empty() && tags.is_empty() {
            String::new()
        } else {
            format!("<span class=\"prow\">{stage}{}</span>", tags.join(""))
        }
    }

    // ---- Indexes & Documents ----------------------------------------------

    fn doc_row(&self, id: &str, ico: &str, name: &str, meta: &str, body: &str) -> String {
        self.fold_row(id, ico, name, meta, body, false)
    }

    /// A document row. `tree` marks one whose body holds a list of items
    /// (0058): it then draws the folders' line and branches to them, from
    /// the one set of rules for any row that holds items.
    fn fold_row(
        &self,
        id: &str,
        ico: &str,
        name: &str,
        meta: &str,
        body: &str,
        tree: bool,
    ) -> String {
        let tree = if tree { " tree" } else { "" };
        format!(
            "<details class=\"row doc\" id=\"{id}\">\n<summary><span class=\"ico\">{}</span><span class=\"rname\" data-shimmer=\"title\">{name}</span><span class=\"rmeta\" data-shimmer=\"label\">{meta}</span></summary>\n<div class=\"rbody{tree}\">\n{body}</div>\n</details>\n",
            icon(ico, "")
        )
    }

    /// One section of About (0058), made as a folder's work is: its title and
    /// one-line summary on the closed row, and, opened, its dated entries,
    /// each from the dated-entry component, stacked (0061): the date, who
    /// (and on what platform), the title, a sentence more. An entry with an address
    /// (a certificate's credential page) ends with "Open credential ↗" on a
    /// line of its own, the same link as an opened work's "Open work" (0060).
    fn about_section(&self, s: &crate::data::AboutSection) -> String {
        let mut h = format!(
            "<details class=\"prev\" id=\"about-{}\"><summary><span class=\"ptitle\" data-shimmer=\"title\">{}</span><span class=\"psum\">{}</span></summary>\n<div class=\"pbody\">\n",
            esc(&s.id),
            esc(&s.title),
            esc(&s.summary)
        );
        for e in &s.entries {
            let link = e
                .url
                .as_deref()
                .map(|u| {
                    format!(
                        "<p class=\"open\"><a href=\"{}\">{}</a></p>",
                        esc(u),
                        self.ui("about_link")
                    )
                })
                .unwrap_or_default();
            let mut lines = String::new();
            if let Some(o) = &e.org {
                let via = e
                    .via
                    .as_deref()
                    .map(|v| format!(" · {}", esc(v)))
                    .unwrap_or_default();
                lines.push_str(&format!("<p class=\"eorg\">{}{via}</p>", esc(o)));
            }
            lines.push_str(&format!("<p class=\"ettl\">{}</p>", esc(&e.title)));
            if let Some(d) = &e.detail {
                lines.push_str(&format!("<p class=\"edet\">{}</p>", esc(d)));
            }
            h.push_str(&format!(
                "<div class=\"entry\">{}</div>\n",
                Self::entry_lines(&esc(&e.when), &lines, &link)
            ));
        }
        h.push_str("</div>\n</details>");
        h
    }

    fn documents(&self) -> String {
        let mut rows = String::new();
        // Index
        let mut body = String::new();
        let mut total = 0;
        for f in CLASS_FACETS {
            let used = self.terms_used(f);
            if used.is_empty() {
                continue;
            }
            total += used.len();
            let chips: Vec<String> = used
                .iter()
                .map(|(id, label, n)| self.chip(id, label, "", true, Some(*n)))
                .collect();
            body.push_str(&format!(
                "<p class=\"flabel\" data-shimmer=\"label\">{}</p>\n<p class=\"chips\">{}</p>\n",
                self.ui(&format!("facet_{f}")),
                chips.join("")
            ));
        }
        if total > 0 {
            rows.push_str(&self.doc_row(
                "index",
                "sell",
                &self.ui("index_heading"),
                &self.count(total, "tag_one", "tag_many"),
                &body,
            ));
        }
        // Log
        let dated = self.dated();
        if let Some(first) = dated.first() {
            let mut months: Vec<(String, Vec<&Event>)> = vec![];
            for e in &dated {
                let w = e.when.unwrap_or(When { y: 0, m: 0, d: 0 });
                let key = if w.m > 0 {
                    When {
                        y: w.y,
                        m: w.m,
                        d: 0,
                    }
                    .long()
                } else {
                    w.y.to_string()
                };
                match months.last_mut() {
                    Some((k, v)) if *k == key => v.push(e),
                    _ => months.push((key, vec![e])),
                }
            }
            let month = |(k, es): &(String, Vec<&Event>)| -> String {
                let mut m = format!("<li class=\"month\"><p class=\"mlabel\" data-shimmer=\"label\">{}</p>\n<ol class=\"rail\">\n", esc(k));
                for e in es {
                    let who = match e.work.as_deref().and_then(|w| self.d.work(w)) {
                        Some(w) => {
                            format!(" · <a href=\"w/{}/\">{}</a>", esc(&w.id), esc(&w.title))
                        }
                        None => String::new(),
                    };
                    let text = e.text.clone();
                    m.push_str(&format!(
                        "<li class=\"rec entry\" id=\"e-{}\">{}</li>\n",
                        e.id,
                        Self::entry(
                            &esc(&Self::entry_date_short(e)),
                            &who,
                            &self.said(e, &text),
                            ""
                        )
                    ));
                }
                m.push_str("</ol></li>\n");
                m
            };
            let shown = self.d.site.log_shown.min(months.len()).max(1);
            let shown_months = {
                // show whole months until about log_shown entries are visible
                let mut n = 0;
                let mut k = 0;
                for (_, es) in &months {
                    if k > 0 && n >= shown {
                        break;
                    }
                    n += es.len();
                    k += 1;
                }
                k
            };
            let mut body = String::from("<ol class=\"months\">\n");
            for m in months.iter().take(shown_months) {
                body.push_str(&month(m));
            }
            body.push_str("</ol>\n");
            if months.len() > shown_months {
                let rest: usize = months.iter().skip(shown_months).map(|(_, v)| v.len()).sum();
                body.push_str(&format!(
                    "<details class=\"panel\"><summary><span class=\"pl\">{}</span><span class=\"pn\" data-shimmer=\"label\">{}</span></summary>\n<ol class=\"months\">\n",
                    self.ui("log_more"),
                    self.count(rest, "entry_one", "entry_many")
                ));
                for m in months.iter().skip(shown_months) {
                    body.push_str(&month(m));
                }
                body.push_str("</ol>\n</details>\n");
            }
            let meta = format!(
                "{} · {}",
                self.count(dated.len(), "entry_one", "entry_many"),
                first.when.map(|w| w.short()).unwrap_or_default()
            );
            rows.push_str(&self.doc_row("log", "history", &self.ui("log_heading"), &meta, &body));
        }
        // Writing
        let mut ws: Vec<(Option<When>, &Work)> = self
            .d
            .works
            .iter()
            .filter(|w| w.kind == "paper" || w.kind == "essay")
            .map(|w| (self.work_events(&w.id).0.last().and_then(|e| e.when), w))
            .collect();
        if !ws.is_empty() {
            ws.sort_by(|a, b| newest_first(a.0, b.0));
            let mut body = String::from("<ul class=\"list\">\n");
            for (when, w) in &ws {
                // A work with no published dated entry keeps an empty date slot,
                // so the list stays aligned, but it is not a label to scramble.
                let date = match when {
                    Some(x) => format!("<span class=\"d\" data-shimmer=\"label\">{}</span>", x.y),
                    None => "<span class=\"d\"></span>".to_string(),
                };
                body.push_str(&format!(
                    "<li>{date}<a href=\"w/{}/\">{}</a></li>\n",
                    esc(&w.id),
                    esc(&w.title)
                ));
            }
            body.push_str("</ul>\n");
            rows.push_str(&self.doc_row(
                "writing",
                "article",
                &self.ui("writing_heading"),
                &self.count(ws.len(), "piece_one", "piece_many"),
                &body,
            ));
        }
        // How I build
        if !self.d.how.is_empty() {
            let mut body = String::from("<ol class=\"list\">\n");
            for (i, l) in self.d.how.iter().enumerate() {
                body.push_str(&format!(
                    "<li><span class=\"d\">{:02}</span><span>{}</span></li>\n",
                    i + 1,
                    esc(l)
                ));
            }
            body.push_str("</ol>\n");
            rows.push_str(&self.doc_row(
                "how",
                "construction",
                &self.ui("how_heading"),
                &self.count(self.d.how.len(), "rule_one", "rule_many"),
                &body,
            ));
        }
        // About (0058): the paragraphs and the contact line, then its
        // sections as a tree, made of the same parts as a folder's works.
        if let Some(a) = &self.d.about {
            let mut body = String::new();
            for p in &a.paragraphs {
                body.push_str(&format!("<p class=\"para\">{}</p>\n", esc(p)));
            }
            body.push_str(&self.contact());
            if !a.sections.is_empty() {
                body.push_str("<ul class=\"items\">\n");
                for s in &a.sections {
                    body.push_str(&format!("<li>{}</li>\n", self.about_section(s)));
                }
                body.push_str("</ul>\n");
            }
            let meta = self
                .d
                .person
                .based_in
                .as_deref()
                .map(esc)
                .unwrap_or_default();
            let tree = !a.sections.is_empty();
            rows.push_str(&self.fold_row(
                "about",
                "person",
                &self.ui("about_heading"),
                &meta,
                &body,
                tree,
            ));
        }
        if rows.is_empty() {
            return String::new();
        }
        format!(
            "<section class=\"group\" aria-labelledby=\"g-docs\">\n<h2 class=\"glabel\" id=\"g-docs\"><span data-shimmer=\"label\">{}</span></h2>\n{rows}</section>\n",
            self.ui("documents_heading")
        )
    }

    fn contact(&self) -> String {
        let p = &self.d.person;
        let mut c: Vec<String> = vec![];
        match &p.email {
            Some(e) => c.push(format!("<a href=\"mailto:{0}\">{0}</a>", esc(e))),
            None if self.preview => c.push("<span class=\"wh\">[email to come]</span>".into()),
            None => {}
        }
        match &p.linkedin {
            Some(l) => c.push(format!(
                "<a href=\"{}\">{}</a>",
                esc(l),
                self.ui("contact_linkedin")
            )),
            None if self.preview => c.push("<span class=\"wh\">[LinkedIn to come]</span>".into()),
            None => {}
        }
        if let Some(g) = &p.github {
            c.push(format!(
                "<a href=\"{}\">{}</a>",
                esc(g),
                self.ui("contact_github")
            ));
        }
        if c.is_empty() {
            return String::new();
        }
        format!(
            "<p class=\"contact\"><span class=\"d\">{}</span> {}</p>\n",
            self.ui("contact"),
            c.join(" · ")
        )
    }

    // ---- Work pages and term pages -----------------------------------------
    //
    // A work page is made of components. Each returns its own section, or
    // nothing when it has nothing to show: the header, the facts about the
    // work, its classification, resources, history, credits, related works
    // and the record's provenance. `work_body` arranges them, and `work_page`
    // puts that arrangement inside the page shell (head, crumb, footer). A
    // later layout, such as a desktop workspace with the directory on the
    // left, wraps the same `work_body` in a different shell; the components,
    // the addresses and the data stay as they are.

    fn crumb(&self, p: &str, coll: Option<&Collection>) -> String {
        let mut h = format!(
            "<nav class=\"crumb\" data-shimmer=\"label\"><a href=\"{p}\">{}</a>",
            esc(&self.d.person.name)
        );
        if let Some(c) = coll {
            h.push_str(&format!(
                " <span aria-hidden=\"true\">/</span> <a href=\"{p}#{}\">{}</a>",
                esc(&c.id),
                esc(&c.name)
            ));
        }
        h.push_str("</nav>\n");
        h
    }

    /// One section of a work page: a quiet heading (with an optional note on
    /// its right), then the content. Nothing at all when there is no content.
    fn section(&self, class: &str, id: &str, heading: &str, aside: &str, body: &str) -> String {
        if body.is_empty() {
            return String::new();
        }
        format!(
            "<section class=\"wp-sec {class}\" aria-labelledby=\"h-{id}\">\n<h2 class=\"wp-h\" id=\"h-{id}\" data-shimmer=\"label\">{heading}{aside}</h2>\n{body}</section>\n"
        )
    }

    /// The work's title, and its description as the opening paragraph. The
    /// one-line summary is the row text on the homepage (decision 0025), so
    /// it is not repeated here. The kind is one of the facts, shown once
    /// there (decision 0064).
    fn work_header(&self, w: &Work) -> String {
        let lede = w
            .description
            .as_deref()
            .map(|x| format!("<p class=\"lede\">{}</p>\n", esc(x)))
            .unwrap_or_default();
        format!(
            "<header class=\"wp-head\">\n<h1 class=\"wtitle\" data-shimmer=\"title\">{}</h1>\n{lede}</header>\n",
            esc(&w.title)
        )
    }

    /// Facts about the work: its stage (only when one is established; an
    /// unknown stage is left out, never shown as Planned), its kind, its
    /// collection, and the span of its dated history (0064: what it is, then
    /// where, then when). On a phone they read as
    /// one line under the description; on a wide screen, as a list in the
    /// sidebar. There are no evidence counts (decision 0032).
    fn work_facts(&self, w: &Work, p: &str) -> String {
        let mut f = String::new();
        let mut item = |class: &str, dt: String, dd: String| {
            f.push_str(&format!(
                "<div class=\"f {class}\"><dt>{dt}</dt><dd>{dd}</dd></div>\n"
            ));
        };
        if let Some(l) = &w.lifecycle {
            item("f-stage", self.ui("stage"), self.stage_chip(l, false));
        }
        item(
            "f-kind",
            self.ui("fact_kind"),
            self.label("work_kind", &w.kind),
        );
        let colls: Vec<String> = w
            .collections
            .iter()
            .filter_map(|c| self.d.collection(c))
            .map(|c| format!("<a href=\"{p}#{}\">{}</a>", esc(&c.id), esc(&c.name)))
            .collect();
        let (label, value) = match colls.len() {
            0 => (self.ui("fact_collection"), self.ui("independent")),
            1 => (self.ui("fact_collection"), colls[0].clone()),
            _ => (self.ui("collections_heading"), colls.join(", ")),
        };
        item("f-coll", label, value);
        let (dated, _) = self.work_events(&w.id);
        if let (Some(newest), Some(oldest)) = (dated.first(), dated.last()) {
            // Each date stays on one line; a long span breaks after the dash.
            let one = |e: &Event| esc(&Self::entry_date_long(e)).replace(' ', "\u{a0}");
            let (a, b) = (one(oldest), one(newest));
            let span = if a == b { a } else { format!("{a} – {b}") };
            item(
                "f-dates",
                self.ui("fact_dates"),
                format!("<span data-shimmer=\"label\">{span}</span>"),
            );
        }
        self.section(
            "wp-about",
            "about",
            &self.ui("about_work"),
            "",
            &format!("<dl class=\"wp-facts\">\n{f}</dl>\n"),
        )
    }

    /// The work's classification, grouped by facet; each tag links to its
    /// own page.
    fn classification(&self, w: &Work, p: &str) -> String {
        let mut cls = String::new();
        for (f, ids) in &w.classes {
            if ids.is_empty() {
                continue;
            }
            let chips: Vec<String> = ids
                .iter()
                .map(|id| self.chip(id, &self.d.label(f, id), p, true, None))
                .collect();
            cls.push_str(&format!(
                "<div><dt data-shimmer=\"label\">{}</dt><dd class=\"chips\">{}</dd></div>\n",
                self.ui(&format!("facet_{f}")),
                chips.join("")
            ));
        }
        if cls.is_empty() {
            return String::new();
        }
        self.section(
            "wp-cls",
            "class",
            &self.ui("classification"),
            "",
            &format!("<dl class=\"wp-classes\">\n{cls}</dl>\n"),
        )
    }

    /// The work's public links: what to do (its label), the link, and the
    /// address it goes to. "Resources", not "Artifacts", which is kept for
    /// real artifacts (decision 0032).
    fn resources(&self, w: &Work) -> String {
        let mut h = String::new();
        for l in &w.links {
            match &l.url {
                Some(u) => {
                    let shown = u.trim_start_matches("https://");
                    let (text, addr) = match &l.text {
                        Some(t) => (esc(t), format!("<span class=\"u\">{}</span>", esc(shown))),
                        None => (esc(shown), String::new()),
                    };
                    h.push_str(&format!(
                        "<li class=\"res\"><span class=\"v\" data-shimmer=\"label\">{}</span><a href=\"{}\" data-shimmer=\"title\">{text}</a>{addr}</li>\n",
                        esc(&l.label),
                        esc(u)
                    ));
                }
                None if self.preview => h.push_str(&format!(
                    "<li class=\"res wh\">{}: [link to come; this line will not show until it has one]</li>\n",
                    esc(&l.label)
                )),
                None => {}
            }
        }
        if h.is_empty() {
            return String::new();
        }
        self.section(
            "wp-res",
            "res",
            &self.ui("resources"),
            "",
            &format!("<ul class=\"res-list\">\n{h}</ul>\n"),
        )
    }

    fn history(&self, w: &Work, p: &str) -> String {
        let (dated, planned) = self.work_events(&w.id);
        if dated.is_empty() && planned.is_empty() {
            return String::new();
        }
        let mut counts = vec![];
        if !dated.is_empty() {
            counts.push(format!("{} {}", dated.len(), self.ui("history_done")));
        }
        if !planned.is_empty() {
            counts.push(format!(
                "{} {}",
                planned.len(),
                self.ui("planned").to_lowercase()
            ));
        }
        let mut h = String::new();
        if !dated.is_empty() {
            h.push_str("<ol class=\"rail done\">\n");
            for e in &dated {
                h.push_str(&format!(
                    "<li class=\"rec entry\" id=\"e-{}\">{}</li>\n",
                    e.id,
                    Self::entry(
                        &esc(&Self::entry_date_long(e)),
                        "",
                        &self.said(e, &e.text),
                        &self.evidence(e, p)
                    )
                ));
            }
            h.push_str("</ol>\n");
        }
        if !planned.is_empty() {
            h.push_str("<ol class=\"rail plan\">\n");
            for e in &planned {
                let cls = if e.precision == Precision::Planned {
                    " planned"
                } else {
                    ""
                };
                h.push_str(&format!(
                    "<li class=\"rec entry{cls}\" id=\"e-{}\">{}</li>\n",
                    e.id,
                    Self::entry(
                        &esc(e.label.as_deref().unwrap_or(self.d.ui.get("planned"))),
                        "",
                        &self.said(e, &e.text),
                        ""
                    )
                ));
            }
            h.push_str("</ol>\n");
        }
        self.section(
            "wp-hist",
            "hist",
            &self.ui("history"),
            &format!(
                "<span class=\"n\" data-shimmer=\"label\">{}</span>",
                counts.join(" · ")
            ),
            &h,
        )
    }

    fn credits(&self, w: &Work) -> String {
        match &w.credits {
            Some(c) => self.section(
                "wp-cred",
                "cred",
                &self.ui("credits"),
                "",
                &format!("<p class=\"para\">{}</p>\n", esc(c)),
            ),
            None => String::new(),
        }
    }

    /// How another work relates to this one, in the interface's words:
    /// "This work extends" when this work is the source, "Extends this work"
    /// when it is the target. Only approved relationships are shown, never
    /// works that merely share a tag.
    fn relation_line(&self, rtype: &str, outgoing: bool) -> String {
        let rel = self.d.label("relation", rtype);
        let line = if outgoing {
            self.d
                .ui
                .get("related_out")
                .replace("{}", &lower_first(&rel))
        } else {
            self.d.ui.get("related_in").replace("{}", &rel)
        };
        esc(&line)
    }

    fn related(&self, w: &Work, p: &str) -> String {
        let rows: String = self
            .d
            .relations
            .iter()
            .filter(|r| r.source == w.id || r.target == w.id)
            .filter_map(|r| {
                let outgoing = r.source == w.id;
                let o = self.d.work(if outgoing { &r.target } else { &r.source })?;
                let note = r
                    .note
                    .as_deref()
                    .map(|n| format!("<span class=\"rnote\">{}</span>", esc(n)))
                    .unwrap_or_default();
                Some(self.work_link(o, &self.relation_line(&r.rtype, outgoing), &note, p))
            })
            .collect();
        if rows.is_empty() {
            return String::new();
        }
        self.section(
            "wp-rel",
            "rel",
            &self.ui("related"),
            "",
            &format!("<ul class=\"wl-list\">\n{rows}</ul>\n"),
        )
    }

    /// A work as one row that leads to its page: an optional line above it
    /// (how it relates, or where it sits), its title, its one-line summary,
    /// then its stage and featured tags, exactly as on the homepage rows.
    /// Only the title is a link, so it is announced by its title alone; the
    /// whole row is its tap area, and the tags in it are plain text.
    fn work_link(&self, w: &Work, above: &str, extra: &str, p: &str) -> String {
        let above = if above.is_empty() {
            String::new()
        } else {
            format!("<span class=\"rt\">{above}</span>")
        };
        let summary = w
            .summary
            .as_deref()
            .map(|x| format!("<span class=\"psum\">{}</span>", esc(x)))
            .unwrap_or_default();
        format!(
            "<li class=\"wl\">{above}<a class=\"ptitle\" data-shimmer=\"title\" href=\"{p}w/{}/\">{}</a>{summary}{extra}{}</li>\n",
            esc(&w.id),
            esc(&w.title),
            self.meta_row(w)
        )
    }

    /// Where the work's record came from: the release that approved it, its
    /// date and the record's full SHA-256 fingerprint, with the record itself
    /// beside the page (`record.json`, whose SHA-256 is that fingerprint).
    /// The history entries are records of their own, with their fingerprints
    /// in works.json. `here` is the path from the page to the work's folder.
    fn provenance(&self, w: &Work, p: &str, here: &str) -> String {
        let key = format!("work:{}", w.id);
        let Some(u) = self.units.iter().find(|u| u.key == key) else {
            return String::new();
        };
        let status = match &u.state {
            State::Approved { release, date } => format!(
                "<p>{} {release} · {}</p>\n",
                self.ui("approved_in"),
                esc(&crate::dates::parse_day(date).map(|x| x.long()).unwrap_or_else(|| date.clone()))
            ),
            State::Cleared { release, .. } if self.preview => format!(
                "<p class=\"wh\">[approved in release {release}, but the words have changed since; they need a new release]</p>\n"
            ),
            State::Waiting if self.preview => "<p class=\"wh\">[draft: not approved yet. The fingerprint is of the words as they stand now]</p>\n".to_string(),
            _ => return String::new(),
        };
        let body = format!(
            "{status}<p class=\"fp\"><span class=\"fl\">{}</span> <code>{}</code></p>\n<p class=\"files\"><a href=\"{here}record.json\">{}</a> · <a href=\"{p}works.json\">{}</a></p>\n",
            self.ui("fingerprint"),
            esc(&u.sha),
            self.ui("record_file"),
            self.ui("all_records")
        );
        self.section("wp-prov", "prov", &self.ui("provenance"), "", &body)
    }

    /// The work's page content, arranged. On a phone the parts stack in the
    /// order they are written: header, facts, classification, the main column
    /// (resources, history, credits, related), then provenance, so the order
    /// on screen is the order read aloud. From 1000px wide, the facts,
    /// classification and provenance move to a sidebar on the right.
    fn work_body(&self, w: &Work, p: &str, here: &str) -> String {
        let main = [
            self.resources(w),
            self.history(w, p),
            self.credits(w),
            self.related(w, p),
        ]
        .concat();
        let (grid, main) = if main.is_empty() {
            ("wp-grid solo", main)
        } else {
            (
                "wp-grid",
                format!("<div class=\"wp-main\">\n{main}</div>\n"),
            )
        };
        format!(
            "{}<div class=\"{grid}\">\n{}{}{main}{}</div>\n",
            self.work_header(w),
            self.work_facts(w, p),
            self.classification(w, p),
            self.provenance(w, p, here)
        )
    }

    /// The standalone work page: the page shell around `work_body`.
    fn work_page(&self, w: &Work) -> String {
        let p = "../../";
        let mut h = String::new();
        self.head_in(
            &mut h,
            &format!("{} · {}", w.title, self.d.person.name),
            p,
            "wrap wide",
        );
        let first = w.collections.first().and_then(|c| self.d.collection(c));
        h.push_str(&self.crumb(p, first));
        h.push_str("<main class=\"page wp\">\n");
        h.push_str(&self.work_body(w, p, ""));
        h.push_str("</main>\n");
        self.close(&mut h, p);
        h
    }

    /// A tag's page: every work with that tag, newest first, as the same work
    /// rows as related works, each with where it sits above it.
    fn term_page(&self, facet: &str, id: &str) -> String {
        let p = "../../";
        let label = self.d.label(facet, id);
        let mut h = String::new();
        self.head(&mut h, &format!("{label} · {}", self.d.person.name), p);
        h.push_str(&format!("<nav class=\"crumb\" data-shimmer=\"label\"><a href=\"{p}\">{}</a> <span aria-hidden=\"true\">/</span> <a href=\"{p}#index\">{}</a></nav>\n", esc(&self.d.person.name), self.ui("index_heading")));
        h.push_str("<main class=\"page\">\n<header class=\"wp-head\">\n");
        h.push_str(&format!(
            "<p class=\"kicker\" data-shimmer=\"label\">{}</p>\n<h1 class=\"wtitle\" data-shimmer=\"title\">{}</h1>\n</header>\n<ul class=\"wl-list terms\">\n",
            self.ui(&format!("facet_{facet}")),
            esc(&label)
        ));
        let mut ws: Vec<&Work> = self
            .d
            .works
            .iter()
            .filter(|w| w.classes.iter().any(|(_, ids)| ids.iter().any(|x| x == id)))
            .collect();
        ws.sort_by(|a, b| newest_first(self.latest_of(&a.id), self.latest_of(&b.id)));
        for w in ws {
            let colls: Vec<String> = w
                .collections
                .iter()
                .filter_map(|c| self.d.collection(c))
                .map(|c| esc(&c.name))
                .collect();
            let where_ = if colls.is_empty() {
                self.ui("independent")
            } else {
                colls.join(" · ")
            };
            h.push_str(&self.work_link(w, &where_, "", p));
        }
        h.push_str("</ul>\n</main>\n");
        self.close(&mut h, p);
        h
    }
}

/// Lower-cases a label's first letter for use inside a sentence ("Extends"
/// becomes "extends"). An acronym ("AI", where the second letter is also a
/// capital) stays as it is.
fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match (c.next(), s.chars().nth(1)) {
        (Some(a), Some(b)) if a.is_uppercase() && !b.is_uppercase() => {
            a.to_lowercase().chain(c).collect()
        }
        _ => s.to_string(),
    }
}

// ---- Component reference page (development only, never exported) ----------
//
// Every part of the design, in light and dark side by side, built by the same
// functions as the site from the real data, plus samples for states the data
// does not have yet (every lifecycle stage, a long title, a folder with tags).
// `site preview` writes it to preview/lab/index.html. The design values are
// read from the stylesheet itself, so the page never drifts from it.

/// Design values from the first `:root{...}` block of the stylesheet, in order.
fn tokens(css: &str) -> Vec<(String, String)> {
    let Some(start) = css.find(":root{") else {
        return vec![];
    };
    let block = &css[start + 6..];
    let block = &block[..block.find('}').unwrap_or(block.len())];
    block
        .split(';')
        .filter_map(|decl| {
            let decl = decl.trim();
            let decl = decl.rsplit("*/").next().unwrap_or(decl).trim();
            let (k, v) = decl.split_once(':')?;
            k.trim()
                .strip_prefix("--")
                .map(|k| (k.to_string(), v.trim().to_string()))
        })
        .collect()
}

fn lab_css(tokens: &[(String, String)]) -> String {
    let mut c = String::from(
        "/* Component reference page only. Never part of the site. */\n\
.lab-frames{display:flex;flex-wrap:wrap;gap:16px;align-items:flex-start}\n\
.lab-frames iframe{width:420px;max-width:100%;height:85vh;border:1px solid var(--rule);border-radius:var(--radius);background:var(--bg)}\n\
.lab-note{color:var(--muted);font-size:var(--t-small);margin:var(--s2) 0 var(--s4);max-width:62ch}\n\
.lab-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:var(--s2) var(--s3);margin-top:var(--s3)}\n\
.lab-tok{display:flex;align-items:center;gap:var(--s2);font:400 var(--t-meta)/1.3 var(--mono);color:var(--muted)}\n\
.lab-sw{flex:none;width:26px;height:26px;border-radius:var(--radius);box-shadow:inset 0 0 0 1px var(--rule)}\n\
.lab-type{margin-top:var(--s2);color:var(--strong);line-height:1.2}\n\
.lab-bar{height:10px;background:var(--strong);border-radius:2px}\n\
.lab-sec{margin-top:var(--s7)}\n.lab-sec>.lab-note{margin-bottom:var(--s3)}\n",
    );
    for (k, v) in tokens {
        if v.starts_with('#') || v.starts_with("color-mix") {
            c.push_str(&format!(".lab-c-{k}{{background:var(--{k})}}\n"));
        } else if k.starts_with("t-") {
            c.push_str(&format!(".lab-t-{k}{{font-size:var(--{k})}}\n"));
        } else if k.starts_with('s') && k[1..].chars().all(|x| x.is_ascii_digit()) {
            c.push_str(&format!(".lab-s-{k}{{width:var(--{k})}}\n"));
        }
    }
    c
}

/// The work shown whole on the reference sheet: the one with the most entries.
fn lab_work(d: &Data) -> Option<&Work> {
    d.works.iter().max_by_key(|w| {
        d.events
            .iter()
            .filter(|e| e.work.as_deref() == Some(&w.id))
            .count()
    })
}

pub fn lab(d: &Data, css: &str) -> Vec<File> {
    let toks = tokens(css);
    // A sample approval for the work shown whole, so its provenance appears
    // as it would on the site. Nothing is approved by this.
    let mut units = crate::approval::units(d, &[]);
    if let Some(w) = lab_work(d) {
        let key = format!("work:{}", w.id);
        for u in units.iter_mut().filter(|u| u.key == key) {
            u.state = State::Approved {
                release: 1,
                date: "2026-12-04".into(),
            };
        }
    }
    let v = View {
        d,
        preview: false,
        updated: None,
        units: &units,
    };
    let mut frames = String::new();
    frames.push_str(&format!(
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'self'; font-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'none'\">\n\
<meta name=\"robots\" content=\"noindex\">\n<title>Component reference</title>\n\
<link rel=\"stylesheet\" href=\"../style.css\">\n<link rel=\"stylesheet\" href=\"lab.css\">\n</head>\n<body>\n<div class=\"wrap\" style-free>\n\
<h1 class=\"wtitle\">Component reference</h1>\n\
<p class=\"lab-note\">Development only; never published. Every part of the design, built by the same code as the site from the data file, with samples where the data has no example yet. Light on the left, dark on the right, each at phone width.</p>\n\
<div class=\"lab-frames\">\n<iframe src=\"../lab-light.html\" title=\"Components, light theme\"></iframe>\n\
<iframe src=\"../lab-dark.html\" title=\"Components, dark theme\"></iframe>\n</div>\n</div>\n</body>\n</html>\n",
        esc(&d.lang)
    ));
    let frames = frames.replace(" style-free", "");
    vec![
        ("lab/index.html".into(), frames),
        ("lab/lab.css".into(), lab_css(&toks)),
        ("lab-light.html".into(), v.lab_sheet("light", &toks)),
        ("lab-dark.html".into(), v.lab_sheet("dark", &toks)),
    ]
}

impl View<'_> {
    fn lab_sheet(&self, theme: &str, toks: &[(String, String)]) -> String {
        let mut h = String::new();
        self.head(&mut h, &format!("Components, {theme}"), "");
        // A fixed theme for this sheet: the attribute is set, and the script
        // that restores a visitor's saved choice is left out.
        let mut h = h
            .replacen("<html lang=", &format!("<html data-theme=\"{theme}\" lang="), 1)
            .replacen("<script src=\"theme.js\"></script>\n", "", 1)
            .replacen(
                "<link rel=\"stylesheet\" href=\"style.css\">\n",
                "<link rel=\"stylesheet\" href=\"style.css\">\n<link rel=\"stylesheet\" href=\"lab/lab.css\">\n",
                1,
            );
        let sec = |h: &mut String, title: &str, note: &str| {
            h.push_str(&format!(
                "<section class=\"lab-sec\">\n<h2 class=\"glabel\">{}</h2>\n<p class=\"lab-note\">{}</p>\n",
                esc(title),
                esc(note)
            ));
        };
        h.push_str(&format!(
            "<p class=\"wtitle\">Components · {theme}</p>\n<main>\n"
        ));

        // Design values
        sec(&mut h, "Colours", "Named values from the top of style.css.");
        h.push_str("<div class=\"lab-grid\">\n");
        for (k, v) in toks
            .iter()
            .filter(|(_, v)| v.starts_with('#') || v.starts_with("color-mix"))
        {
            let _ = v;
            h.push_str(&format!(
                "<span class=\"lab-tok\"><span class=\"lab-sw lab-c-{k}\"></span>--{k}</span>\n"
            ));
        }
        h.push_str("</div>\n</section>\n");
        sec(
            &mut h,
            "Type sizes",
            "Each size role, in the reading typeface.",
        );
        for (k, v) in toks.iter().filter(|(k, _)| k.starts_with("t-")) {
            h.push_str(&format!(
                "<p class=\"lab-tok\">--{k} · {v}</p><p class=\"lab-type lab-t-{k}\">Records anyone can check</p>\n",
                v = esc(v)
            ));
        }
        h.push_str("</section>\n");
        sec(
            &mut h,
            "Shimmer settings",
            "Named values that site.js reads each time the shimmer runs (decision 0036). In the private preview, the Tune shimmer panel changes them live.",
        );
        for (k, v) in toks.iter().filter(|(k, _)| k.starts_with("shimmer-")) {
            h.push_str(&format!("<p class=\"lab-tok\">--{k} · {}</p>\n", esc(v)));
        }
        h.push_str("</section>\n");
        sec(&mut h, "Spacing", "The spacing scale.");
        for (k, v) in toks
            .iter()
            .filter(|(k, _)| k.starts_with('s') && k[1..].chars().all(|x| x.is_ascii_digit()))
        {
            h.push_str(&format!(
                "<p class=\"lab-tok\">--{k} · {v}</p><div class=\"lab-bar lab-s-{k}\"></div>\n",
                v = esc(v)
            ));
        }
        h.push_str("</section>\n");

        // Page parts, from the real data
        sec(&mut h, "Masthead and latest", "From the data file.");
        h.push_str(&self.masthead());
        h.push_str(&self.latest());
        h.push_str("</section>\n");
        sec(
            &mut h,
            "Folders",
            "Every collection in the data file, closed; open any of them.",
        );
        h.push_str(&self.collections());
        h.push_str("</section>\n");

        // Samples for states the data does not have yet
        let in_use: Vec<&str> = CLASS_FACETS
            .iter()
            .flat_map(|f| self.terms_used(f))
            .map(|(id, _, _)| id)
            .collect();
        if let Some(c) = self.d.collections.first() {
            let mut sample = c.clone();
            sample.id = "lab-folder".into();
            sample.name = format!("{} (sample, with tags)", c.name);
            sample.featured = in_use.iter().take(3).map(|s| s.to_string()).collect();
            sec(&mut h, "A folder with featured tags", "A sample: the first collection, given three tags in use. Research supplies the real ones.");
            h.push_str(&self.folder(Some(&sample)));
            h.push_str("</section>\n");
        }
        if let Some(base) = self
            .d
            .works
            .iter()
            .max_by_key(|w| w.featured.len())
            .cloned()
        {
            sec(&mut h, "Lifecycle stage", "The stage component on its own, for every stage in the vocabulary. A stage without its own colour is neutral.");
            h.push_str("<p class=\"chips\">");
            for t in self.d.facet("lifecycle") {
                h.push_str(&self.stage(&t.id));
            }
            h.push_str("</p>\n</section>\n");
            sec(&mut h, "Work rows: every lifecycle stage", "Samples: title, one-line summary, then the stage and up to three tags. Then a long canonical title with a long stage, one with no summary, and one with no tags.");
            h.push_str("<ul class=\"items works\">\n");
            let mut samples: Vec<Work> = self
                .d
                .facet("lifecycle")
                .iter()
                .map(|t| {
                    let mut w = base.clone();
                    w.id = format!("lab-{}", t.id);
                    w.title = format!("Sample work, {}", t.label.to_lowercase());
                    w.summary = Some("A one-line sample summary of what this work is.".into());
                    w.lifecycle = Some(t.id.clone());
                    w
                })
                .collect();
            let mut long = base.clone();
            long.id = "lab-long".into();
            long.title = "A long canonical title, as a paper might have, that wraps onto several lines on the narrowest phone screen".into();
            long.summary = Some("A longer sample summary that runs to about ninety characters, the length to aim for.".into());
            long.lifecycle = Some("in-development".into());
            samples.push(long);
            let mut bare = base.clone();
            bare.id = "lab-bare".into();
            bare.title = "A sample work without tags".into();
            bare.summary = Some("Only the stage shows, with no divider after it.".into());
            bare.featured.clear();
            samples.push(bare);
            let mut quiet = base.clone();
            quiet.id = "lab-nosummary".into();
            quiet.title = "A sample work with no summary yet".into();
            quiet.summary = None;
            samples.push(quiet);
            for w in &samples {
                h.push_str(&format!("<li>{}</li>\n", self.preview_row(w)));
            }
            h.push_str("</ul>\n</section>\n");
        }
        sec(
            &mut h,
            "Tags",
            "A label, a link with a count, and the quieter folder-row tag.",
        );
        if let Some(id) = in_use.first() {
            let f = self.d.class_facet(id).unwrap_or("concept");
            let label = self.d.label(f, id);
            h.push_str(&format!(
                "<p class=\"chips\">{}{}</p>\n<p class=\"rtags chips\">{}</p>\n",
                self.chip(id, &label, "", false, None),
                self.chip(id, &label, "", true, Some(2)),
                self.chip(id, &label, "", false, None)
            ));
        }
        h.push_str("</section>\n");
        sec(
            &mut h,
            "Indexes and documents",
            "From the data file; open any of them.",
        );
        h.push_str(&self.documents());
        h.push_str("</section>\n");
        if let Some(w) = lab_work(self.d) {
            sec(
                &mut h,
                "A work's own page",
                &format!("Every part of a work's page, in phone order, for the work with the most entries: {}. Its approval (release 1, 4 December 2026) is a sample; the fingerprint is real. The title is shown here as text, not as a heading.", w.title),
            );
            let body = self
                .work_body(w, "", &format!("w/{}/", w.id))
                .replacen("<h1 class=\"wtitle\"", "<p class=\"wtitle\"", 1)
                .replacen("</h1>", "</p>", 1);
            h.push_str(&format!("<div class=\"wp\">\n{body}</div>\n"));
            h.push_str("</section>\n");
        }
        let rels = self.d.facet("relation");
        if let (Some(a), Some(b), Some(r1), Some(r2)) = (
            self.d.works.first(),
            self.d.works.get(1),
            rels.first(),
            rels.get(1),
        ) {
            sec(&mut h, "Related works", "Samples: one relationship from this work, one to it. Only the title is a link; the whole row is its tap area.");
            h.push_str(&format!(
                "<ul class=\"wl-list\">\n{}{}</ul>\n</section>\n",
                self.work_link(a, &self.relation_line(&r1.id, true), "", ""),
                self.work_link(b, &self.relation_line(&r2.id, false), "", "")
            ));
        }
        if let Some(e) = self.d.events.iter().find(|e| e.when.is_some()) {
            sec(&mut h, "The author's account and receipts", "Samples: an entry that is the author's own account, then an entry whose evidence carries a verification receipt.");
            let mut said = e.clone();
            said.attested_by = Some("owner".into());
            said.evidence.clear();
            let mut checked = e.clone();
            checked.attested_by = None;
            checked.evidence = vec![crate::data::Evidence {
                kind: "page".into(),
                label: None,
                url: Some(self.d.site.url.clone()),
                chain: None,
                address: None,
                target: None,
                check: Some(crate::data::Check {
                    date: "2026-12-04".into(),
                    method: self
                        .d
                        .facet("check_method")
                        .first()
                        .map(|t| t.id.clone())
                        .unwrap_or_default(),
                    how: "A sample receipt.".into(),
                    scope: None,
                    result: None,
                }),
            }];
            h.push_str("<ol class=\"rail done\">\n");
            for x in [&said, &checked] {
                h.push_str(&format!(
                    "<li class=\"rec entry\">{}</li>\n",
                    Self::entry(
                        &esc(&Self::entry_date_long(x)),
                        "",
                        &self.said(x, &x.text),
                        &self.evidence(x, "")
                    )
                ));
            }
            h.push_str("</ol>\n</section>\n");
        }
        h.push_str("</main>\n");
        self.close(&mut h, "");
        h
    }
}
