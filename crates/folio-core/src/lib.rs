pub mod ai;
pub mod db;
pub mod dedup;
pub mod delete;
pub mod enrichment;
pub mod import;
pub mod models;
pub mod scanner;
pub mod video_meta;
pub mod video_tools;

fn pool() -> Result<rayon::ThreadPool, String> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(
            std::thread::available_parallelism()
                .map_or(4, usize::from)
                .clamp(4, 8),
        )
        .build()
        .map_err(|e| e.to_string())
}

pub mod clip;
pub mod clipper_server;
pub mod discover;
pub mod documents;
pub mod drive;
#[cfg(test)]
mod tests;
pub mod thumbnails;
pub mod upload;
pub mod watcher;
