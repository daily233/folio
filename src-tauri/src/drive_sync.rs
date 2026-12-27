use crate::models::DriveConfig;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

const DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DriveFileResp {
    id: String,
}

#[derive(Debug, Deserialize)]
struct DriveFileList {
    files: Vec<DriveFileResp>,
}

#[derive(Debug, Deserialize)]
struct DriveAboutUser {
    #[serde(rename = "emailAddress")]
    email_address: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DriveAbout {
    user: Option<DriveAboutUser>,
}

pub struct DriveClient {
    http: Client,
}

impl DriveClient {
    pub fn new() -> Self {
        Self {
            http: Client::new(),
        }
    }

    pub async fn refresh_access_token(&self, cfg: &mut DriveConfig) -> Result<String, String> {
        if let Some(ref token) = cfg.access_token {
            if !token.is_empty() && cfg.refresh_token.is_none() {
                return Ok(token.clone());
            }
        }
        let refresh = cfg
            .refresh_token
            .clone()
            .ok_or_else(|| "Google Drive 未登录（缺少 refresh_token）".to_string())?;
        if cfg.client_id.is_empty() {
            return Err("请先配置 Google OAuth Client ID".to_string());
        }

        let resp = self
            .http
            .post(GOOGLE_TOKEN_URL)
            .form(&[
                ("client_id", cfg.client_id.as_str()),
                ("client_secret", cfg.client_secret.as_str()),
                ("refresh_token", refresh.as_str()),
                ("grant_type", "refresh_token"),
            ])
            .send()
            .await
            .map_err(|e| format!("refresh token request failed: {e}"))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("refresh token failed: {body}"));
        }

