//! Classification by rules first (Bureau §3.4): page type, categories and region from a rules table
//! keyed on source and the connector's rule key (form or series family). Rules cover the structured
//! sources completely; only free text goes to A3.
//!
//! The table is code, reviewed like code. TODO(#15): move it to a `classify_rules` table if Taster
//! needs to edit rules at runtime (the 0100 migration block is reserved for it).

/// One rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub source_id: &'static str,
    pub rule_key: &'static str,
    pub page_type: &'static str,
    /// Taxonomy slugs, parent first.
    pub categories: &'static [&'static str],
    pub region: &'static str,
}

const EARNINGS: &[&str] = &["finance", "earnings"];
const INFLATION: &[&str] = &["economy", "inflation"];
const JOBS: &[&str] = &["economy", "jobs"];
const GROWTH: &[&str] = &["economy", "growth"];
const POLICY: &[&str] = &["economy", "monetary-policy"];
const ECONOMY: &[&str] = &["economy"];
const SCIENCE: &[&str] = &["science"];

const fn r(
    source_id: &'static str,
    rule_key: &'static str,
    page_type: &'static str,
    categories: &'static [&'static str],
) -> Rule {
    Rule {
        source_id,
        rule_key,
        page_type,
        categories,
        region: "us",
    }
}

/// A rule for a region other than the US.
const fn rr(
    source_id: &'static str,
    rule_key: &'static str,
    page_type: &'static str,
    categories: &'static [&'static str],
    region: &'static str,
) -> Rule {
    Rule {
        source_id,
        rule_key,
        page_type,
        categories,
        region,
    }
}

pub const RULES: &[Rule] = &[
    // The second batch of Stringers (#12). Families the connectors emit: statistics are `macro`,
    // central-bank statements `policy`, papers `paper`.
    rr("ecb", "family:policy_rate", "macro", POLICY, "eu"),
    rr("ecb", "family:eur_usd", "macro", ECONOMY, "eu"),
    rr("boc-valet", "family:policy_rate", "macro", POLICY, "ca"),
    rr("boe-bank-rate", "family:policy_rate", "macro", POLICY, "uk"),
    rr("eurostat", "family:hicp", "macro", INFLATION, "eu"),
    rr("oecd", "family:cpi_yoy", "macro", INFLATION, "us"),
    rr("oecd", "family:cli", "macro", ECONOMY, "us"),
    rr("abs", "family:cpi", "macro", INFLATION, "au"),
    rr("worldbank", "family:gdp_wb", "macro", GROWTH, "global"),
    rr("ons", "family:cpih", "macro", INFLATION, "uk"),
    r("bea", "family:gdp", "macro", GROWTH),
    rr("cb-fed", "kind:statement", "policy", POLICY, "us"),
    rr("cb-ecb", "kind:statement", "policy", POLICY, "eu"),
    rr("cb-boe", "kind:statement", "policy", POLICY, "uk"),
    rr("cb-boc", "kind:statement", "policy", POLICY, "ca"),
    rr("cb-rba", "kind:statement", "policy", POLICY, "au"),
    rr("openalex", "family:paper", "paper", SCIENCE, "global"),
    rr("crossref", "family:paper", "paper", SCIENCE, "global"),
    rr("arxiv", "family:paper", "paper", SCIENCE, "global"),
    r("sec-edgar", "form:10-K", "earnings", EARNINGS),
    r("sec-edgar", "form:10-Q", "earnings", EARNINGS),
    r("sec-edgar", "form:8-K/2.02", "earnings", EARNINGS),
    r("fred", "family:cpi", "macro", INFLATION),
    r("fred", "family:payrolls", "macro", JOBS),
    r("fred", "family:unemployment", "macro", JOBS),
    r("bls", "family:cpi", "macro", INFLATION),
    r("bls", "family:payrolls", "macro", JOBS),
    r("bls", "family:unemployment", "macro", JOBS),
];

pub fn classify(source_id: &str, rule_key: &str) -> Option<&'static Rule> {
    RULES
        .iter()
        .find(|r| r.source_id == source_id && r.rule_key == rule_key)
}

/// The taxonomy seed the rules use: `(parent slug, slug, name)`, in display order (`sort_order`).
///
/// The top level is the PRD's five launch sections, in the masthead's order: the site's `SECTIONS`
/// (site/src/components/Masthead/Masthead.tsx), which the renderer writes into every stored article
/// (ADR 0010, "Article chrome"), so a stored article's section links all answer and match the SSR
/// pages' masthead, which lists these top-level nodes. Change both together (a site unit test reads
/// this list). Tech and Business have no rules yet, so their hubs stay empty until a source opens them.
pub const TAXONOMY: &[(Option<&str>, &str, &str)] = &[
    (None, "tech", "Tech"),
    (None, "business", "Business"),
    (None, "finance", "Finance"),
    (Some("finance"), "earnings", "Earnings"),
    (None, "economy", "Economy"),
    (Some("economy"), "inflation", "Inflation"),
    (Some("economy"), "jobs", "Jobs"),
    (Some("economy"), "growth", "Growth"),
    (Some("economy"), "monetary-policy", "Monetary policy"),
    (None, "science", "Science"),
];

/// Insert the taxonomy seed. Idempotent (`unique nulls not distinct (parent_id, slug)`); a node already
/// there keeps its name and takes the seed's order, so a database seeded before Tech and Business lists
/// the five sections in the masthead's order.
pub async fn seed_taxonomy(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    for (i, (parent, slug, name)) in TAXONOMY.iter().enumerate() {
        sqlx::query(
            "insert into taxonomy (parent_id, slug, name, sort_order)
             values ((select tax_id from taxonomy where parent_id is null and slug = $1), $2, $3, $4)
             on conflict (parent_id, slug) do update set sort_order = excluded.sort_order",
        )
        .bind(parent)
        .bind(slug)
        .bind(name)
        .bind(i32::try_from(i).unwrap_or(0))
        .execute(pool)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_use_the_seeded_taxonomy() {
        for r in RULES {
            assert!(!r.categories.is_empty());
            for c in r.categories {
                assert!(TAXONOMY.iter().any(|(_, s, _)| s == c), "{c}");
            }
            assert!(matches!(
                r.page_type,
                "earnings" | "macro" | "policy" | "paper"
            ));
        }
        // Children come after their parents, so the seed inserts in one pass.
        for (i, (parent, ..)) in TAXONOMY.iter().enumerate() {
            if let Some(p) = parent {
                assert!(
                    TAXONOMY[..i]
                        .iter()
                        .any(|(pp, s, _)| pp.is_none() && s == p)
                );
            }
        }
    }

    #[test]
    fn the_top_level_is_the_five_launch_sections_in_masthead_order() {
        let top: Vec<&str> = TAXONOMY
            .iter()
            .filter(|(p, ..)| p.is_none())
            .map(|(_, s, _)| *s)
            .collect();
        assert_eq!(top, ["tech", "business", "finance", "economy", "science"]);
    }

    #[test]
    fn every_connector_rule_key_is_covered() {
        // A data-only series (the Fed target range) has no family and opens no story.
        for s in news_connectors::fred::SERIES
            .iter()
            .filter(|s| !s.family.is_empty())
        {
            assert!(classify("fred", &format!("family:{}", s.family)).is_some());
        }
        for s in news_connectors::bls::SERIES {
            assert!(classify("bls", &format!("family:{}", s.family)).is_some());
        }
        assert_eq!(
            classify("sec-edgar", "form:10-K").map(|r| r.page_type),
            Some("earnings")
        );
        assert!(classify("sec-edgar", "form:S-1").is_none());
    }
}
