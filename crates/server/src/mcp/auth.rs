use super::*;
use axum::{
    extract::{Request, State},
    http::{HeaderValue, header, request::Parts},
    middleware::{self, Next},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use url::Url;

const METADATA_PATH: &str = "/.well-known/oauth-protected-resource/mcp";

#[derive(Clone)]
struct Config {
    resource: String,
    issuer: String,
    challenge: HeaderValue,
}

#[derive(Clone, Copy)]
pub(super) struct Principal {
    pub actor: Actor,
    pub client_id: Uuid,
}

impl Config {
    fn new(app: &App, resource: &str) -> Option<(Self, Url)> {
        let resource = Url::parse(resource).ok()?;
        let loopback = matches!(resource.host_str()?, "localhost" | "127.0.0.1" | "[::1]");
        if !(resource.scheme() == "https" || (loopback && resource.scheme() == "http"))
            || !resource.username().is_empty()
            || resource.password().is_some()
            || resource.path() != "/mcp"
            || resource.query().is_some()
            || resource.fragment().is_some()
        {
            return None;
        }
        let issuer = app.supabase.as_ref()?.auth_issuer();
        let metadata = resource.join(METADATA_PATH).ok()?;
        let challenge =
            HeaderValue::from_str(&format!("Bearer resource_metadata=\"{metadata}\"")).ok()?;
        Some((
            Self {
                resource: resource.to_string(),
                issuer,
                challenge,
            },
            resource,
        ))
    }
}

pub(crate) fn routes(app: &App, resource: Option<&str>) -> Router<App> {
    let Some((config, resource)) = resource.and_then(|url| Config::new(app, url)) else {
        return Router::new();
    };
    let host = &resource[url::Position::BeforeHost..url::Position::AfterPort];
    let transport = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(MAX_REQUEST_BODY_BYTES)
        .with_allowed_hosts(vec![host.to_owned()])
        .with_allowed_origins(vec![resource.origin().ascii_serialization()])
        .enforce_origin_validation();
    let service_app = app.clone();
    let service = StreamableHttpService::new(
        move || Ok(server::Server::new(service_app.clone())),
        std::sync::Arc::new(LocalSessionManager::default()),
        transport,
    );
    let state = (app.clone(), config.clone());
    let metadata = json!({
        "resource":config.resource,
        "resource_name":"Exam Commons",
        "authorization_servers":[config.issuer],
        "bearer_methods_supported":["header"],
        "scopes_supported":["openid"]
    });
    Router::new()
        .route_service("/mcp", service)
        .route_layer(middleware::from_fn_with_state(state, authenticate))
        .route(METADATA_PATH, get(move || async move { Json(metadata) }))
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    Single(String),
    Multiple(Vec<String>),
}

#[derive(Deserialize)]
struct Claims {
    sub: Uuid,
    iss: String,
    aud: Audience,
    client_id: Uuid,
    role: String,
    session_id: Uuid,
    exp: i64,
}

fn claims(token: &str) -> Result<Claims> {
    let payload = token.split('.').nth(1).ok_or(AUTH_REQUIRED)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload).map_err(|_| AUTH_REQUIRED)?;
    serde_json::from_slice(&bytes).map_err(|_| AUTH_REQUIRED)
}

async fn authenticate(
    State((app, config)): State<(App, Config)>,
    request: Request,
    next: Next,
) -> Response {
    let (mut parts, body) = request.into_parts();
    match principal(&app, &config, &parts).await {
        Ok(principal) => {
            parts.extensions.insert(principal);
            next.run(Request::from_parts(parts, body)).await
        }
        Err(error) => {
            let mut response = error.into_response();
            if response.status() == StatusCode::UNAUTHORIZED {
                response
                    .headers_mut()
                    .insert(header::WWW_AUTHENTICATE, config.challenge);
            }
            response
        }
    }
}

async fn principal(app: &App, config: &Config, parts: &Parts) -> Result<Principal> {
    let token = bearer(parts)?.ok_or(AUTH_REQUIRED)?;
    let claims = claims(token)?;
    let bound = match claims.aud {
        Audience::Single(audience) => audience == config.resource,
        Audience::Multiple(audiences) => audiences.as_slice() == [config.resource.as_str()],
    };
    if !bound
        || claims.iss != config.issuer
        || claims.role != "authenticated"
        || claims.session_id.is_nil()
        || claims.client_id.is_nil()
        || claims.exp <= chrono::Utc::now().timestamp()
    {
        return Err(AUTH_REQUIRED);
    }
    // The decoded payload is only a prefilter. Supabase validates the same bearer
    // token and its OAuth session; never authorize from unverified JWT claims.
    let identity = app
        .supabase
        .as_ref()
        .ok_or(AUTH_REQUIRED)?
        .oauth_identity(token)
        .await
        .map_err(|err| auth_error(err.status()))?;
    if identity.id != claims.sub {
        return Err(AUTH_REQUIRED);
    }
    Ok(Principal {
        actor: Actor::for_user(app, identity.id).await?,
        client_id: claims.client_id,
    })
}
