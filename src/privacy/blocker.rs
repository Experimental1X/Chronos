//! Pure-Rust EasyList / EasyPrivacy ruleset engine and HTTPS-Only upgrader.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

/// Curated EasyPrivacy + EasyList core ruleset embedded directly in the binary.
const EMBEDDED_RULES: &str = r#"
! Analytics & Telemetry
||google-analytics.com^
||googletagmanager.com^
||googletagservices.com^
||analytics.google.com^
||region1.google-analytics.com^
||hotjar.com^
||hotjar.io^
||mixpanel.com^
||amplitude.com^
||segment.io^
||segment.com^
||cdn.segment.com^
||heapanalytics.com^
||fullstory.com^
||logrocket.com^
||mouseflow.com^
||clarity.ms^
||quantserve.com^
||scorecardresearch.com^
||omtrdc.net^
||2o7.net^
||demdex.net^
||everesttech.net^
||newrelic.com^
||nr-data.net^
||bugsnag.com^
||sentry.io^
||datadoghq-browser-agent.com^
||mc.yandex.ru^
||matomo.cloud^$third-party
/gtag/js
/gtm.js
/analytics.js
/fbevents.js

! Advertising & Attribution Networks
||doubleclick.net^
||googlesyndication.com^
||adservice.google.com^
||googleadservices.com^
||pagead2.googlesyndication.com^
||connect.facebook.net^$third-party
||pixel.facebook.com^
||ads-twitter.com^
||analytics.twitter.com^
||analytics.tiktok.com^
||ads.tiktok.com^
||bat.bing.com^
||taboola.com^
||outbrain.com^
||criteo.com^
||criteo.net^
||pubmatic.com^
||rubiconproject.com^
||openx.net^
||adnxs.com^
||adsrvr.org^
||casalemedia.com^
||indexww.com^
||moatads.com^
||appsflyer.com^
||branch.io^
||adjust.com^
||kochava.com^
||amazon-adsystem.com^
||media.net^
||sharethrough.com^
||teads.tv^
||triplelift.com^
||ads.linkedin.com^
||snapads.com^
||pinterest.com/v3/track
/pagead/

! Fingerprinting & Cross-Site ID Brokers
||fingerprintjs.com^
||fpjs.io^
||id5-sync.com^
||crwdcntrl.net^
||bluekai.com^
||krxd.net^
||tapad.com^
||mathtag.com^
||rlcdn.com^
||pippio.com^
||cloudflareinsights.com^
||adtrafficquality.google^
||fundingchoicesmessages.google.com^
||onesignal.com^
||histats.com^
||mc.yandex.com^
||analytics.x.com^
||ads-api.x.com^
||x.com/i/api/1.1/jot/
||api.x.com/1.1/jot/
||ichnaea.netflix.com^
||ichnaea-web.netflix.com^
||logs.netflix.com^
||customerevents.netflix.com^
||play.google.com/log
||jnn-pa.googleapis.com^
||youtube.com/api/stats/
||youtube.com/pagead/
||youtube.com/ptracking
||youtube.com/youtubei/v1/log_event
||improving.duckduckgo.com^
||duckduckgo.com/t/
||googleads.g.doubleclick.net^
||static.doubleclick.net^
||stats.g.doubleclick.net^
||securepubads.g.doubleclick.net^
||imasdk.googleapis.com^
||s0.2mdn.net^
||t.co/i/adsct
||syndication.twitter.com^
||collector.github.com^
||rum.browser-intake-datadoghq.com^
||cdn.cookielaw.org^
||geolocation.onetrust.com^
||metrika.yandex.ru^
"#;

/// Tracker category shown in the Privacy Report popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockCategory {
    /// Analytics, session replay, and behavioral telemetry.
    Analytics,
    /// Ad-tech exchanges, attribution pixels, and retargeting.
    Advertising,
    /// Device fingerprinting and cross-site ID brokers.
    Fingerprinting,
}

impl BlockCategory {
    /// Human-readable category label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Analytics => "Analytics",
            Self::Advertising => "Advertising",
            Self::Fingerprinting => "Fingerprinting",
        }
    }
}

