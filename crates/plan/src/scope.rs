use std::collections::HashSet;

/// Gives each name once inside a scope.
#[derive(Debug, Default, Clone)]
pub struct Scope {
    taken: HashSet<String>,
}

impl Scope {
    /// A scope where the names of these lists cannot be used.
    pub fn new(taken: &[&[&str]]) -> Self {
        Self { taken: taken.concat().into_iter().map(str::to_owned).collect() }
    }

    /// The name, or the name with `_`, or with a number.
    pub fn unique(&mut self, name: &str) -> String {
        let mut free = name.to_owned();
        if self.taken.contains(&free) {
            free.push('_');
        }
        let mut count = 2;
        while self.taken.contains(&free) {
            free = format!("{name}_{count}");
            count += 1;
        }
        self.taken.insert(free.clone());
        free
    }

    /// Lets one of the taken names be used.
    pub fn free(mut self, name: &str) -> Self {
        self.taken.remove(name);
        self
    }
}
