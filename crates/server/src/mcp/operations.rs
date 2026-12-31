use super::*;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mode {
    Preview,
    Commit,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub(super) struct Execution {
    /// Defaults to commit. Preview writes a temporary plan but no archive records.
    pub mode: Option<Mode>,
    /// Required for commit; reuse the same key and parameters when retrying.
    pub idempotency_key: Option<String>,
    pub plan_id: Option<Uuid>,
    /// Include local item keys and generated IDs in the commit receipt.
    pub include_item_refs: Option<bool>,
}

pub(super) async fn begin<'a>(
    app: &'a App,
    principal: auth::Principal,
    operation: &str,
    key: &str,
    input: &Value,
) -> std::result::Result<(sqlx::Transaction<'a, sqlx::Postgres>, Option<Value>), ToolError> {
    require(
        !key.trim().is_empty() && key.len() <= 200,
        "Invalid idempotency_key",
    )?;
    let user = principal.actor.require()?;
    let mut canonical = input.clone();
    canonical.sort_all_objects();
    let hash = Sha256::digest(serde_json::to_vec(&canonical).map_err(|_| "Invalid request")?);
    let mut tx = begin_write(app, principal.actor).await?;
    sqlx::query(
        "delete from archive.operation_idempotency where ctid in (
            select ctid from archive.operation_idempotency
            where expires_at <= now() order by expires_at limit 100 for update skip locked
        )",
    )
    .execute(&mut *tx)
    .await?;
    // The unique key serializes concurrent retries, including across workers.
    sqlx::query(
        "insert into archive.operation_idempotency as saved (user_id,client_id,operation,key,request_hash)
         values ($1,$2,$3,$4,$5)
         on conflict (user_id,client_id,operation,key) do update
         set request_hash=excluded.request_hash,result=null,expires_at=excluded.expires_at
         where saved.expires_at <= now()",
    )
    .bind(user).bind(principal.client_id).bind(operation).bind(key).bind(&hash[..])
    .execute(&mut *tx).await?;
    let (previous_hash, result): (Vec<u8>, Option<Value>) = sqlx::query_as(
        "select request_hash,result from archive.operation_idempotency
         where user_id=$1 and client_id=$2 and operation=$3 and key=$4 for update",
    )
    .bind(user)
    .bind(principal.client_id)
    .bind(operation)
    .bind(key)
    .fetch_one(&mut *tx)
    .await?;
    if previous_hash != hash[..] {
        return Err(ToolError::new(
            "IDEMPOTENCY_CONFLICT",
            "This idempotency key was used with different parameters",
        ));
    }
    Ok((tx, result))
}

pub(super) async fn finish(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    principal: auth::Principal,
    operation: &str,
    key: &str,
    result: Value,
) -> ToolResult {
    sqlx::query(
        "update archive.operation_idempotency set result=$5
         where user_id=$1 and client_id=$2 and operation=$3 and key=$4",
    )
    .bind(principal.actor.require()?)
    .bind(principal.client_id)
    .bind(operation)
    .bind(key)
    .bind(&result)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(result)
}

pub(super) async fn plan(
    db: &mut PgConnection,
    principal: auth::Principal,
    operation: &str,
    payload: Value,
    review: &Value,
) -> std::result::Result<(Uuid, chrono::DateTime<chrono::Utc>), ToolError> {
    sqlx::query(
        "delete from archive.mcp_operation_plans where id in (
            select id from archive.mcp_operation_plans
            where expires_at <= now() order by expires_at limit 100 for update skip locked
        )",
    )
    .execute(&mut *db)
    .await?;
    Ok(sqlx::query_as(
        "insert into archive.mcp_operation_plans (user_id,client_id,operation,payload,review,expires_at)
         values ($1,$2,$3,$4,$5,now()+interval '30 minutes') returning id,expires_at",
    )
    .bind(principal.actor.require()?).bind(principal.client_id).bind(operation).bind(payload)
    .bind(review).fetch_one(db).await?)
}

pub(super) async fn consume(
    db: &mut PgConnection,
    principal: auth::Principal,
    operation: &str,
    id: Uuid,
) -> ToolResult {
    let (payload, expired, consumed): (Value, bool, bool) = sqlx::query_as(
        "select payload,expires_at <= clock_timestamp(),consumed_at is not null
         from archive.mcp_operation_plans where id=$1 and user_id=$2 and client_id=$3
         and operation=$4 for update",
    )
    .bind(id)
    .bind(principal.actor.require()?)
    .bind(principal.client_id)
    .bind(operation)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(NOT_FOUND)?;
    if expired || consumed {
        return Err(ToolError::new(
            if expired {
                "PLAN_EXPIRED"
            } else {
                "PLAN_CONSUMED"
            },
            "Create a new preview before submitting again",
        ));
    }
    sqlx::query("update archive.mcp_operation_plans set consumed_at=now() where id=$1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(payload)
}

pub(super) async fn read_plan(
    db: &mut PgConnection,
    principal: auth::Principal,
    id: Uuid,
) -> ToolResult {
    let mut result: Value = sqlx::query_scalar(
        "select jsonb_build_object('plan_id',id,'operation',operation,'expires_at',expires_at,'review',review)
         from archive.mcp_operation_plans where id=$1 and user_id=$2 and client_id=$3
         and expires_at > now() and consumed_at is null",
    )
    .bind(id).bind(principal.actor.require()?).bind(principal.client_id)
    .fetch_optional(&mut *db).await?.ok_or(NOT_FOUND)?;
    if let Some(warnings) = result
        .pointer_mut("/review/summary/warnings")
        .and_then(Value::as_array_mut)
    {
        let ids: Vec<Uuid> = warnings
            .iter()
            .filter_map(|warning| warning["revision_ids"].as_array())
            .flatten()
            .filter_map(|id| serde_json::from_value(id.clone()).ok())
            .collect();
        let visible = versions::visible_question_contents(db, principal.actor, &ids).await?;
        for warning in warnings.iter_mut() {
            if let Some(ids) = warning
                .get_mut("revision_ids")
                .and_then(Value::as_array_mut)
            {
                ids.retain(|id| {
                    serde_json::from_value::<Uuid>(id.clone())
                        .is_ok_and(|id| visible.contains_key(&id))
                });
            }
        }
        warnings.retain(|warning| {
            warning["revision_ids"]
                .as_array()
                .is_none_or(|ids| !ids.is_empty())
        });
    }
    Ok(result)
}
