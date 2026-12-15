//! Közös teszteszközök: hamis OIDC-szolgáltató és minimális böngésző.
#![allow(dead_code)] // nem minden tesztbináris használja mindet

use std::sync::{Arc, Mutex};

use axum::{
    Form, Json, Router,
    body::Body,
    extract::State,
    http::{Request, Response, header},
    routing::{get, post},
};
use openidconnect::{
    JsonWebKeyId, PrivateSigningKey,
    core::{CoreJwsSigningAlgorithm, CoreRsaPrivateSigningKey},
};
use rsa::{RsaPrivateKey, pkcs1::EncodeRsaPrivateKey, pkcs8::LineEnding};
use serde_json::{Value, json};
use sqlx::PgPool;
use studyroom::{
    AppState,
    auth::{Oidc, Provider},
    config::OidcConfig,
};
use tower::ServiceExt;

pub const CLIENT_ID: &str = "studyroom-app";

pub fn oidc_config(issuer: &str) -> OidcConfig {
    OidcConfig {
        base_url: "http://localhost:8080".parse().unwrap(),
        issuer: issuer.into(),
        internal_url: issuer.into(),
        client_id: CLIENT_ID.into(),
        client_secret: "test".into(),
        providers: vec![Provider::Eduid, Provider::Google],
    }
}

pub fn state(db: PgPool, issuer: &str) -> AppState {
    let oidc = Oidc::new(oidc_config(issuer)).unwrap();
    AppState {
        db,
        oidc: Arc::new(oidc),
    }
}

/// Keycloak nélküli alkalmazás (a belépés nem működik benne).
pub fn app(db: PgPool) -> Router {
    studyroom::app(state(db, "http://127.0.0.1:1/realms/none"))
}

#[derive(Clone)]
pub struct FakeIdp {
    pub issuer: String,
    key: Arc<CoreRsaPrivateSigningKey>,
    /// A következő tokenbe kerülő claimek.
    claims: Arc<Mutex<Value>>,
    /// A legutóbbi token-kérés űrlapja.
    pub token_request: Arc<Mutex<Vec<(String, String)>>>,
}

impl FakeIdp {
    pub async fn start() -> Self {
        let pem = RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048)
            .unwrap()
            .to_pkcs1_pem(LineEnding::LF)
            .unwrap();
        let key =
            CoreRsaPrivateSigningKey::from_pem(&pem, Some(JsonWebKeyId::new("k1".into()))).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let idp = Self {
            issuer: format!("http://{}", listener.local_addr().unwrap()),
            key: Arc::new(key),
            claims: Arc::default(),
            token_request: Arc::default(),
        };
        let router = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/jwks", get(jwks))
            .route("/token", post(token))
            .with_state(idp.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        idp
    }

    pub fn set_claims(&self, claims: Value) {
        *self.claims.lock().unwrap() = claims;
    }

    fn sign(&self, claims: &Value) -> String {
        let enc = |v: &[u8]| base64url(v);
        let head = json!({"alg": "RS256", "typ": "JWT", "kid": "k1"});
        let input = format!(
            "{}.{}",
            enc(head.to_string().as_bytes()),
            enc(claims.to_string().as_bytes())
        );
        let sig = self
            .key
            .sign(
                &CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
                input.as_bytes(),
            )
            .unwrap();
        format!("{input}.{}", enc(&sig))
    }
}

fn base64url(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, b| (n << 8) | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..=chunk.len() {
            out.push(ABC[(n >> (18 - 6 * i)) as usize & 63] as char);
        }
    }
    out
}

async fn discovery(State(idp): State<FakeIdp>) -> Json<Value> {
    let iss = &idp.issuer;
    Json(json!({
        "issuer": iss,
        "authorization_endpoint": format!("{iss}/authorize"),
        "token_endpoint": format!("{iss}/token"),
        "jwks_uri": format!("{iss}/jwks"),
        "end_session_endpoint": format!("{iss}/logout"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
    }))
}

async fn jwks(State(idp): State<FakeIdp>) -> Json<Value> {
    Json(json!({ "keys": [idp.key.as_verification_key()] }))
}

async fn token(State(idp): State<FakeIdp>, Form(form): Form<Vec<(String, String)>>) -> Json<Value> {
    *idp.token_request.lock().unwrap() = form;
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let mut claims = json!({
        "iss": idp.issuer, "aud": CLIENT_ID, "iat": now, "exp": now + 300,
    });
    let extra = idp.claims.lock().unwrap().clone();
    claims
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    Json(json!({
        "access_token": "access", "token_type": "Bearer", "id_token": idp.sign(&claims),
    }))
}

/// Végigviszi a belépést a megadott claimekkel.
pub async fn login(browser: &mut Browser, idp: &FakeIdp, mut claims: Value) -> Response<Body> {
    let url = location(&browser.get("/login?idp=eduid").await);
    let auth: std::collections::HashMap<String, String> = url::Url::parse(&url)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect();
    if claims.get("nonce").is_none() {
        claims["nonce"] = json!(auth["nonce"]);
    }
    idp.set_claims(claims);
    browser
        .get(&format!("/auth/callback?code=abc&state={}", auth["state"]))
        .await
}

/// Egyetlen session-sütit kezelő kliens.
pub struct Browser {
    app: Router,
    pub cookie: Option<String>,
}

impl Browser {
    pub fn new(app: Router) -> Self {
        Self { app, cookie: None }
    }

    pub async fn send(&mut self, method: &str, uri: &str) -> Response<Body> {
        self.request(method, uri, Body::empty()).await
    }

    /// Űrlap elküldése (`application/x-www-form-urlencoded`).
    pub async fn post(&mut self, uri: &str, form: &[(&str, &str)]) -> Response<Body> {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        self.request("POST", uri, Body::from(body)).await
    }

    async fn request(&mut self, method: &str, uri: &str, body: Body) -> Response<Body> {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(cookie) = &self.cookie {
            req = req.header(header::COOKIE, cookie);
        }
        let res = self
            .app
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        if let Some(set) = res.headers().get(header::SET_COOKIE) {
            let pair = set.to_str().unwrap().split(';').next().unwrap();
            self.cookie = Some(pair.to_owned());
        }
        res
    }

    pub async fn get(&mut self, uri: &str) -> Response<Body> {
        self.send("GET", uri).await
    }

    pub async fn get_text(&mut self, uri: &str) -> String {
        text(self.get(uri).await).await
    }
}

pub async fn text(res: Response<Body>) -> String {
    use http_body_util::BodyExt;
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

pub fn location(res: &Response<Body>) -> String {
    res.headers()[header::LOCATION].to_str().unwrap().to_owned()
}

/// Belépett felhasználó hamis eduID-belépéssel.
pub async fn browser(db: &PgPool, sub: &str, neptun: &str) -> Browser {
    let idp = FakeIdp::start().await;
    let app: Router = studyroom::app(state(db.clone(), &idp.issuer));
    let mut browser = Browser::new(app);
    let claims = json!({
        "sub": sub, "idp": "eduid", "email": format!("{sub}@example.hu"),
        "display_name": "Kiss Anna", "neptun": neptun,
    });
    assert_eq!(login(&mut browser, &idp, claims).await.status(), 303);
    browser
}
