//! Registers DraftNook with local MCP clients.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstObjectProp, CstRootNode};
use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, Item, Table, TableLike, value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Client {
    Codex,
    GeminiCli,
    Antigravity,
}

impl Client {
    pub const ALL: [Self; 3] = [Self::Codex, Self::GeminiCli, Self::Antigravity];

    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::GeminiCli => "Gemini CLI",
            Self::Antigravity => "Antigravity",
        }
    }

    pub fn reload_hint(self) -> &'static str {
        match self {
            Self::Codex => "Restart Codex or reload the IDE extension.",
            Self::GeminiCli => "Restart Gemini CLI to load the connection.",
            Self::Antigravity => "Reload MCP servers in Antigravity or restart it.",
        }
    }

    pub fn setup(self, url: &str, token: &str) -> io::Result<()> {
        let env_path = |key| {
            std::env::var_os(key)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
        };
        let path = match self {
            Self::Codex => env_path("CODEX_HOME")
                .or_else(|| std::env::home_dir().map(|home| home.join(".codex")))
                .map(|folder| folder.join("config.toml")),
            Self::GeminiCli => env_path("GEMINI_CLI_HOME")
                .or_else(std::env::home_dir)
                .map(|home| home.join(".gemini").join("settings.json")),
            Self::Antigravity => std::env::home_dir()
                .map(|home| home.join(".gemini").join("config").join("mcp_config.json")),
        }
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("The local client configuration folder was not found."))?;
        update_config(&path, self, url, token)
    }
}

fn update_config(path: &Path, client: Client, url: &str, token: &str) -> io::Result<()> {
    // Keep a symlink to the user's config in place.
    let (path, old) = match path.canonicalize() {
        Ok(path) => {
            let old = fs::read_to_string(&path)?;
            (path, Some(old))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => (path.to_owned(), None),
        Err(error) => return Err(error),
    };
    let text = old.as_deref().unwrap_or_default();
    let new = match client {
        Client::Codex => edit_codex(text, url, token)?,
        Client::GeminiCli | Client::Antigravity => edit_google(text, client, url, token)?,
    };
    if old.as_deref() == Some(&new) {
        return Ok(());
    }

    let folder = path
        .parent()
        .ok_or_else(|| io::Error::other("Invalid client config path."))?;
    fs::create_dir_all(folder)?;
    let mut temp = NamedTempFile::new_in(folder)?;
    temp.write_all(new.as_bytes())?;
    temp.as_file().sync_all()?;
    if let Some(old) = old {
        if fs::read_to_string(&path)? != old {
            return Err(io::Error::other(
                "The client configuration changed. Try setting up the connection again.",
            ));
        }
        temp.persist(&path).map_err(|error| error.error)?;
    } else {
        temp.persist_noclobber(&path).map_err(|error| error.error)?;
    }
    Ok(())
}

// Keep existing connections on their original catalog when refreshing credentials.
fn matches_endpoint(existing: Option<&str>, url: &str) -> bool {
    let base = url.strip_suffix("/script").unwrap_or(url);
    existing.is_some_and(|address| {
        [url, base].contains(&address) || address.strip_suffix("/agent") == Some(base)
    })
}

fn edit_codex(text: &str, url: &str, token: &str) -> io::Result<String> {
    let mut config: DocumentMut = text
        .parse()
        .map_err(|_| io::Error::other("Codex config.toml contains invalid TOML."))?;
    let servers = table(config.as_table_mut(), "mcp_servers")?;
    if let Some(server) = servers.get("draftnook").and_then(Item::as_table_like)
        && (!matches_endpoint(server.get("url").and_then(Item::as_str), url)
            || server.contains_key("command")
            || server.contains_key("bearer_token_env_var")
            || server.contains_key("http_headers_helper")
            || server
                .get("environment_id")
                .is_some_and(|item| item.as_str() != Some("local"))
            || server
                .get("env_http_headers")
                .and_then(Item::as_table_like)
                .is_some_and(|headers| {
                    headers
                        .iter()
                        .any(|(key, _)| key.eq_ignore_ascii_case("Authorization"))
                }))
    {
        return Err(io::Error::other(
            "Codex already has a custom MCP server named draftnook.",
        ));
    }
    let server = table(servers, "draftnook")?;
    if !server.contains_key("url") {
        server.insert("url", value(url));
    }
    if server.get("enabled").and_then(Item::as_bool) == Some(false) {
        server.insert("enabled", value(true));
    }
    let headers = table(server, "http_headers")?;
    let authorization = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("Authorization"))
        .map_or_else(|| "Authorization".to_owned(), |(key, _)| key.to_owned());
    let bearer = format!("Bearer {token}");
    if headers.get(&authorization).and_then(Item::as_str) != Some(bearer.as_str()) {
        headers.insert(&authorization, value(bearer));
    }
    Ok(config.to_string())
}

