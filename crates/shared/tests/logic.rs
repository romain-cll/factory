use shared::error::AppError;
use shared::types::CreateAgent;
use validator::Validate;

#[test]
fn status_code_reflects_error_class() {
    assert_eq!(AppError::NotFound("x".into()).status_code(), 404);
    assert_eq!(AppError::Unauthorized("x".into()).status_code(), 401);
    assert_eq!(AppError::Forbidden("x".into()).status_code(), 403);
    assert_eq!(AppError::Validation("x".into()).status_code(), 422);
    assert_eq!(AppError::Internal("x".into()).status_code(), 500);
}

#[test]
fn create_agent_valid() {
    let a = CreateAgent {
        name: "App development".into(),
        mission: String::new(),
        model: None,
        fallback_model: None,
    };
    assert!(a.validate().is_ok());
}

#[test]
fn create_agent_rejects_empty_name() {
    let a = CreateAgent {
        name: String::new(),
        mission: String::new(),
        model: None,
        fallback_model: None,
    };
    assert!(a.validate().is_err());
}

#[test]
fn create_agent_rejects_too_long_name() {
    let a = CreateAgent {
        name: "x".repeat(201),
        mission: String::new(),
        model: None,
        fallback_model: None,
    };
    assert!(a.validate().is_err());
}