        let parsed: TokenResponse = resp.json().await.map_err(|e| e.to_string())?;
        cfg.access_token = Some(parsed.access_token.clone());
        if let Some(rt) = parsed.refresh_token {
            cfg.refresh_token = Some(rt);
        }
        Ok(parsed.access_token)
    }

    pub async fn exchange_auth_code(
        &self,
        cfg: &mut DriveConfig,
        code: &str,
        redirect_uri: &str,
    ) -> Result<(), String> {
        let resp = self
            .http
            .post(GOOGLE_TOKEN_URL)
            .form(&[
                ("code", code),
                ("client_id", cfg.client_id.as_str()),
                ("client_secret", cfg.client_secret.as_str()),
                ("redirect_uri", redirect_uri),
                ("grant_type", "authorization_code"),
            ])
            .send()
            .await
            .map_err(|e| format!("oauth exchange error: {e}"))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("oauth exchange rejected: {body}"));
        }

        let token: TokenResponse = resp.json().await.map_err(|e| e.to_string())?;
        cfg.access_token = Some(token.access_token.clone());
        if let Some(rt) = token.refresh_token {
            cfg.refresh_token = Some(rt);
        }

        // Fetch account email
        if let Ok(about_resp) = self
            .http
            .get(format!("{DRIVE_API_BASE}/about?fields=user(emailAddress)"))
            .bearer_auth(&token.access_token)
            .send()
            .await
        {
            if let Ok(about) = about_resp.json::<DriveAbout>().await {
                cfg.account_email = about.user.and_then(|u| u.email_address);
            }
        }

        // Ensure root folder exists on Drive
        let root_id = self
            .find_or_create_folder(&token.access_token, &cfg.root_folder_name, None)
            .await?;
        cfg.root_folder_id = Some(root_id);
        cfg.enabled = true;
        Ok(())
    }

    pub async fn ensure_nested_folder(
        &self,
        cfg: &mut DriveConfig,
        relative_folder_path: &str,
    ) -> Result<String, String> {
        let token = self.get_valid_token(cfg).await?;
        let mut parent_id = match cfg.root_folder_id.clone() {
            Some(id) if !id.is_empty() => id,
            _ => {
                let id = self
                    .find_or_create_folder(&token, &cfg.root_folder_name, None)
                    .await?;
                cfg.root_folder_id = Some(id.clone());
                id
            }
        };

        for segment in relative_folder_path
            .split('/')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parent_id = self
                .find_or_create_folder(&token, segment, Some(&parent_id))
                .await?;
        }
        Ok(parent_id)
    }

    async fn find_or_create_folder(
        &self,
        token: &str,
        name: &str,
        parent_id: Option<&str>,
    ) -> Result<String, String> {
        let escaped = name.replace('\'', "\\'");
        let mut q = format!(
            "mimeType='application/vnd.google-apps.folder' and name='{escaped}' and trashed=false"
        );
        if let Some(pid) = parent_id {
            q.push_str(&format!(" and '{pid}' in parents"));
        }

        let list_url = format!(
            "{DRIVE_API_BASE}/files?q={}&fields=files(id)&pageSize=1",
            urlencoding::encode(&q)
        );
        let list_resp = self
            .http
            .get(&list_url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| format!("drive query folder: {e}"))?;

        if list_resp.status().is_success() {
            if let Ok(parsed) = list_resp.json::<DriveFileList>().await {
                if let Some(found) = parsed.files.into_iter().next() {
                    return Ok(found.id);
                }
            }
        }

        let mut meta = json!({
            "name": name,
            "mimeType": "application/vnd.google-apps.folder"
        });
        if let Some(pid) = parent_id {
            meta["parents"] = json!([pid]);
        }

        let create_resp = self
            .http
            .post(format!("{DRIVE_API_BASE}/files?fields=id"))
            .bearer_auth(token)
            .json(&meta)
            .send()
            .await
            .map_err(|e| format!("drive create folder: {e}"))?;

        if !create_resp.status().is_success() {
            let body = create_resp.text().await.unwrap_or_default();
            return Err(format!("drive create folder failed: {body}"));
        }
        let created: DriveFileResp = create_resp.json().await.map_err(|e| e.to_string())?;
        Ok(created.id)
    }

    pub async fn upload_file(
        &self,
        cfg: &mut DriveConfig,
        local_path: &Path,
        file_name: &str,
        relative_folder_path: &str,
        existing_drive_id: Option<&str>,
    ) -> Result<String, String> {
        let token = self.get_valid_token(cfg).await?;
        let parent_id = self.ensure_nested_folder(cfg, relative_folder_path).await?;
        let bytes = tokio::fs::read(local_path)
            .await
            .map_err(|e| format!("read file for upload: {e}"))?;

        let meta_part = if existing_drive_id.is_some() {
            json!({ "name": file_name })
        } else {
            json!({ "name": file_name, "parents": [parent_id] })
        };

        let form = reqwest::multipart::Form::new()
            .part(
                "metadata",
                reqwest::multipart::Part::text(meta_part.to_string())
                    .mime_str("application/json")
                    .map_err(|e| e.to_string())?,
            )
            .part(
                "file",
                reqwest::multipart::Part::bytes(bytes)
                    .file_name(file_name.to_string())
                    .mime_str("application/octet-stream")
                    .map_err(|e| e.to_string())?,
            );

        let resp = if let Some(fid) = existing_drive_id {
            self.http
                .patch(format!("{DRIVE_UPLOAD_BASE}/files/{fid}?uploadType=multipart&fields=id"))
                .bearer_auth(&token)
                .multipart(form)
                .send()
                .await
        } else {
            self.http
                .post(format!("{DRIVE_UPLOAD_BASE}/files?uploadType=multipart&fields=id"))
                .bearer_auth(&token)
                .multipart(form)
                .send()
                .await
        }
        .map_err(|e| format!("drive upload error: {e}"))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("drive upload failed: {body}"));
        }
        let created: DriveFileResp = resp.json().await.map_err(|e| e.to_string())?;
        Ok(created.id)
    }

    pub async fn move_file(
        &self,
        cfg: &mut DriveConfig,
        drive_file_id: &str,
        new_relative_folder: &str,
    ) -> Result<(), String> {
        let token = self.get_valid_token(cfg).await?;
        let new_parent = self.ensure_nested_folder(cfg, new_relative_folder).await?;

        // Retrieve current parents
        let cur = self
            .http
            .get(format!("{DRIVE_API_BASE}/files/{drive_file_id}?fields=parents"))
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let cur_json: serde_json::Value = cur.json().await.unwrap_or_default();
        let remove_parents = cur_json["parents"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();

        let url = format!(
            "{DRIVE_API_BASE}/files/{drive_file_id}?addParents={new_parent}&removeParents={remove_parents}"
        );
        let resp = self
            .http
            .patch(&url)
            .bearer_auth(&token)
            .json(&json!({}))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("drive move failed: {body}"));
        }
        Ok(())
    }

    pub async fn rename_file(
        &self,
        cfg: &mut DriveConfig,
        drive_file_id: &str,
        new_name: &str,
    ) -> Result<(), String> {
        let token = self.get_valid_token(cfg).await?;
        let resp = self
            .http
            .patch(format!("{DRIVE_API_BASE}/files/{drive_file_id}"))
            .bearer_auth(&token)
            .json(&json!({ "name": new_name }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("drive rename failed: {body}"));
        }
        Ok(())
    }

    /// Real-time deletion sync: moves to Google Drive Trash (default safety net) or permanently deletes.
    pub async fn delete_file(
        &self,
        cfg: &mut DriveConfig,
        drive_file_id: &str,
    ) -> Result<(), String> {
        if !cfg.sync_deletions {
            return Ok(());
        }
        let token = self.get_valid_token(cfg).await?;
        let resp = if cfg.delete_mode == "permanent" {
            self.http
                .delete(format!("{DRIVE_API_BASE}/files/{drive_file_id}"))
                .bearer_auth(&token)
                .send()
                .await
        } else {
            self.http
                .patch(format!("{DRIVE_API_BASE}/files/{drive_file_id}"))
                .bearer_auth(&token)
                .json(&json!({ "trashed": true }))
                .send()
                .await
        }
        .map_err(|e| format!("drive delete error: {e}"))?;

        if !resp.status().is_success() && resp.status().as_u16() != 404 {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("drive delete failed: {body}"));
        }
        Ok(())
    }

    async fn get_valid_token(&self, cfg: &mut DriveConfig) -> Result<String, String> {
        if let Some(ref t) = cfg.access_token {
            if !t.is_empty() {
                return Ok(t.clone());
            }
        }
        self.refresh_access_token(cfg).await
    }
}