fn edit_google(text: &str, client: Client, url: &str, token: &str) -> io::Result<String> {
    let options = ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    };
    let root = CstRootNode::parse(text, &options)
        .map_err(|_| io::Error::other("The client configuration contains invalid JSON."))?;
    let object = root
        .object_value_or_create()
        .ok_or_else(|| io::Error::other("Expected an object in the client configuration."))?;
    json_property(&object, "mcpServers")?;
    let servers = object
        .object_value_or_create("mcpServers")
        .ok_or_else(|| io::Error::other("Expected mcpServers to be an object."))?;
    let endpoint = if client == Client::GeminiCli {
        "httpUrl"
    } else {
        "serverUrl"
    };
    let bearer = format!("Bearer {token}");
    let Some(existing) = json_property(&servers, "draftnook")? else {
        let entry = CstInputValue::Object(vec![
            (endpoint.to_owned(), url.into()),
            (
                "headers".to_owned(),
                jsonc_parser::json!({ "Authorization": bearer }),
            ),
        ]);
        servers.append("draftnook", entry);
        return Ok(root.to_string());
    };

    let custom_server =
        || io::Error::other("The client already has a custom MCP server named draftnook.");
    let server = existing.object_value().ok_or_else(custom_server)?;
    let primary = json_property(&server, endpoint)?;
    let alternative = json_property(&server, "url")?;
    if alternative.is_some() && (primary.is_some() || client == Client::GeminiCli) {
        return Err(custom_server());
    }
    let address = primary.or(alternative);
    if !matches_endpoint(address.as_ref().and_then(json_string).as_deref(), url)
        || ["command", "authProviderType", "oauth"]
            .iter()
            .any(|key| server.get(key).is_some())
    {
        return Err(custom_server());
    }
    json_property(&server, "headers")?;
    let headers = server
        .object_value_or_create("headers")
        .ok_or_else(|| io::Error::other("Expected the DraftNook headers to be an object."))?;
    let mut credentials = headers.properties().into_iter().filter(|property| {
        property.name().is_some_and(|name| {
            name.decoded_value()
                .is_ok_and(|name| name.eq_ignore_ascii_case("Authorization"))
        })
    });
    let authorization = credentials.next();
    if credentials.next().is_some() {
        return Err(io::Error::other(
            "The DraftNook configuration contains more than one Authorization header.",
        ));
    }
    if let Some(authorization) = authorization {
        if json_string(&authorization).as_deref() != Some(&bearer) {
            authorization.set_value(bearer.into());
        }
    } else {
        headers.append("Authorization", bearer.into());
    }
    if client == Client::Antigravity
        && let Some(disabled) = json_property(&server, "disabled")?
            .and_then(|property| property.value()?.as_boolean_lit())
    {
        disabled.set_value(false);
    }
    Ok(root.to_string())
}

fn json_property(object: &CstObject, key: &str) -> io::Result<Option<CstObjectProp>> {
    let mut matches = object.properties().into_iter().filter(|property| {
        property
            .name()
            .is_some_and(|name| name.decoded_value().is_ok_and(|name| name == key))
    });
    let first = matches.next();
    if matches.next().is_some() {
        return Err(io::Error::other(format!(
            "The client configuration contains duplicate {key} entries."
        )));
    }
    Ok(first)
}

