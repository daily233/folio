use reqwest::{Client, RequestBuilder, Response, Url};
use serde_json::{json, Value};

pub trait Transport: Send {
    fn send(
        &mut self,
        request: RequestBuilder,
    ) -> impl std::future::Future<Output = Result<Response, String>> + Send;
}
pub trait Uploader: Send {
    fn upload(
        &mut self,
        bytes: &[u8],
        name: &str,
        folder: &str,
    ) -> impl std::future::Future<Output = Result<String, String>> + Send;
}

/// Transport supplies authorization and may replay a request once on 401.
pub async fn upload_bytes(
    http: &Client,
    endpoint: &str,
    bytes: &[u8],
    name: &str,
    parent: &str,
    transport: &mut impl Transport,
) -> Result<String, String> {
    let meta = json!({"name":name,"parents":[parent]});
    let total = bytes.len();
    let mime = "application/octet-stream";
    let response = if total <= 5 * 1024 * 1024 {
        let b = uuid::Uuid::new_v4().simple().to_string();
        let mut data=format!("--{b}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{b}\r\nContent-Type: {mime}\r\n\r\n").into_bytes();
        data.extend(bytes);
        data.extend(format!("\r\n--{b}--\r\n").as_bytes());
        transport
            .send(
                http.post(endpoint)
                    .query(&[("uploadType", "multipart"), ("fields", "id")])
                    .header("Content-Type", format!("multipart/related; boundary={b}"))
                    .body(data),
            )
            .await?
    } else {
        let init = transport
            .send(
                http.post(endpoint)
                    .query(&[("uploadType", "resumable"), ("fields", "id")])
                    .header("X-Upload-Content-Length", total)
                    .header("X-Upload-Content-Type", mime)
                    .json(&meta),
            )
            .await?;
        if !init.status().is_success() {
            return Err(format!("创建会话失败 {}", init.status()));
        }
        let url = init
            .headers()
            .get("location")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| Url::parse(s).ok())
            .filter(|u| u.origin() == init.url().origin())
            .ok_or("上传会话地址无效")?;
        let mut offset = 0;
        loop {
            let end = total.min(offset + 4 * 1024 * 1024);
            let part = transport
                .send(
                    http.put(url.clone())
                        .header("Content-Type", mime)
                        .header(
                            "Content-Range",
                            format!("bytes {offset}-{}/{total}", end - 1),
                        )
                        .body(bytes[offset..end].to_vec()),
                )
                .await?;
            if part.status() != 308 {
                if end != total {
                    return Err(format!("上传提前结束 {}", part.status()));
                }
                break part;
            }
            offset = part
                .headers()
                .get("range")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("bytes=0-"))
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|n| n.checked_add(1))
                .filter(|n| *n > offset && *n <= end && *n < total)
                .ok_or("分片确认无效")?;
        }
    };
    if !response.status().is_success() {
        return Err(format!("上传失败 {}", response.status()));
    }
    response.json::<Value>().await.map_err(|_| "上传响应无效")?["id"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(String::from)
        .ok_or("缺少云盘文件 ID".into())
}
