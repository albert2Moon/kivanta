pub mod admin;
pub mod auth;
pub mod billing;
pub mod business_payments;
pub mod casework;
pub mod contact;
pub mod control;
pub mod credentials;
pub mod data;
pub mod health;
pub mod invitations;
pub mod me;
pub mod notifications;
pub mod onboarding;
pub mod organizations;
pub mod payments;
pub mod payouts;
pub mod projects;
pub mod verification;

use serde::{Deserialize, Serialize};

/// Success envelope: every successful JSON response is `{ "data": ... }`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Data<T> {
    pub data: T,
}

impl<T> Data<T> {
    pub fn new(data: T) -> crate::extract::Json<Self> {
        crate::extract::Json(Self { data })
    }
}

/// Offset pagination for administrative listings.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct PageQuery {
    /// 1–200, default 50.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl PageQuery {
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(50).clamp(1, 200)
    }
    pub fn offset(&self) -> i64 {
        self.offset.unwrap_or(0).max(0)
    }
}
