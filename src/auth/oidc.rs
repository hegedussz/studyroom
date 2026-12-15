//! OIDC authorization code flow PKCE-vel, a Keycloak felé (ADR-0006).

use anyhow::Context;
use openidconnect::{
    AdditionalClaims, AuthenticationFlow, AuthorizationCode, Client, ClientId, ClientSecret,
    CsrfToken, EmptyExtraTokenFields, EndpointMaybeSet, EndpointNotSet, EndpointSet, IdTokenFields,
    IssuerUrl, JsonWebKeySet, LogoutRequest, Nonce, PkceCodeChallenge, PkceCodeVerifier,
    PostLogoutRedirectUrl, ProviderMetadataWithLogout, RedirectUrl, Scope, StandardErrorResponse,
    StandardTokenResponse, TokenResponse,
    core::{
        CoreAuthDisplay, CoreAuthPrompt, CoreErrorResponseType, CoreGenderClaim, CoreJsonWebKey,
        CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm, CoreResponseType,
        CoreRevocableToken, CoreRevocationErrorResponse, CoreTokenIntrospectionResponse,
        CoreTokenType,
    },
    reqwest,
};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{Identity, Provider, users::parse_neptun};
use crate::config::OidcConfig;

/// A realm saját claimjei (`deploy/keycloak/realm.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExtraClaims {
    /// Melyik identity provideren át történt a belépés (`eduid` / `google`).
    idp: Option<String>,
    /// Az intézménytől kapott teljes név, magyar névsorrendben.
    display_name: Option<String>,
    neptun: Option<String>,
}
impl AdditionalClaims for ExtraClaims {}

type Tokens = StandardTokenResponse<
    IdTokenFields<
        ExtraClaims,
        EmptyExtraTokenFields,
        CoreGenderClaim,
        CoreJweContentEncryptionAlgorithm,
        CoreJwsSigningAlgorithm,
    >,
    CoreTokenType,
>;

type OidcClient = Client<
    ExtraClaims,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    Tokens,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// A megkezdett belépés titkai; a callbackig a sessionben várnak.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct PendingLogin {
    state: CsrfToken,
    nonce: Nonce,
    verifier: PkceCodeVerifier,
}

impl PendingLogin {
    pub fn matches_state(&self, state: &str) -> bool {
        self.state.secret() == state
    }
}

pub struct Oidc {
    config: OidcConfig,
    http: reqwest::Client,
}

impl Oidc {
    pub fn new(config: OidcConfig) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none()) // SSRF ellen
            .timeout(std::time::Duration::from_secs(10))
            .build()?;
        Ok(Self { config, http })
    }

    pub fn uses_https(&self) -> bool {
        self.config.base_url.scheme() == "https"
    }

    /// A bekapcsolt belépési módok.
    pub fn providers(&self) -> &[Provider] {
        &self.config.providers
    }

    fn url(&self, path: &str) -> anyhow::Result<Url> {
        Ok(self.config.base_url.join(path)?)
    }

    /// Minden belépéskor frissen kérjük le: ritka művelet, cserébe az app a
    /// Keycloak nélkül is elindul, és a kulcscsere sem igényel újraindítást.
    async fn metadata(&self) -> anyhow::Result<ProviderMetadataWithLogout> {
        let url = format!(
            "{}/.well-known/openid-configuration",
            self.config.internal_url.trim_end_matches('/')
        );
        let body = self
            .http
            .get(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .context("a Keycloak nem érhető el")?
            .bytes()
            .await?;
        let metadata: ProviderMetadataWithLogout = serde_json::from_slice(&body)?;
        let expected = IssuerUrl::new(self.config.issuer.clone())?;
        anyhow::ensure!(
            *metadata.issuer() == expected,
            "váratlan issuer: {} (OIDC_ISSUER: {})",
            metadata.issuer().as_str(),
            expected.as_str()
        );
        let jwks = JsonWebKeySet::fetch_async(metadata.jwks_uri(), &self.http)
            .await
            .context("a Keycloak kulcsai nem kérhetők le")?;
        Ok(metadata.set_jwks(jwks))
    }

    async fn client(&self) -> anyhow::Result<OidcClient> {
        let redirect = RedirectUrl::from_url(self.url("/auth/callback")?);
        Ok(OidcClient::from_provider_metadata(
            self.metadata().await?,
            ClientId::new(self.config.client_id.clone()),
            Some(ClientSecret::new(self.config.client_secret.clone())),
        )
        .set_redirect_uri(redirect))
    }

    /// A belépés első lépése: hova irányítsuk a böngészőt.
    pub(super) async fn begin(&self, provider: Provider) -> anyhow::Result<(Url, PendingLogin)> {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (url, state, nonce) = self
            .client()
            .await?
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scope(Scope::new("email".into()))
            .add_scope(Scope::new("profile".into()))
            .add_extra_param("kc_idp_hint", provider.as_str())
            .set_pkce_challenge(challenge)
            .url();
        Ok((
            url,
            PendingLogin {
                state,
                nonce,
                verifier,
            },
        ))
    }

    /// A kód beváltása; visszaadja az ellenőrzött adatokat és a nyers
    /// `id_token`-t (a kijelentkezéshez kell).
    pub(super) async fn finish(
        &self,
        code: String,
        pending: PendingLogin,
    ) -> anyhow::Result<(Identity, String)> {
        let client = self.client().await?;
        let tokens = client
            .exchange_code(AuthorizationCode::new(code))?
            .set_pkce_verifier(pending.verifier)
            .request_async(&self.http)
            .await
            .context("a token csere sikertelen")?;
        let id_token = tokens.id_token().context("hiányzik az id_token")?;
        let claims = id_token
            .claims(&client.id_token_verifier(), &pending.nonce)
            .context("érvénytelen id_token")?;

        let extra = claims.additional_claims();
        let provider = extra
            .idp
            .as_deref()
            .and_then(Provider::parse)
            .with_context(|| format!("ismeretlen idp claim: {:?}", extra.idp))?;
        let email = claims
            .email()
            .context("hiányzik az email claim")?
            .to_string();
        let full_name = extra
            .display_name
            .clone()
            .or_else(|| Some(claims.name()?.get(None)?.to_string()))
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| email.clone());

        let identity = Identity {
            subject: claims.subject().to_string(),
            provider,
            email,
            full_name,
            // Csak az intézmény által állított Neptun-kód hiteles.
            neptun_code: match provider {
                Provider::Eduid => extra.neptun.as_deref().and_then(parse_neptun),
                Provider::Google => None,
            },
        };
        Ok((identity, id_token.to_string()))
    }

    /// RP-initiated logout: a Keycloak-session lezárása, majd vissza a kezdőlapra.
    pub(super) async fn logout_url(&self, id_token: &str) -> anyhow::Result<Url> {
        let endpoint = self
            .metadata()
            .await?
            .additional_metadata()
            .end_session_endpoint
            .clone()
            .context("nincs end_session_endpoint")?;
        let mut url = LogoutRequest::from(endpoint)
            .set_client_id(ClientId::new(self.config.client_id.clone()))
            .set_post_logout_redirect_uri(PostLogoutRedirectUrl::from_url(self.url("/")?))
            .http_get_url();
        url.query_pairs_mut().append_pair("id_token_hint", id_token);
        Ok(url)
    }
}