/// Outcome of evaluating a network request against the ruleset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockDecision {
    /// Request may proceed normally.
    Allow,
    /// Request matched a blocking filter and should be canceled.
    Block {
        /// Matched tracker host (or request host).
        domain: String,
        /// Rule string that triggered the block.
        rule: String,
        /// Classification for Privacy Report breakdown.
        category: BlockCategory,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PatternKind {
    DomainAnchor(String),
    Substring(String),
}

#[derive(Debug, Clone)]
struct FilterRule {
    raw: String,
    pattern: PatternKind,
    is_exception: bool,
    third_party_only: bool,
    category: BlockCategory,
}

/// Compiled EasyList / EasyPrivacy filter engine.
#[derive(Debug, Clone)]
pub struct PrivacyBlocker {
    rules: Vec<FilterRule>,
}

impl Default for PrivacyBlocker {
    fn default() -> Self {
        Self::new()
    }
}

impl PrivacyBlocker {
    /// Builds a blocker preloaded with the embedded EasyList/EasyPrivacy core ruleset.
    pub fn new() -> Self {
        Self::from_rules_text(EMBEDDED_RULES)
    }

    /// Loads embedded rules plus any user-supplied EasyList file if present.
    pub fn load_with_user_file(custom_rules_path: &Path) -> Self {
        let mut combined = String::from(EMBEDDED_RULES);
        if let Ok(extra) = std::fs::read_to_string(custom_rules_path) {
            combined.push('\n');
            combined.push_str(&extra);
        }
        Self::from_rules_text(&combined)
    }

    /// Parses EasyList / EasyPrivacy rules text into a compiled rule table.
    pub fn from_rules_text(text: &str) -> Self {
        let mut current_category = BlockCategory::Analytics;
        let mut rules = Vec::new();

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('[') {
                continue;
            }
            if line.starts_with('!') || line.starts_with('#') {
                let lower = line.to_ascii_lowercase();
                if lower.contains("fingerprint") {
                    current_category = BlockCategory::Fingerprinting;
                } else if lower.contains("advertising") || lower.contains("ads") {
                    current_category = BlockCategory::Advertising;
                } else if lower.contains("analytics") || lower.contains("telemetry") {
                    current_category = BlockCategory::Analytics;
                }
                continue;
            }
            // Skip element-hiding cosmetic rules (`##`, `#@#`).
            if line.contains("##") || line.contains("#@#") || line.contains("#?#") {
                continue;
            }
            if let Some(parsed) = parse_filter_line(line, current_category) {
                rules.push(parsed);
            }
        }

        Self { rules }
    }

    /// Returns total compiled rules (exceptions + blockers).
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// Evaluates a request URL against the compiled EasyList/EasyPrivacy rules.
    pub fn evaluate(&self, url: &str, first_party_url: &str) -> BlockDecision {
        let lower_url = url.to_ascii_lowercase();
        if !(lower_url.starts_with("http://") || lower_url.starts_with("https://")) {
            return BlockDecision::Allow;
        }

        let Some(req_host) = extract_host(&lower_url) else {
            return BlockDecision::Allow;
        };
        let first_lower = first_party_url.to_ascii_lowercase();
        let first_host = extract_host(&first_lower);
        let is_third_party = match first_host {
            Some(fp) => !same_registrable_site(req_host, fp),
            None => false,
        };

        let mut matched_block: Option<&FilterRule> = None;

        for rule in &self.rules {
            if rule.third_party_only && !is_third_party {
                continue;
            }
            if rule_matches(rule, req_host, &lower_url) {
                if rule.is_exception {
                    return BlockDecision::Allow;
                }
                if matched_block.is_none() {
                    matched_block = Some(rule);
                }
            }
        }

        match matched_block {
            Some(rule) => BlockDecision::Block {
                domain: req_host.to_string(),
                rule: rule.raw.clone(),
                category: rule.category,
            },
            None => BlockDecision::Allow,
        }
    }
}

