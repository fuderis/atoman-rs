use super::Log;

use regex::Regex;

/// Log record filter.
#[derive(Clone, Debug, Default)]
pub struct Filters {
    pub regexes: Vec<Regex>,
    pub kv_filters: Vec<(String, String)>,
}

impl Filters {
    pub fn new(raw_patterns: &[&str], kv_pairs: &[(&str, &str)]) -> Self {
        let regexes = raw_patterns
            .iter()
            .filter_map(|p| Regex::new(p).ok())
            .collect();

        let kv_filters = kv_pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();

        Self {
            regexes,
            kv_filters,
        }
    }

    /// Evaluates whether a parsed `Log` matches active filters.
    pub fn matches(&self, log: &Log) -> bool {
        if self.regexes.is_empty() && self.kv_filters.is_empty() {
            return true;
        }

        for (k, v) in &self.kv_filters {
            let matched_param = log.parameters.get(k).is_some_and(|val| val == v)
                || log
                    .span
                    .as_ref()
                    .and_then(|s| s.params.get(k))
                    .is_some_and(|val| val == v);
            let matched_msg = {
                let p1 = format!("{k}={v}");
                let p2 = format!("\"{k}\":\"{v}\"");
                let p3 = format!("\"{k}\": {v}");
                log.message.contains(&p1) || log.message.contains(&p2) || log.message.contains(&p3)
            };

            if !matched_param && !matched_msg {
                return false;
            }
        }

        for re in &self.regexes {
            if !re.is_match(&log.message) {
                return false;
            }
        }

        true
    }
}
