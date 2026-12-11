use axum::{
    extract::{State, Form},
    Json,
};
use serde::{Deserialize, Serialize};
use crate::{
    error::Result,
    models::BaseResultType,
    state::AppState,
};

/// Query session request
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct QuerySessionRequest {
    pub session_id: Option<String>,
}

/// Query session response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct QuerySessionResponse {
    pub base_result: i32,
    pub is_valid: bool,
}

/// Handle query session request
pub async fn query_session(
    State(state): State<AppState>,
    Form(req): Form<QuerySessionRequest>,
) -> Result<Json<QuerySessionResponse>> {
    let is_valid = if let Some(session_id) = &req.session_id {
        state.get_session(session_id).is_some()
    } else {
        false
    };

    Ok(Json(QuerySessionResponse {
        base_result: BaseResultType::Success as i32,
        is_valid,
    }))
}

/// App version info for platform compatibility
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppVersionInfo {
    pub platform: String,
    pub min_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotfix_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch_version_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cdn_proxy_url: Option<String>,
}

/// Server info returned in host query response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppServerInfo {
    pub name: String,
    pub host: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub https: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login_server: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cookie_keyword: Option<String>,
}

/// VersionedHost - contains server list and app version info
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct VersionedHost {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub app_version: Vec<AppVersionInfo>,
    pub server: Vec<AppServerInfo>,
}

/// The client's patch CDN for one platform. With `SPRK_ASSETS_CDN_URL` set
/// (the update service's `/updates/assets/` URL), each platform gets its own
/// assets under it; otherwise the game's empty `/cdn/` patch is used.
/// The launcher (Windows) and the Android bootstrap install code; the game
/// downloads its assets from here on every platform.
fn cdn_url(scheme_host: &str, platform: &str) -> String {
    match std::env::var("SPRK_ASSETS_CDN_URL") {
        Ok(base) if !base.trim().is_empty() => assets_cdn_url(base.trim(), platform),
        _ => format!("{scheme_host}/cdn/"),
    }
}

fn assets_cdn_url(base: &str, platform: &str) -> String {
    format!("{}/{platform}/", base.trim_end_matches('/'))
}

fn cdn_url_with_override(scheme_host: &str, platform: &str, override_base: Option<&str>) -> String {
    if let Some(base) = override_base.map(str::trim).filter(|s| !s.is_empty()) {
        return assets_cdn_url(base, platform);
    }
    cdn_url(scheme_host, platform)
}

fn build_host_info(
    host: String,
    use_https: bool,
    server_name: String,
    login_server: Option<String>,
    assets_cdn_override: Option<&str>,
) -> Vec<VersionedHost> {
    let scheme = if use_https { "https" } else { "http" };
    // LoginServer must end with / as client appends paths directly
    let login_server = login_server.unwrap_or_else(|| format!("{scheme}://{host}/"));
    let scheme_host = format!("{scheme}://{host}");

    vec![VersionedHost {
        r#type: None,
        description: Some("Private Server".to_string()),
        app_version: vec![
            // Windows Standalone
            AppVersionInfo {
                platform: "StandaloneWindows".to_string(),
                min_version: "00.00.001".to_string(), // Accept any version >= this
                hotfix_version: None,
                patch_version_url: None,
                cdn_proxy_url: Some(cdn_url_with_override(
                    &scheme_host,
                    "StandaloneWindows",
                    assets_cdn_override,
                )),
            },
            // Also support Android just in case
            AppVersionInfo {
                platform: "Android".to_string(),
                min_version: "00.00.001".to_string(),
                hotfix_version: None,
                patch_version_url: None,
                cdn_proxy_url: Some(cdn_url_with_override(
                    &scheme_host,
                    "Android",
                    assets_cdn_override,
                )),
            },
            // iOS
            AppVersionInfo {
                platform: "iOS".to_string(),
                min_version: "00.00.001".to_string(),
                hotfix_version: None,
                patch_version_url: None,
                cdn_proxy_url: Some(cdn_url_with_override(
                    &scheme_host,
                    "iOS",
                    assets_cdn_override,
                )),
            },
        ],
        server: vec![AppServerInfo {
            name: server_name,
            host,
            opened: Some(true),
            https: Some(use_https),
            login_server: Some(login_server),
            cookie_keyword: None,
        }],
    }]
}

/// Handle initial host query from client (environment-backed).
/// The client fetches this URL to get the list of available game servers
/// Paths: /host.json (launcher) and /sprk/live/{version}/{hostfile} (QueryHost
/// fallback in resources.assets).
///
/// IMPORTANT: Response must be an ARRAY of VersionedHost objects
pub async fn get_host_info() -> Json<Vec<VersionedHost>> {
    let host = std::env::var("SERVER_HOST").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
    let use_https = std::env::var("SERVER_HTTPS").map(|v| v == "true").unwrap_or(false);
    let server_name = std::env::var("SERVER_NAME").unwrap_or_else(|_| "Local".to_string());
    let login_server = std::env::var("LOGIN_SERVER").ok();
    Json(build_host_info(host, use_https, server_name, login_server, None))
}

/// State-aware host query handler: uses `AppState.host_overrides` when running
/// embedded via Android FFI (`start_server` + `server-offline.json`), and falls
/// back to environment variables otherwise.
pub async fn get_host_info_with_state(State(state): State<AppState>) -> Json<Vec<VersionedHost>> {
    if let Some(ov) = state.host_overrides.as_deref() {
        return Json(build_host_info(
            ov.server_host.clone(),
            ov.server_https,
            ov.server_name.clone(),
            ov.login_server.clone(),
            ov.assets_cdn_url.as_deref(),
        ));
    }
    get_host_info().await
}


#[cfg(test)]
mod cdn_url_tests {
    #[test]
    fn asset_cdn_url_is_per_platform_with_one_slash() {
        for base in ["https://h/updates/assets", "https://h/updates/assets/"] {
            assert_eq!(
                super::assets_cdn_url(base, "Android"),
                "https://h/updates/assets/Android/"
            );
        }
    }
}

#[cfg(test)]
mod default_cdn_tests {
    #[test]
    fn without_an_asset_service_every_platform_gets_the_empty_patch() {
        if std::env::var_os("SPRK_ASSETS_CDN_URL").is_none() {
            assert_eq!(super::cdn_url("http://h", "StandaloneWindows"), "http://h/cdn/");
            assert_eq!(super::cdn_url("http://h", "Android"), "http://h/cdn/");
        }
    }
}
