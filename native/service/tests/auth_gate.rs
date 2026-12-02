use otools_vpn_service::auth::AuthGate;
#[test]
fn challenges_are_bound_to_profile_and_attempt() {
    let a = AuthGate::new("office", "attempt-a");
    let b = AuthGate::new("lab", "attempt-b");
    assert!(a.check("office", "attempt-a", &a.challenge_id).is_ok());
    assert!(a.check("lab", "attempt-b", &b.challenge_id).is_err());
    assert!(a.check("office", "old-attempt", &a.challenge_id).is_err());
}
#[test]
fn resend_is_rate_limited_and_cancel_invalidates() {
    let mut a = AuthGate::new("office", "attempt-a");
    let id = a.challenge_id.clone();
    assert!(a.reserve_resend(100).is_ok());
    assert!(a.reserve_resend(101).is_err());
    a.note_resend_interval(100, 60);
    assert!(a.reserve_resend(159).is_err());
    assert!(a.reserve_resend(160).is_ok());
    a.cancel();
    assert!(a.check("office", "attempt-a", &id).is_err());
}
#[test]
fn code_validation_preserves_leading_zero() {
    assert_eq!(AuthGate::code(" 001234 ").unwrap(), "001234");
    assert!(AuthGate::code("").is_err());
    assert!(AuthGate::code("123\n456").is_err());
}
