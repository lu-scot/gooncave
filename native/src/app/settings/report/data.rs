use gooncave_core::{app_log, db::Database};
use serde::Deserialize;

const GITHUB_ISSUES: &str = "https://github.com/lu-scot/gooncave/issues/new";
const MAX_ISSUE_ADDRESS: usize = 7500;
pub(super) const DESCRIPTION_HINT: &str = "What you did, what you expected and what you saw.";

#[derive(Clone, Copy)]
pub(in crate::app) enum Job {
    Read,
    SetLogging(bool),
}

#[derive(Deserialize)]
pub(in crate::app) struct Report {
    pub(super) version: String,
    pub(super) commit: String,
    pub(super) platform: String,
    pub(super) schema: String,
    pub(super) jobs: Vec<String>,
    log: String,
    pub(super) logging: bool,
}

pub(super) struct Issue {
    pub(super) url: String,
    pub(super) removed: usize,
    pub(super) fits: bool,
}

impl Job {
    pub(in crate::app) async fn run(self, db: &Database) -> Result<Report, String> {
        if let Self::SetLogging(enabled) = self {
            app_log::set_report_logging(enabled).await?;
        }
        serde_json::from_value(app_log::read_report(db).await).map_err(|error| error.to_string())
    }
}

impl Report {
    pub(super) fn log(&self) -> &str {
        if self.logging {
            &self.log
        } else {
            ""
        }
    }

    fn header(&self, description: &str, screen: &str) -> String {
        let description = description.trim();
        let description = if description.is_empty() {
            DESCRIPTION_HINT
        } else {
            description
        };
        let jobs = self
            .jobs
            .iter()
            .map(|job| format!("- {job}"))
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "## What happened\n\n{description}\n\n## Device\n\n- App version: {} ({})\n- Platform: {}\n- System: {} {}\n- Screen: {screen}\n- Database schema: {}\n\n## Background work\n\n{jobs}\n\n## Latest log",
            self.version, self.commit, self.platform, std::env::consts::OS, std::env::consts::ARCH, self.schema
        )
    }

    pub(super) fn body(&self, description: &str, screen: &str) -> String {
        body(&self.header(description, screen), self.log(), 0)
    }

    pub(super) fn issue(&self, description: &str, screen: &str) -> Issue {
        let head = self.header(description, screen);
        let mut low = 0;
        let mut high = self.log().lines().count();
        let at = |removed| address(Some(&body(&head, self.log(), removed)));
        while low < high {
            let middle = low + (high - low) / 2;
            if at(middle).len() <= MAX_ISSUE_ADDRESS {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        let url = at(low);
        let fits = url.len() <= MAX_ISSUE_ADDRESS;
        Issue {
            url: if fits { url } else { address(None) },
            removed: low,
            fits,
        }
    }
}

fn body(head: &str, log: &str, removed: usize) -> String {
    use std::fmt::Write;
    let mut output = format!("{head}\n\n```\n");
    if removed != 0 {
        let _ = writeln!(output, "({removed} older lines left out)");
    }
    for line in log.lines().skip(removed) {
        let _ = writeln!(output, "{line}");
    }
    output.push_str("```");
    output
}

pub(super) fn address(body: Option<&str>) -> String {
    let mut url = url::Url::parse(GITHUB_ISSUES).expect("fixed GitHub issue address");
    let mut query = url.query_pairs_mut();
    query.append_pair("title", "Bug report");
    if let Some(body) = body {
        query.append_pair("body", body);
    }
    drop(query);
    url.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_drops_old_lines_and_hides_logs_when_disabled() {
        let mut report = Report {
            version: "0.0.0".into(),
            commit: "preview".into(),
            platform: "Linux".into(),
            schema: "test".into(),
            jobs: vec!["Folder scan: idle".into()],
            log: format!("{}\nnewest diagnostic", "first diagnostic\n".repeat(900)),
            logging: true,
        };
        let issue = report.issue("", "390×844");
        assert!(issue.fits && issue.removed > 0);
        assert!(issue.url.len() <= MAX_ISSUE_ADDRESS);
        assert!(issue.url.contains("newest+diagnostic"));
        assert!(!report.issue(&"a".repeat(8000), "390×844").fits);
        report.logging = false;
        assert!(!report.body("", "390×844").contains("diagnostic"));
        assert!(!report.issue("", "390×844").url.contains("diagnostic"));
    }
}
