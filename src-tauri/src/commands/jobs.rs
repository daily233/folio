use super::*;
use crate::models::Asset;
use folio_core::import::ImportProgress;
use std::sync::OnceLock;
use tokio::sync::{mpsc, oneshot};

pub(super) enum DriveJob {
    Full(oneshot::Sender<Result<(), String>>),
    Index(std::collections::HashSet<String>),
    Relocate(Vec<String>),
    Delete(Vec<String>),
}

enum Envelope<T> {
    Run(T),
    Barrier(oneshot::Sender<()>),
}
pub(super) struct Queue<T>(OnceLock<mpsc::UnboundedSender<Envelope<T>>>);
impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self(OnceLock::new())
    }
}
impl<T: Send + 'static> Queue<T> {
    pub(super) fn push<F: std::future::Future<Output = ()> + Send + 'static>(
        &self,
        job: T,
        run: fn(T) -> F,
    ) -> Result<(), String> {
        self.0
            .get_or_init(|| {
                let (tx, mut rx) = mpsc::unbounded_channel::<Envelope<T>>();
                tauri::async_runtime::spawn(async move {
                    while let Some(item) = rx.recv().await {
                        match item {
                            Envelope::Run(job) => run(job).await,
                            Envelope::Barrier(done) => {
                                let _ = done.send(());
                            }
                        }
                    }
                });
                tx
            })
            .send(Envelope::Run(job))
            .map_err(|_| "后台任务已停止".to_string())
    }
    // Vault switches and account changes must not redirect outstanding jobs.
    pub(super) async fn drain(&self) -> Result<(), String> {
        if let Some(tx) = self.0.get() {
            let (end, wait) = oneshot::channel();
            tx.send(Envelope::Barrier(end))
                .map_err(|_| "后台任务已停止")?;
            wait.await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

pub(super) fn progress(app: &AppHandle, phase: &'static str, done: usize, total: usize) {
    let _ = app.emit(
        "folio://job-progress",
        ImportProgress {
            phase,
            done,
            total,
            current_name: String::new(),
        },
    );
}
pub(super) fn schedule(app: &AppHandle, root: PathBuf, items: Vec<Asset>) -> Result<(), String> {
    if !items.is_empty() {
        app.state::<AppState>()
            .metadata
            .push((app.clone(), (root, items)), |(app, job)| {
                metadata(app, job)
            })?;
    }
    Ok(())
}
async fn metadata(app: AppHandle, (root, mut items): (PathBuf, Vec<Asset>)) {
    let handle = app.clone();
    let result = tokio::task::spawn_blocking(move || {
        let db = VaultDb::open(&root.join(".folio/folio.db"))?;
        folio_core::enrichment::enrich(&db, &mut items, |p| {
            if p.done > 0 {
                let _ = handle.emit("folio://enrichment-updated", ());
            }
            let _ = handle.emit("folio://job-progress", p);
        })
    })
    .await;
    if !matches!(result, Ok(Ok(()))) {
        progress(&app, "enrichment", 0, 0);
        eprintln!("metadata: {result:?}");
    }
}

pub(super) fn enqueue(app: &AppHandle, job: DriveJob) -> Result<(), String> {
    app.state::<AppState>()
        .drive
        .push((app.clone(), job), |(app, job)| drive(app, job))
}
async fn drive(app: AppHandle, job: DriveJob) {
    let state = app.state::<AppState>();
    let result = match job {
        DriveJob::Full(done) => {
            let result = sync_items(&state, None).await;
            let _ = done.send(result.clone());
            result
        }
        DriveJob::Index(paths) => sync_items(&state, Some(paths)).await,
        job => apply(&state, job).await,
    };
    if let Err(err) = result {
        let _ = state.read(|rt| rt.db.append_sync_log("drive", &err, "error"));
    }
    let _ = app.emit("folio://sync-updated", ());
}
async fn apply(state: &AppState, job: DriveJob) -> Result<(), String> {
    let mut cfg = state.read(|rt| rt.db.get_drive_config())?;
    if !cfg.enabled {
        return Ok(());
    }
    let client = DriveClient::new(state)?;
    let mut errors = vec![];
    match job {
        DriveJob::Delete(ids) if cfg.sync_deletions => {
            for id in ids {
                if let Err(e) = client.delete_file(&mut cfg, &id).await {
                    errors.push(e)
                }
            }
        }
        DriveJob::Relocate(ids) => {
            for id in ids {
                let Some(asset) = state.read(|rt| rt.db.get_asset(&id))? else {
                    continue;
                };
                let folder = Path::new(&asset.relative_path)
                    .parent()
                    .map(normalize_rel_path)
                    .unwrap_or_default();
                let result = async {
                    if let Some(did) = asset.drive_file_id {
                        client.move_file(&mut cfg, &did, &folder).await?;
                        client.rename_file(&mut cfg, &did, &asset.name).await?;
                        Ok::<_, String>(did)
                    } else {
                        client
                            .upload_file(
                                &mut cfg,
                                Path::new(&asset.abs_path),
                                &asset.name,
                                &folder,
                                None,
                            )
                            .await
                    }
                }
                .await;
                match result {
                    Ok(did) => finish_upload(state, &client, &mut cfg, &id, &did).await?,
                    Err(e) => {
                        state.read(|rt| rt.db.set_asset_drive_state(&id, None, "error"))?;
                        errors.push(e);
                    }
                }
            }
        }
        _ => return Ok(()),
    }
    state.read(|rt| rt.db.save_drive_config(&cfg))?;
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    state.read(|rt| rt.db.append_sync_log("drive", "云端同步完成", "ok"))?;
    Ok(())
}

pub(super) async fn finish_upload(
    state: &AppState,
    client: &DriveClient<'_>,
    cfg: &mut DriveConfig,
    id: &str,
    did: &str,
) -> Result<(), String> {
    let present = state.read(|rt| {
        rt.db.batch(|| {
            if rt.db.get_asset(id)?.is_none() {
                return Ok(false);
            }
            rt.db.set_asset_drive_state(id, Some(did), "synced")?;
            Ok(true)
        })
    })?;
    if !present && cfg.sync_deletions {
        client.delete_file(cfg, did).await?;
    }
    Ok(())
}

#[tokio::test]
async fn queue_is_serial_and_drain_waits_for_completion() {
    use std::sync::Arc;
    let queue = Queue::default();
    let log = Arc::new(Mutex::new(vec![]));
    for n in 0..16 {
        queue
            .push((n, log.clone()), |(n, log)| async move {
                if n == 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                }
                log.lock().unwrap().push(n);
            })
            .unwrap();
    }
    queue.drain().await.unwrap();
    assert_eq!(*log.lock().unwrap(), (0..16).collect::<Vec<_>>());
}