fn parse_filter_line(line: &str, category: BlockCategory) -> Option<FilterRule> {
    let (is_exception, body) = match line.strip_prefix("@@") {
        Some(rest) => (true, rest),
        None => (false, line),
    };

    let (pattern_part, options_part) = match body.split_once('$') {
        Some((pat, opts)) => (pat.trim(), Some(opts)),
        None => (body.trim(), None),
    };
    if pattern_part.is_empty() {
        return None;
    }

    let mut third_party_only = false;
    if let Some(opts) = options_part {
        for opt in opts.split(',').map(|s| s.trim().to_ascii_lowercase()) {
            if opt == "third-party" || opt == "3p" {
                third_party_only = true;
            }
        }
    }

    let cleaned = pattern_part.to_ascii_lowercase();
    let pattern = if let Some(rest) = cleaned.strip_prefix("||") {
        let domain_or_path = rest.trim_end_matches('^').trim_end_matches('*');
        if domain_or_path.is_empty() {
            return None;
        }
        if domain_or_path.contains('/') {
            PatternKind::Substring(domain_or_path.to_string())
        } else {
            PatternKind::DomainAnchor(domain_or_path.to_string())
        }
    } else {
        let needle = cleaned.trim_matches('*').trim_end_matches('^');
        if needle.is_empty() {
            return None;
        }
        PatternKind::Substring(needle.to_string())
    };

    Some(FilterRule {
        raw: line.to_string(),
        pattern,
        is_exception,
        third_party_only,
        category,
    })
}

fn rule_matches(rule: &FilterRule, req_host: &str, lower_url: &str) -> bool {
    match &rule.pattern {
        PatternKind::DomainAnchor(domain) => {
            req_host == domain
                || (req_host.len() > domain.len()
                    && req_host.ends_with(domain)
                    && req_host.as_bytes()[req_host.len() - domain.len() - 1] == b'.')
        }
        PatternKind::Substring(needle) => lower_url.contains(needle),
    }
}

/// Returns whether two hosts belong to the same site (last two labels heuristic).
fn same_registrable_site(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    site_suffix(a) == site_suffix(b)
}

fn site_suffix(host: &str) -> &str {
    let bytes = host.as_bytes();
    let mut dots = 0;
    for idx in (0..bytes.len()).rev() {
        if bytes[idx] == b'.' {
            dots += 1;
            if dots == 2 {
                return &host[idx + 1..];
            }
        }
    }
    host
}

/// Extracts the normalized lowercase host without scheme or port.
pub fn extract_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    if host_port.starts_with('[') {
        return host_port
            .split(']')
            .next()
            .map(|h| h.trim_start_matches('['));
    }
    let host = match host_port.rfind(':') {
        Some(idx) => &host_port[..idx],
        None => host_port,
    };
    let trimmed = host.trim_end_matches('.');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Upgrades an `http://` URL to `https://` when HTTPS-Only is enabled and the
/// host is neither loopback/local nor explicitly allowlisted.
pub fn upgrade_to_https(
    url: &str,
    https_only: bool,
    exceptions: &HashSet<String>,
) -> Option<String> {
    if !https_only {
        return None;
    }
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("HTTP://"))?;
    let host = extract_host(rest)?.to_ascii_lowercase();
    if host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || exceptions.contains(&host)
    {
        return None;
    }
    Some(format!("https://{rest}"))
}

/// Record of a single blocked tracker or ad request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedEvent {
    /// Site host where the request originated.
    pub page_host: String,
    /// Blocked tracker domain.
    pub tracker_domain: String,
    /// Matched rule string.
    pub rule: String,
    /// Classification (`Analytics`, `Advertising`, `Fingerprinting`).
    pub category: BlockCategory,
}

/// Aggregated Privacy Report data for a site (or overall session).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SitePrivacyReport {
    /// Total trackers blocked across the entire browser session.
    pub total_blocked: u64,
    /// Number of trackers blocked on the currently displayed host.
    pub site_blocked: u64,
    /// Distinct blocked domains with per-domain block counts, sorted descending.
    pub blocked_domains: Vec<(String, BlockCategory, u64)>,
}

