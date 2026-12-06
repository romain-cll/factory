use shared::error::AppError;
use shared::types::CreateGroup;
use validator::Validate;

#[test]
fn status_code_reflete_la_classe_erreur() {
    assert_eq!(AppError::NotFound("x".into()).status_code(), 404);
    assert_eq!(AppError::Unauthorized("x".into()).status_code(), 401);
    assert_eq!(AppError::Forbidden("x".into()).status_code(), 403);
    assert_eq!(AppError::Validation("x".into()).status_code(), 422);
    assert_eq!(AppError::Internal("x".into()).status_code(), 500);
}

#[test]
fn create_group_valide() {
    let g = CreateGroup {
        name: "Développement appli".into(),
        visibility: "shared".to_string(),
    };
    assert!(g.validate().is_ok());
}

#[test]
fn create_group_rejette_un_nom_vide() {
    let g = CreateGroup {
        name: String::new(),
        visibility: "shared".to_string(),
    };
    assert!(g.validate().is_err());
}

#[test]
fn create_group_rejette_un_nom_trop_long() {
    let g = CreateGroup {
        name: "x".repeat(201),
        visibility: "isolated".to_string(),
    };
    assert!(g.validate().is_err());
}
