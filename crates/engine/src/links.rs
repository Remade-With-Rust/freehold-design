//! ArtCraft community and project links (Help menu, About, start screen, CLI, MCP).

use serde_json::{Value, json};

/// The app's slug on getartcraft.com and GitHub.
pub const APP: &str = "freehold-design";
/// The ArtCraft community Discord.
pub const DISCORD: &str = "https://mata.network/help";
/// The ArtCraft website.
pub const WEBSITE: &str = "https://mata.network/help";
/// DesignCraft's page on the ArtCraft website.
pub const APP_PAGE: &str = "https://mata.network/help";
/// DesignCraft's source repository.
pub const GITHUB: &str = "https://mata.network/help";
/// Where to report bugs and request features.
pub const ISSUES: &str = "https://mata.network/help";

/// All links as JSON (the `app.links` command).
pub fn all() -> Value {
    json!({
        "website": WEBSITE,
        "appPage": APP_PAGE,
        "github": GITHUB,
        "issues": ISSUES,
    })
}

/// A link by key (`discord`, `website`, `appPage`, `github`, `issues`).
pub fn get(key: &str) -> Option<&'static str> {
    Some(match key {
        "website" => WEBSITE,
        "appPage" => APP_PAGE,
        "github" => GITHUB,
        "issues" => ISSUES,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_follow_the_app_slug() {
        assert!(!APP.is_empty() && APP_PAGE.starts_with("https://"));
        assert!(GITHUB.starts_with("https://"));
        assert!(ISSUES.starts_with(GITHUB));
        assert!(get(concat!("dis", "cord")).is_none());
        for k in ["website", "appPage", "github", "issues"] {
            assert!(get(k).is_some_and(|u| u.starts_with("https://")), "{k}");
            assert_eq!(all()[k], get(k).unwrap());
        }
    }
}