/// Thread-safe runtime privacy settings & telemetry shared between CEF IO/UI
/// threads and WinUI views.
pub struct PrivacyLedger {
    content_blocker_enabled: AtomicBool,
    https_only_enabled: AtomicBool,
    total_blocked: AtomicU64,
    per_site: Mutex<HashMap<String, Vec<(String, BlockCategory)>>>,
    http_exceptions: RwLock<HashSet<String>>,
}

impl Default for PrivacyLedger {
    fn default() -> Self {
        Self::new(true, true)
    }
}

impl PrivacyLedger {
    /// Creates a new ledger with initial blocker and HTTPS-Only toggles.
    pub fn new(content_blocker_enabled: bool, https_only_enabled: bool) -> Self {
        Self {
            content_blocker_enabled: AtomicBool::new(content_blocker_enabled),
            https_only_enabled: AtomicBool::new(https_only_enabled),
            total_blocked: AtomicU64::new(0),
            per_site: Mutex::new(HashMap::new()),
            http_exceptions: RwLock::new(HashSet::new()),
        }
    }

    /// Returns whether EasyList / EasyPrivacy content blocking is active.
    pub fn is_blocker_enabled(&self) -> bool {
        self.content_blocker_enabled.load(Ordering::Relaxed)
    }

    /// Enables or disables EasyList / EasyPrivacy blocking.
    pub fn set_blocker_enabled(&self, enabled: bool) {
        self.content_blocker_enabled
            .store(enabled, Ordering::Relaxed);
    }

    /// Returns whether HTTPS-Only upgrades are active.
    pub fn is_https_only_enabled(&self) -> bool {
        self.https_only_enabled.load(Ordering::Relaxed)
    }

    /// Enables or disables HTTPS-Only upgrades.
    pub fn set_https_only_enabled(&self, enabled: bool) {
        self.https_only_enabled.store(enabled, Ordering::Relaxed);
    }

    /// Checks and applies HTTPS-Only upgrade for `url` respecting exceptions.
    pub fn maybe_upgrade_https(&self, url: &str) -> Option<String> {
        if !self.is_https_only_enabled() {
            return None;
        }
        let exceptions = self.http_exceptions.read().ok()?;
        upgrade_to_https(url, true, &exceptions)
    }

    /// Records an HTTP-only exception host allowed by the user.
    #[allow(dead_code)]
    pub fn allow_http_host(&self, host: &str) {
        if let Ok(mut guard) = self.http_exceptions.write() {
            guard.insert(host.trim().to_ascii_lowercase());
        }
    }

    /// Records a blocked tracker hit.
    pub fn record_block(&self, page_url: &str, tracker_domain: &str, category: BlockCategory) {
        self.total_blocked.fetch_add(1, Ordering::Relaxed);
        let lower = page_url.to_ascii_lowercase();
        let raw_site = extract_host(&lower).unwrap_or("unknown");
        let site = raw_site
            .strip_prefix("www.")
            .unwrap_or(raw_site)
            .to_string();
        if let Ok(mut guard) = self.per_site.lock() {
            let list = guard.entry(site).or_default();
            if list.len() < 256 {
                list.push((tracker_domain.to_string(), category));
            }
        }
    }

    /// Returns total blocked count across the session.
    pub fn total_blocked(&self) -> u64 {
        self.total_blocked.load(Ordering::Relaxed)
    }

    /// Clears recorded blocked tracker history.
    pub fn clear_stats(&self) {
        self.total_blocked.store(0, Ordering::Relaxed);
        if let Ok(mut guard) = self.per_site.lock() {
            guard.clear();
        }
    }

