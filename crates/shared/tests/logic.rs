use shared::error::AppError;
use shared::types::{CreateAgent, CreateChannel};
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

fn channel(kind: &str, parent_id: Option<shared::types::ChannelId>) -> CreateChannel {
    CreateChannel {
        kind: kind.into(),
        parent_id,
        name: Some("general".into()),
        is_private: None,
    }
}

#[test]
fn channel_shape_accepts_orphan_channel() {
    assert!(channel("channel", None).validate_shape().is_ok());
}

#[test]
fn channel_shape_accepts_channel_under_category() {
    assert!(channel("channel", Some(uuid::Uuid::nil()))
        .validate_shape()
        .is_ok());
}

#[test]
fn channel_shape_accepts_category() {
    assert!(channel("category", None).validate_shape().is_ok());
}

#[test]
fn channel_shape_rejects_category_with_parent() {
    assert_eq!(
        channel("category", Some(uuid::Uuid::nil())).validate_shape(),
        Err("a category has no parent")
    );
}

#[test]
fn channel_shape_rejects_unknown_kind() {
    assert_eq!(
        channel("thread", None).validate_shape(),
        Err("kind must be category, channel or direct")
    );
}
