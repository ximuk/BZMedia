//! 业务服务层：将鉴权、媒体检索、任务与统计从 HTTP 适配层分离。

pub mod access;
pub mod catalog;
pub mod library;
pub mod playback;
pub mod scheduler;
pub mod system;
pub mod transcode;
pub mod watcher;
