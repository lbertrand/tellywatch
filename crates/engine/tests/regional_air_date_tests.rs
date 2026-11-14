use engine::pure::regional_air_date::{
    evaluate_regional_air_date, RegionalAirDateStatus, RegionalAirDateValidator,
};

#[test]
fn test_regional_air_date_foreign_origin_without_uk_schedule() {
    let status = evaluate_regional_air_date(Some("CA"), Some("CBC"), false);
    assert_eq!(
        status,
        RegionalAirDateStatus::ForeignOriginOnly {
            origin_country: "CA".to_string(),
            original_network: Some("CBC".to_string()),
        }
    );
    assert!(!RegionalAirDateValidator::is_included_in_drops(
        Some("CA"),
        Some("CBC"),
        false
    ));
}

#[test]
fn test_regional_air_date_foreign_origin_with_uk_schedule() {
    let status = evaluate_regional_air_date(Some("US"), Some("HBO"), true);
    assert_eq!(status, RegionalAirDateStatus::UkVerified);
    assert!(RegionalAirDateValidator::is_included_in_drops(
        Some("US"),
        Some("HBO"),
        true
    ));
}

#[test]
fn test_regional_air_date_uk_origin() {
    let status = evaluate_regional_air_date(Some("GB"), Some("BBC One"), false);
    assert_eq!(status, RegionalAirDateStatus::UkOrigin);
    assert!(RegionalAirDateValidator::is_included_in_drops(
        Some("GB"),
        Some("BBC One"),
        false
    ));

    // Case insensitivity check
    let status_lower = evaluate_regional_air_date(Some("gb"), None, false);
    assert_eq!(status_lower, RegionalAirDateStatus::UkOrigin);
}

#[test]
fn test_regional_air_date_none_origin() {
    let status_unverified = evaluate_regional_air_date(None, None, false);
    assert_eq!(status_unverified, RegionalAirDateStatus::UkOrigin);

    let status_verified = evaluate_regional_air_date(None, None, true);
    assert_eq!(status_verified, RegionalAirDateStatus::UkVerified);
}

#[test]
fn test_regional_air_date_foreign_global_svod_without_uk_linear_schedule() {
    let status_prime = evaluate_regional_air_date(Some("US"), Some("Prime Video"), false);
    assert_eq!(status_prime, RegionalAirDateStatus::UkVerified);
    assert!(RegionalAirDateValidator::is_included_in_drops(
        Some("US"),
        Some("Prime Video"),
        false
    ));

    let status_netflix = evaluate_regional_air_date(Some("US"), Some("Netflix"), false);
    assert_eq!(status_netflix, RegionalAirDateStatus::UkVerified);

    let status_apple = evaluate_regional_air_date(Some("US"), Some("Apple TV+"), false);
    assert_eq!(status_apple, RegionalAirDateStatus::UkVerified);
}
