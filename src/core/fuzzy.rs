//! Fuzzy matching for the global command palette and resource jump.

/// Score a query against a candidate using a case-insensitive subsequence
/// match. Higher scores mean a better match; `None` means the query does not
/// match at all.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let query = query.trim();
    if query.is_empty() {
        return Some(0);
    }
    let query_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let candidate_chars: Vec<(char, bool)> = candidate
        .chars()
        .enumerate()
        .flat_map(|(index, c)| {
            let lower = c.to_lowercase().next().unwrap_or(c);
            let boundary = index == 0
                || candidate
                    .chars()
                    .nth(index.saturating_sub(1))
                    .is_some_and(|prev| !prev.is_alphanumeric());
            [(lower, boundary)]
        })
        .collect();
    if query_chars.is_empty() || candidate_chars.is_empty() {
        return None;
    }

    // Prefer direct substring matches so typing a resource name always ranks
    // it above a loose subsequence spread across keywords.
    let lower_candidate: String = candidate_chars.iter().map(|(c, _)| *c).collect();
    let lower_query: String = query_chars.iter().collect();
    let substring_bonus = lower_candidate
        .find(&lower_query)
        .map(|byte_index| 600 - (byte_index as i32).min(200))
        .unwrap_or(0);

    let mut score = substring_bonus;
    let mut candidate_index = 0usize;
    let mut previous_match: Option<usize> = None;
    for wanted in query_chars {
        let mut found = None;
        while candidate_index < candidate_chars.len() {
            let (ch, boundary) = candidate_chars[candidate_index];
            if ch == wanted {
                found = Some((candidate_index, boundary));
                candidate_index += 1;
                break;
            }
            candidate_index += 1;
        }
        let (index, boundary) = found?;
        score += 5;
        if boundary {
            score += 18;
        }
        if let Some(prev) = previous_match {
            if index == prev + 1 {
                score += 14;
            } else {
                score -= ((index - prev - 1) as i32).min(12);
            }
        } else {
            score -= (index as i32).min(10);
        }
        previous_match = Some(index);
    }
    Some(score)
}

/// Return the best matching candidate across several searchable fields.
pub fn best_fuzzy_score(query: &str, fields: &[&str]) -> Option<i32> {
    fields
        .iter()
        .filter_map(|field| fuzzy_score(query, field))
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_subsequences_and_prefers_direct_substrings() {
        assert!(fuzzy_score("pod", "pods workloads").is_some());
        assert!(fuzzy_score("pmt", "payment-gateway").is_some());
        assert!(fuzzy_score("xyz", "pods workloads").is_none());
        let direct = fuzzy_score("api", "api-server").unwrap();
        let scattered = fuzzy_score("api", "another-pod-in-prod").unwrap();
        assert!(direct > scattered);
    }

    #[test]
    fn empty_query_matches_everything_and_scores_zero() {
        assert_eq!(fuzzy_score("", "anything"), Some(0));
        assert_eq!(fuzzy_score("   ", "anything"), Some(0));
    }

    #[test]
    fn best_score_checks_every_field() {
        assert!(best_fuzzy_score("ches", &["Pods", "namespace chesster"]).is_some());
        assert!(best_fuzzy_score("qqqq", &["Pods", "namespace chesster"]).is_none());
    }
}
