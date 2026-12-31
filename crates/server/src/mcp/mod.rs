mod archive;
mod auth;
mod documents;
mod operations;
mod practice;
mod question_bank;
mod resources;
mod server;
mod writes;

use super::*;
use exam_commons_domain::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::{HashMap, HashSet};

pub(crate) use auth::routes;
pub use server::check_tool_schemas;

type ToolResult = std::result::Result<Value, ToolError>;

struct ToolError(Value);

impl From<ApiError> for ToolError {
    fn from(error: ApiError) -> Self {
        let code = match error.0 {
            StatusCode::NOT_FOUND => "NOT_FOUND",
            StatusCode::FORBIDDEN => "FORBIDDEN",
            StatusCode::UNAUTHORIZED => "AUTH_REQUIRED",
            StatusCode::CONFLICT => "CONFLICT",
            StatusCode::UNPROCESSABLE_ENTITY => "VALIDATION_ERROR",
            _ => "SERVICE_UNAVAILABLE",
        };
        Self::new(code, error.1)
    }
}

impl From<sqlx::Error> for ToolError {
    fn from(error: sqlx::Error) -> Self {
        ApiError::from(error).into()
    }
}

impl From<&'static str> for ToolError {
    fn from(error: &'static str) -> Self {
        ApiError::from(error).into()
    }
}

impl ToolError {
    fn new(code: &str, message: &str) -> Self {
        Self(json!({"code":code,"message":message}))
    }

    fn at(mut self, field: &str, value: impl Serialize) -> Self {
        self.0[field] = json!(value);
        self
    }
}

fn bounded(len: usize, max: usize) -> Result<()> {
    require(
        (1..=max).contains(&len),
        "Batch is empty or exceeds the supported limit",
    )?;
    Ok(())
}