fn json_string(property: &CstObjectProp) -> Option<String> {
    property.value()?.as_string_lit()?.decoded_value().ok()
}

fn table<'a>(parent: &'a mut dyn TableLike, name: &str) -> io::Result<&'a mut dyn TableLike> {
    if !parent.contains_key(name) {
        parent.insert(name, Item::Table(Table::new()));
    }
    parent
        .get_mut(name)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| {
            io::Error::other(format!(
                "Expected {name} to be a table in Codex config.toml."
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "http://127.0.0.1:47800/mcp";

    #[test]
    fn new_connections_use_script_and_existing_connections_keep_their_url() {
        let (agent, script) = (format!("{URL}/agent"), format!("{URL}/script"));
        for client in Client::ALL {
            for initial in [URL, agent.as_str(), script.as_str()] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("config");
                update_config(&path, client, initial, "first").unwrap();
                update_config(&path, client, &script, "second").unwrap();
                let text = fs::read_to_string(path).unwrap();
                assert!(text.contains(&format!(r#""{initial}""#)));
                assert!(text.contains("Bearer second"));
            }
        }
    }

    #[test]
    fn setup_creates_config_and_can_update_the_token() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(".codex/config.toml");
        update_config(&path, Client::Codex, URL, "first").unwrap();
        let first = fs::read_to_string(&path).unwrap();
        assert!(first.contains("Bearer first"));
        let saved =
            format!("# Codex settings\n[mcp_servers.other]\ncommand = \"other\"\n\n{first}");
        fs::write(&path, &saved).unwrap();
        update_config(&path, Client::Codex, URL, "second").unwrap();
        let second = fs::read_to_string(&path).unwrap();
        assert_eq!(second, saved.replace("Bearer first", "Bearer second"));
        update_config(&path, Client::Codex, URL, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), second);
    }

    #[test]
    fn setup_preserves_a_custom_server_and_invalid_config() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        for original in [
            "[unclosed",
            "mcp_servers = 1",
            "[mcp_servers.draftnook]\ncommand = \"custom\"",
        ] {
            fs::write(&path, original).unwrap();
            assert!(update_config(&path, Client::Codex, URL, "token").is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
    }

    #[test]
    fn google_clients_use_their_own_transport_key_and_keep_other_settings() {
        for (client, endpoint) in [
            (Client::GeminiCli, "httpUrl"),
            (Client::Antigravity, "serverUrl"),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("config.json");
            let original = r#"{
  // Keep this comment.
  "otherSetting": true,
  "mcpServers": { "another": { "command": "existing" } }
}"#;
            fs::write(&path, original).unwrap();
            update_config(&path, client, URL, "first").unwrap();
            let first = fs::read_to_string(&path).unwrap();
            assert!(first.contains("// Keep this comment."));
            assert!(first.contains(r#""another": { "command": "existing" }"#));
            assert!(first.contains(&format!(r#""{endpoint}": "{URL}""#)));
            update_config(&path, client, URL, "second").unwrap();
            let second = fs::read_to_string(&path).unwrap();
            assert_eq!(second, first.replace("Bearer first", "Bearer second"));
        }
    }

    #[test]
    fn google_setup_preserves_ambiguous_and_custom_entries() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mcp_config.json");
        for entry in [
            r#"{"command":"custom"}"#.to_owned(),
            format!(r#"{{"serverUrl":"{URL}", "serverUrl":"https://example.com/mcp"}}"#),
            format!(r#"{{"serverUrl":"{URL}", "url":"https://example.com/mcp"}}"#),
        ] {
            let original = format!(r#"{{"mcpServers":{{"draftnook":{entry}}}}}"#);
            fs::write(&path, &original).unwrap();
            assert!(update_config(&path, Client::Antigravity, URL, "token").is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
        fs::write(&path, "").unwrap();
        update_config(&path, Client::Antigravity, URL, "token").unwrap();
        let result = fs::read_to_string(path).unwrap();
        assert!(result.contains("Bearer token"));
    }
}
