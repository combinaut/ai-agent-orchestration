use super::Hub;
use std::collections::HashSet;

impl Hub {
    pub(in crate::external::remote) fn priority(&self) -> HashSet<String> {
        let Ok(mut state) = self.lock() else {
            return HashSet::new();
        };
        state
            .phones
            .values_mut()
            .filter_map(|phone| {
                phone
                    .requested
                    .take()
                    .or_else(|| phone.target.as_ref().map(|t| t.agent.clone()))
            })
            .collect()
    }
}
