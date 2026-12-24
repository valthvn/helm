use serde_json::{Value as Json, json};
use zgx_script::{ScriptHost, Value};

use crate::{auth::text, engine};

/// Where an empty project goes, unless the person chooses a folder.
const PROJECTS: &str = "~/Helm";

/// The folder the person chose in the system's own dialog, or nothing.
pub fn install_dialogs(cx: &zgx_desktop::WindowContext, host: &ScriptHost) {
    let dialogs = cx.dialogs.clone();
    host.async_action("projects.pick_folder", move |arg| {
        let (allowed, dialogs) = (crate::plugins::preview::refuse("projects.pick_folder"), dialogs.clone());
        async move {
            allowed?;
            let title = field(&arg, "title").unwrap_or_else(|| "Choose a Folder".into());
            let chosen = dialogs.open_folder(zgx_desktop::FileDialogOptions::new(title)).await.map_err(|e| e.to_string())?;
            Ok(chosen.map_or(Value::Nil, |path| {
                value(&json!({ "path": path.to_string_lossy(), "git": path.join(".git").exists() }))
            }))
        }
    });
}

pub fn install(host: &ScriptHost) {
    host.async_action("projects.fresh", |arg| { let allowed = crate::plugins::preview::refuse("projects.fresh"); async move { allowed?;
        let name = field(&arg, "name").ok_or("Name the project")?;
        let repo = engine::get().call("CreateRepo", json!({ "name": name, "parent": PROJECTS })).await?;
        Ok(value(&json!({ "path": repo["path"], "name": repo["name"] })))
    } });
    host.async_action("projects.folders", |arg| async move {
        let mut params = json!({});
        if let Some(path) = field(&arg, "path") {
            params["path"] = Json::from(path);
        }
        let found = engine::get().call("ListFolders", params).await?;
        let entries: Vec<Json> = found["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| {
                json!({
                    "name": e["name"],
                    "is_dir": e["isDir"].as_bool().unwrap_or(false),
                    "is_repo": e["isRepo"].as_bool().unwrap_or(false),
                })
            })
            .collect();
        Ok(value(&json!({ "path": found["path"], "entries": entries, "truncated": found["truncated"].as_bool().unwrap_or(false) })))
    });
    host.async_action("projects.drives", |arg| async move {
        let found = engine::get().call("ListDrives", json!({})).await?;
        Ok(value(&found["drives"]))
    });
    host.async_action("projects.search_home", |arg| async move {
        let query = field(&arg, "query").unwrap_or_default();
        let found = engine::get().call("SearchHomeFolders", json!({ "query": query, "limit": 20 })).await?;
        let matches: Vec<Json> = found["matches"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| json!({ "path": m["path"], "relative": m["relative"], "is_repo": m["isRepo"].as_bool().unwrap_or(false) }))
            .collect();
        Ok(value(&json!({ "matches": matches, "indexing": found["indexing"].as_bool().unwrap_or(false) })))
    });
    host.async_action("projects.release_home", |arg| async move {
        let _ = engine::get().call("ReleaseHomeFolderSearch", json!({})).await;
        Ok(Value::Nil)
    });
    host.async_action("projects.clone", |arg| { let allowed = crate::plugins::preview::refuse("projects.clone"); async move { allowed?;
        let url = field(&arg, "url").ok_or("Type the repository's address")?;
        let parent = field(&arg, "parent").ok_or("Choose where to clone it")?;
        let repo = engine::get().call("CloneRepo", json!({ "url": url, "parent": parent })).await?;
        Ok(value(&json!({ "path": repo["path"], "name": repo["name"] })))
    } });
    host.async_action("projects.create", |arg| async move {
        let device = field(&arg, "device").ok_or("Choose a device")?;
        let path = field(&arg, "path").ok_or("Choose a folder")?;
        let id = crate::sessions::new_id();
        let mut params = json!({
            "op": "createSpace",
            "spaceId": id,
            "deviceId": device,
            "path": path,
            "gitDetected": arg.field("git").is_some_and(Value::truthy),
        });
        if let Some(repo) = field(&arg, "repo") {
            params["githubRepo"] = Json::from(repo);
        }
        engine::get().call("Mutate", params).await?;
        Ok(Value::from(id.as_str()))
    });
    host.async_action("projects.delete", |id| { let allowed = crate::plugins::preview::refuse("projects.delete"); async move {
        allowed?;
        let id = text(&id);
        if id.is_empty() {
            return Err("no project".into());
        }
        engine::get().call("Mutate", json!({ "op": "deleteSpace", "spaceId": id })).await?;
        Ok(Value::Nil)
    } });
}

fn field(arg: &Value, key: &str) -> Option<String> {
    arg.field(key).map(text).filter(|s| !s.trim().is_empty())
}

fn value(json: &Json) -> Value {
    Value::from_json(&json.to_string()).unwrap_or(Value::Nil)
}
