use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const CLIENT_ID: &str = "00000000402b5328";
const LIVE_AUTH_URL: &str = "https://login.live.com/oauth20_authorize.srf";
const LIVE_TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const REDIRECT_URI: &str = "https://login.live.com/oauth20_desktop.srf";
const LIVE_SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
}

#[derive(Serialize, Deserialize)]
struct Cache {
    refresh_token: String,
}

fn auth_url() -> Result<String> {
    let url = reqwest::Url::parse_with_params(
        LIVE_AUTH_URL,
        &[
            ("client_id", CLIENT_ID),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT_URI),
            ("scope", LIVE_SCOPE),
            ("prompt", "select_account"),
            ("display", "touch"),
        ],
    )?;
    Ok(url.to_string())
}

fn extract_code(input: &str) -> Result<String> {
    let input = input.trim();
    if !input.contains("://") {
        return Ok(input.to_owned());
    }
    let url = reqwest::Url::parse(input)?;
    for (key, value) in url.query_pairs() {
        if key == "code" {
            return Ok(value.into_owned());
        }
    }
    bail!("no code parameter in the address")
}

fn request_token(client: &Client, extra: &[(&str, &str)]) -> Result<(String, Option<String>)> {
    let mut form = vec![
        ("client_id", CLIENT_ID),
        ("redirect_uri", REDIRECT_URI),
        ("scope", LIVE_SCOPE),
    ];
    form.extend_from_slice(extra);
    let response = client
        .post(LIVE_TOKEN_URL)
        .form(&form)
        .send()
        .with_context(|| "failed to contact Microsoft")?
        .error_for_status()
        .with_context(|| "Microsoft rejected the token request")?;
    let json: serde_json::Value = response
        .json()
        .with_context(|| "Microsoft returned an invalid response")?;
    let access = json["access_token"]
        .as_str()
        .context("no access_token in Microsoft's response")?
        .to_owned();
    let refresh = json["refresh_token"].as_str().map(str::to_owned);
    Ok((access, refresh))
}

fn xbox_token(client: &Client, microsoft_token: &str) -> Result<(String, String)> {
    let response = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("t={microsoft_token}"),
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        }))
        .send()?
        .error_for_status()
        .with_context(|| "Xbox Live authentication failed")?;
    let json: serde_json::Value = response.json()?;
    let token = json["Token"]
        .as_str()
        .context("no Token in Xbox Live's response")?
        .to_owned();
    let uhs = json["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .context("no uhs in Xbox Live's response")?
        .to_owned();
    Ok((token, uhs))
}

fn xsts_token(client: &Client, xbl_token: &str) -> Result<String> {
    let response = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&serde_json::json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl_token],
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
        }))
        .send()?
        .error_for_status()
        .with_context(|| "XSTS authentication failed")?;
    let json: serde_json::Value = response.json()?;
    json["Token"]
        .as_str()
        .map(str::to_owned)
        .context("no Token in XSTS response")
}

fn minecraft_token(client: &Client, xsts: &str, uhs: &str) -> Result<String> {
    let response = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&serde_json::json!({
            "identityToken": format!("XBL3.0 x={uhs};{xsts}"),
        }))
        .send()?
        .error_for_status()
        .with_context(|| "Minecraft Services sign-in failed")?;
    let json: serde_json::Value = response.json()?;
    json["access_token"]
        .as_str()
        .map(str::to_owned)
        .context("no access_token in Minecraft's response")
}

fn profile(client: &Client, token: &str) -> Result<(String, String)> {
    let response = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(token)
        .send()?
        .error_for_status()
        .with_context(|| "failed to get Minecraft profile")?;
    let json: serde_json::Value = response.json()?;
    let uuid = json["id"].as_str().context("no id in profile")?.to_owned();
    let name = json["name"]
        .as_str()
        .context("no name in profile")?
        .to_owned();
    Ok((uuid, name))
}

fn build_session(client: &Client, microsoft_token: &str) -> Result<Session> {
    let (xbl, uhs) = xbox_token(client, microsoft_token)?;
    let xsts = xsts_token(client, &xbl)?;
    let token = minecraft_token(client, &xsts, &uhs)?;
    let (uuid, name) = profile(client, &token)?;
    Ok(Session {
        name,
        uuid,
        access_token: token,
    })
}

fn save_cache(path: &Path, refresh_token: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        path,
        serde_json::to_string(&Cache {
            refresh_token: refresh_token.to_owned(),
        })?,
    )?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

fn login(client: &Client, cache_path: &Path) -> Result<Session> {
    println!("Open this in your browser:");
    println!("{}", auth_url()?);
    println!();
    println!(
        "After signing in, copy the address from the browser bar (it starts with {}?code=...) and paste it here:",
        REDIRECT_URI
    );
    print!("> ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .context("failed to read input")?;
    if input.trim().is_empty() {
        bail!("no address entered");
    }
    let code = extract_code(&input)?;
    let (access, refresh) = request_token(
        client,
        &[
            ("code", code.as_str()),
            ("grant_type", "authorization_code"),
        ],
    )?;
    let session = build_session(client, &access)?;
    if let Some(refresh) = refresh {
        save_cache(cache_path, &refresh)?;
    }
    Ok(session)
}

pub fn session(client: &Client, data_root: &Path) -> Result<Session> {
    let cache_path = data_root.join("msa.json");
    if cache_path.is_file() {
        if let Ok(text) = fs::read_to_string(&cache_path) {
            if let Ok(cache) = serde_json::from_str::<Cache>(&text) {
                match request_token(
                    client,
                    &[
                        ("refresh_token", cache.refresh_token.as_str()),
                        ("grant_type", "refresh_token"),
                    ],
                ) {
                    Ok((access, refresh)) => {
                        let result = build_session(client, &access);
                        if let Ok(session) = result {
                            if let Some(refresh) = refresh {
                                let _ = save_cache(&cache_path, &refresh);
                            }
                            return Ok(session);
                        }
                    }
                    Err(_) => println!("Token expired, signing in again."),
                }
            }
        }
    }
    login(client, &cache_path)
}
