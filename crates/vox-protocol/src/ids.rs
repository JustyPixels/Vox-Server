use uuid::Uuid;

/// Generates a time-ordered UUIDv7 (RFC 9562) for canonical entity and message identifiers.
#[must_use]
pub fn new_id() -> Uuid {
    Uuid::now_v7()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_version_7_uuids_in_order() {
        let first = new_id();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = new_id();

        assert_eq!(first.get_version_num(), 7);
        assert_eq!(second.get_version_num(), 7);
        assert!(first < second);
    }
}