    /// Builds a summary Privacy Report for `page_url`.
    pub fn report_for_url(&self, page_url: &str) -> SitePrivacyReport {
        let page_lower = page_url.to_ascii_lowercase();
        let raw_site = extract_host(&page_lower).unwrap_or("unknown");
        let site = raw_site.strip_prefix("www.").unwrap_or(raw_site);
        let total = self.total_blocked();
        let Ok(guard) = self.per_site.lock() else {
            return SitePrivacyReport {
                total_blocked: total,
                ..Default::default()
            };
        };
        let Some(entries) = guard.get(site) else {
            return SitePrivacyReport {
                total_blocked: total,
                ..Default::default()
            };
        };

        let mut counts: HashMap<String, (BlockCategory, u64)> = HashMap::new();
        for (domain, category) in entries {
            let entry = counts.entry(domain.clone()).or_insert((*category, 0));
            entry.1 += 1;
        }
        let mut blocked_domains: Vec<(String, BlockCategory, u64)> = counts
            .into_iter()
            .map(|(dom, (cat, n))| (dom, cat, n))
            .collect();
        blocked_domains.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

        SitePrivacyReport {
            total_blocked: total,
            site_blocked: entries.len() as u64,
            blocked_domains,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_embedded_analytics_and_ad_trackers() {
        let blocker = PrivacyBlocker::new();
        assert!(blocker.rule_count() > 30);

        let ga = blocker.evaluate(
            "https://www.google-analytics.com/g/collect?v=2",
            "https://example.com/",
        );
        assert!(matches!(
            ga,
            BlockDecision::Block {
                category: BlockCategory::Analytics,
                ..
            }
        ));

        let ad = blocker.evaluate(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://example.com/",
        );
        assert!(matches!(
            ad,
            BlockDecision::Block {
                category: BlockCategory::Advertising,
                ..
            }
        ));

        let ok = blocker.evaluate(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/",
        );
        assert_eq!(ok, BlockDecision::Allow);
    }

    #[test]
    fn respects_third_party_modifier_and_exceptions() {
        let blocker = PrivacyBlocker::from_rules_text(
            "||connect.facebook.net^$third-party\n@@||safe.analytics.test^\n||analytics.test^\n",
        );

        // First-party request is allowed under `$third-party`.
        assert_eq!(
            blocker.evaluate(
                "https://connect.facebook.net/sdk.js",
                "https://www.facebook.net/"
            ),
            BlockDecision::Allow
        );

        // Third-party request is blocked.
        assert!(matches!(
            blocker.evaluate(
                "https://connect.facebook.net/sdk.js",
                "https://example.com/"
            ),
            BlockDecision::Block { .. }
        ));

        // Exception overrides blocking rule.
        assert_eq!(
            blocker.evaluate("https://safe.analytics.test/lib.js", "https://example.com/"),
            BlockDecision::Allow
        );
    }

    #[test]
    fn https_only_upgrades_external_http_but_skips_loopback() {
        let exceptions = HashSet::from([String::from("legacy.localnet")]);
        assert_eq!(
            upgrade_to_https("http://example.com/news?a=1", true, &exceptions).as_deref(),
            Some("https://example.com/news?a=1")
        );
        assert_eq!(
            upgrade_to_https("http://localhost:8080/", true, &exceptions),
            None
        );
        assert_eq!(
            upgrade_to_https("http://127.0.0.1:3000/test", true, &exceptions),
            None
        );
        assert_eq!(
            upgrade_to_https("http://legacy.localnet/", true, &exceptions),
            None
        );
        assert_eq!(
            upgrade_to_https("https://example.com/", true, &exceptions),
            None
        );
        assert_eq!(
            upgrade_to_https("http://example.com/", false, &exceptions),
            None
        );
    }

    #[test]
    fn ledger_aggregates_per_site_report() {
        let ledger = PrivacyLedger::new(true, true);
        ledger.record_block(
            "https://news.example.org/article",
            "doubleclick.net",
            BlockCategory::Advertising,
        );
        ledger.record_block(
            "https://news.example.org/article",
            "google-analytics.com",
            BlockCategory::Analytics,
        );
        ledger.record_block(
            "https://news.example.org/other",
            "doubleclick.net",
            BlockCategory::Advertising,
        );

        let report = ledger.report_for_url("https://news.example.org/page");
        assert_eq!(report.total_blocked, 3);
        assert_eq!(report.site_blocked, 3);
        assert_eq!(report.blocked_domains[0].0, "doubleclick.net");
        assert_eq!(report.blocked_domains[0].2, 2);
    }
}
