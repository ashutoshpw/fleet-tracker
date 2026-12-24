//! Iteration order of Java's `HashSet` and `HashMap`, which decides the order of Traccar's events.

fn string_hash(text: &str) -> i32 {
    text.encode_utf16().fold(0i32, |hash, unit| hash.wrapping_mul(31).wrapping_add(unit as i32))
}

fn long_hash(value: i64) -> i32 {
    (value ^ (value as u64 >> 32) as i64) as i32
}

fn bucket(hash: i32, capacity: usize) -> usize {
    (hash ^ (hash as u32 >> 16) as i32) as u32 as usize & (capacity - 1)
}

/// Capacity after adding elements one by one to an empty set.
fn grown_capacity(count: usize) -> usize {
    let mut capacity = 16;
    while count > capacity / 4 * 3 {
        capacity *= 2;
    }
    capacity
}

/// Capacity of `new HashSet<>(collection)`.
fn copied_capacity(count: usize) -> usize {
    ((count as f32 / 0.75) as usize + 1).max(16).next_power_of_two()
}

fn distinct<T: PartialEq>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut result = Vec::new();
    for item in items {
        if !result.contains(&item) {
            result.push(item);
        }
    }
    result
}

/// `new HashSet<>(Arrays.asList(items))`. The capacity counts repeated items too.
pub fn string_set<'a>(items: &[&'a str]) -> Vec<&'a str> {
    let capacity = copied_capacity(items.len());
    let mut result = distinct(items.iter().copied());
    result.sort_by_key(|item| bucket(string_hash(item), capacity));
    result
}

/// An empty `HashSet<String>` or `HashMap<String, _>` that was filled one by one.
pub fn grown_string_set<'a>(items: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut result = distinct(items);
    let capacity = grown_capacity(result.len());
    result.sort_by_key(|item| bucket(string_hash(item), capacity));
    result
}

/// An empty `HashSet<Long>` that was filled one by one.
pub fn grown_long_set(items: &[i64]) -> Vec<i64> {
    let mut result = distinct(items.iter().copied());
    let capacity = grown_capacity(result.len());
    result.sort_by_key(|item| bucket(long_hash(*item), capacity));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected orders were printed by Java 21.
    #[test]
    fn orders_match_java() {
        let alarms = ["sos", "general", "lowBattery", "powerCut"];
        assert_eq!(string_set(&alarms), ["general", "powerCut", "lowBattery", "sos"]);
        assert_eq!(grown_long_set(&[100, 1, 17, 33, 5]), [1, 17, 33, 100, 5]);
        let many: Vec<i64> = (0..16).map(|i| (1 + i * 13) * 7).collect();
        let expected = [1281, 98, 644, 1190, 7, 553, 1099, 462, 1008, 371, 917, 280, 826, 1372, 189, 735];
        assert_eq!(grown_long_set(&many), expected);
        let notificators = "web,mail,sms,firebase,traccar,telegram,pushover,command,whatsapp";
        let expected = ["whatsapp", "mail", "traccar", "web", "sms", "telegram", "pushover", "firebase", "command"];
        assert_eq!(grown_string_set(notificators.split(',')), expected);
    }

    #[test]
    fn repeated_items_count_once() {
        assert_eq!(string_set(&["a", "a", "b"]), ["a", "b"]);
        assert_eq!(grown_long_set(&[2, 1, 2]), [1, 2]);
        assert!(grown_long_set(&[]).is_empty());
    }
}
