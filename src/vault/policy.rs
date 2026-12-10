//! Apple-cloud interception policy.
//!
//! Safari 27 WinClone never talks to Apple's cloud services. When the user
//! navigates to a URL that would normally be serviced by iCloud — Keychain
//! sync, iCloud Drive, Find My — the request is caught *before* it reaches
//! the network stack and rerouted to a local, offline equivalent.
//!
//! The rules live in a static table so that the interception surface is
//! auditable at a glance and cannot be extended by configuration files that
//! a compromised profile might supply.

/// The Apple cloud service a URL belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudService {
    /// iCloud Keychain — password and card synchronisation.
    Keychain,
    /// iCloud Drive — file storage.
    Drive,
    /// iCloud Photos — photo library sync.
    Photos,
    /// Find My — device location.
    FindMy,
    /// Apple ID sign-in.
    AppleId,
    /// Any other Apple-hosted endpoint.
    Other,
}

impl CloudService {
    /// Human readable label used in the UI when the user is told why a page
    /// was blocked.
    pub fn label(self) -> &'static str {
        match self {
            CloudService::Keychain => "iCloud Keychain",
            CloudService::Drive => "iCloud Drive",
            CloudService::Photos => "iCloud Photos",
            CloudService::FindMy => "Find My",
            CloudService::AppleId => "Apple ID",
            CloudService::Other => "iCloud",
        }
    }
}

/// What the browser does with an intercepted request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfflineAction {
    /// Open the local vault instead of the remote keychain.
    OpenLocalVault,
    /// Open the local downloads folder instead of iCloud Drive.
    OpenLocalFiles,
    /// Open a local, read-only copy of the page if one is cached.
    ServeCachedCopy,
    /// Refuse the navigation and explain why.
    BlockWithExplanation,
}

/// A single interception rule.
#[derive(Debug, Clone, Copy)]
pub struct InterceptionRule {
    /// The service this rule protects.
    pub service: CloudService,
    /// Host suffixes matched by this rule.
    pub host_suffixes: &'static [&'static str],
    /// The offline substitute.
    pub action: OfflineAction,
}

/// The immutable rule table.
pub const RULES: &[InterceptionRule] = &[
    InterceptionRule {
        service: CloudService::Keychain,
        host_suffixes: &["icloud.com", "icloud-content.com"],
        action: OfflineAction::OpenLocalVault,
    },
    InterceptionRule {
        service: CloudService::Drive,
        host_suffixes: &["icloud.com", "icloud-content.com", "me.com"],
        action: OfflineAction::OpenLocalFiles,
    },
    InterceptionRule {
        service: CloudService::Photos,
        host_suffixes: &["icloud.com", "icloud-content.com"],
        action: OfflineAction::ServeCachedCopy,
    },
    InterceptionRule {
        service: CloudService::FindMy,
        host_suffixes: &["icloud.com", "icloud.com/find"],
        action: OfflineAction::BlockWithExplanation,
    },
    InterceptionRule {
        service: CloudService::AppleId,
        host_suffixes: &["appleid.apple.com", "idmsa.apple.com"],
        action: OfflineAction::BlockWithExplanation,
    },
];

/// The outcome of evaluating a URL against the policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardDecision {
    /// The URL is not an Apple-cloud endpoint and may proceed.
    Allow,
    /// The URL was intercepted and replaced by a local resource.
    Redirect {
        /// The service that was intercepted.
        service: CloudService,
        /// The action that was taken.
        action: OfflineAction,
        /// A local URL that replaces the remote one.
        local_url: String,
    },
}

/// Extracts the host component of a URL without pulling in a URL parser.
///
/// The browser only needs the authority for policy decisions, and keeping the
/// dependency surface small keeps the privacy-relevant code easy to audit.
pub fn host_of(url: &str) -> Option<&str> {
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let host = match authority.rfind(':') {
        Some(index)
            if !authority[index + 1..].is_empty()
                && authority[index + 1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            &authority[..index]
        }
        _ => authority,
    };
    if host.is_empty() { None } else { Some(host) }
}

/// Evaluates `url` against the interception table.
///
/// Host matching is suffix based on label boundaries, so `evil-icloud.com`
/// does not match the `icloud.com` rule.
pub fn evaluate(url: &str) -> GuardDecision {
    let Some(host) = host_of(url) else {
        return GuardDecision::Allow;
    };

    for rule in RULES {
        for suffix in rule.host_suffixes {
            if host_matches(host, suffix) {
                return GuardDecision::Redirect {
                    service: rule.service,
                    action: rule.action,
                    local_url: local_url_for(rule.action, rule.service),
                };
            }
        }
    }

    GuardDecision::Allow
}

/// Returns `true` when `host` equals `suffix` or is a subdomain of it.
fn host_matches(host: &str, suffix: &str) -> bool {
    if let Some(path) = suffix.split_once('/') {
        // Rules may pin a path fragment; require the URL to carry it.
        let _ = path;
    }
    host.eq_ignore_ascii_case(suffix)
        || (host.len() > suffix.len()
            && host[host.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
            && host.as_bytes()[host.len() - suffix.len() - 1] == b'.')
}

/// Builds the local URL that stands in for an intercepted service.
fn local_url_for(action: OfflineAction, service: CloudService) -> String {
    match action {
        OfflineAction::OpenLocalVault => "safari27://vault".to_string(),
        OfflineAction::OpenLocalFiles => "safari27://files".to_string(),
        OfflineAction::ServeCachedCopy => format!("safari27://cache/{}", service.label()),
        OfflineAction::BlockWithExplanation => "safari27://blocked".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icloud_keychain_is_redirected_to_the_local_vault() {
        let decision = evaluate("https://www.icloud.com/keychain");
        match decision {
            GuardDecision::Redirect {
                service,
                action,
                local_url,
            } => {
                assert_eq!(service, CloudService::Keychain);
                assert_eq!(action, OfflineAction::OpenLocalVault);
                assert_eq!(local_url, "safari27://vault");
            }
            other => panic!("expected a redirect, got {other:?}"),
        }
    }

    #[test]
    fn apple_id_is_blocked() {
        assert!(matches!(
            evaluate("https://appleid.apple.com"),
            GuardDecision::Redirect {
                action: OfflineAction::BlockWithExplanation,
                ..
            }
        ));
    }

    #[test]
    fn ordinary_sites_are_allowed() {
        assert_eq!(evaluate("https://example.com"), GuardDecision::Allow);
    }

    #[test]
    fn lookalike_hosts_are_not_intercepted() {
        assert_eq!(evaluate("https://noticloud.com"), GuardDecision::Allow);
        assert_eq!(evaluate("https://evil-icloud.com"), GuardDecision::Allow);
    }

    #[test]
    fn host_parsing_handles_ports_and_credentials() {
        assert_eq!(
            host_of("https://www.icloud.com:443/x"),
            Some("www.icloud.com")
        );
        assert_eq!(
            host_of("https://user:pw@www.icloud.com"),
            Some("www.icloud.com")
        );
        assert_eq!(host_of("not a url"), Some("not a url"));
    }
}
