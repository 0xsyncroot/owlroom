//! What a message of Claude costs at list prices, its cache included.
//!
//! Stricter than [`super::pricing`]: a model without a price of its own gets
//! none, never that of a relative.

use llm_prices::{Price, Usage};

use crate::model::ClaudeTokens;

/// Models that `llm-prices` doesn't list yet, and one with exactly the same
/// prices for input, output, cache and fast mode.
/// <https://platform.claude.com/docs/en/about-claude/pricing>, 2026-12-24
const SAME_PRICES: [(&str, &str); 2] = [
    ("claude-opus-5-6", "claude-opus-5-5"),
    ("claude-sonnet-5-6", "claude-sonnet-5-5"),
];
/// $10 for 1,000, on the same page.
const WEB_SEARCH_USD: f64 = 0.01;

/// How a message was served, as its `usage` says.
#[derive(Debug, Clone, Copy, Default)]
pub struct Served<'a> {
    pub fast: bool,
    /// `us` costs more.
    pub geo: Option<&'a str>,
    pub web_searches: u64,
}

/// `None` when there is no list price for it.
pub fn claude_cost(model: &str, tokens: &ClaudeTokens, served: Served<'_>) -> Option<f64> {
    let price = price_of(model)?;
    let usage = Usage {
        input: tokens.input,
        output: tokens.output,
        cache_read: tokens.cache_read,
        cache_write_5m: tokens.cache_write_5m,
        cache_write_1h: tokens.cache_write_1h,
        batch: false,
    };
    let geo = served.geo.filter(|geo| *geo == "us").unwrap_or("global");
    let cost = price.cost_usage_geo(&usage, geo)?.total;
    let faster = if served.fast {
        fast_factor(price)?
    } else {
        1.0
    };
    Some(cost * faster + served.web_searches as f64 * WEB_SEARCH_USD)
}

fn price_of(model: &str) -> Option<&'static Price> {
    let model = model.trim();
    // The variant with the long context costs the same.
    let model = model.strip_suffix("[1m]").unwrap_or(model);
    let find = |id: &str| {
        let price = llm_prices::lookup(id)?;
        let is_claude = price.model.contains("claude");
        (is_claude && matches!(price.provider, "anthropic" | "bedrock")).then_some(price)
    };
    find(model).or_else(|| {
        let same = SAME_PRICES.iter().find(|(id, _)| *id == model)?;
        find(same.1)
    })
}

/// Fast mode multiplies every price, also those of the cache.
fn fast_factor(price: &'static Price) -> Option<f64> {
    let fast = price.tier("fast")?;
    let (input, output) = (fast.input? / price.input?, fast.output? / price.output?);
    ((input - output).abs() < 1e-9).then_some(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: u64 = 1_000_000;

    fn cost(model: &str, tokens: ClaudeTokens) -> Option<f64> {
        claude_cost(model, &tokens, Served::default())
    }

    fn assert_cost(got: Option<f64>, want: f64) {
        let got = got.expect("a price");
        assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
    }

    fn each(input: u64, output: u64, read: u64, five: u64, hour: u64) -> ClaudeTokens {
        ClaudeTokens {
            input,
            output,
            cache_read: read,
            cache_write_5m: five,
            cache_write_1h: hour,
        }
    }

    #[test]
    fn every_kind_of_token_has_its_price() {
        for model in ["claude-opus-5-6", "claude-opus-5-5", "claude-opus-5-6[1m]"] {
            assert_cost(cost(model, each(M, 0, 0, 0, 0)), 4.0);
            assert_cost(cost(model, each(0, M, 0, 0, 0)), 20.0);
            assert_cost(cost(model, each(0, 0, M, 0, 0)), 0.2);
            assert_cost(cost(model, each(0, 0, 0, M, 0)), 5.0);
            assert_cost(cost(model, each(0, 0, 0, 0, M)), 8.0);
        }
        assert_cost(cost("claude-sonnet-5-6", each(M, M, M, M, M)), 18.6);
        assert_cost(cost("claude-haiku-4-5-20251001", each(M, 0, M, 0, 0)), 1.1);
        // The whole prompt decides, not only what is new in it.
        assert_cost(cost("claude-haiku-5-5", each(M / 10, 0, 0, 0, 0)), 0.01);
        assert_cost(cost("claude-haiku-5-5", each(M / 10, 0, M, 0, 0)), 0.1);
    }

    #[test]
    fn how_it_was_served_changes_the_price() {
        let tokens = each(M, M, M, 0, 0);
        let served = |fast, geo| Served {
            fast,
            geo,
            web_searches: 0,
        };
        let of = |served| claude_cost("claude-opus-5-6", &tokens, served);
        assert_cost(of(served(false, Some("global"))), 24.2);
        assert_cost(of(served(false, Some("not_available"))), 24.2);
        assert_cost(of(served(false, Some("us"))), 26.62);
        assert_cost(of(served(true, None)), 48.4);
        // Not offered for this one, so nobody knows.
        let fast = claude_cost("claude-haiku-4-5", &tokens, served(true, None));
        assert_eq!(fast, None);
        let searched = Served {
            web_searches: 3,
            ..Served::default()
        };
        assert_cost(of(searched), 24.23);
    }

    #[test]
    fn an_unknown_model_has_no_price() {
        for model in [
            "claude-opus-5-7",
            "claude-opus-9",
            "claude-opus-5-6-turbo",
            "glm-5",
            "gpt-5.4",
            "",
        ] {
            assert_eq!(cost(model, each(M, M, 0, 0, 0)), None, "{model}");
        }
    }
}
