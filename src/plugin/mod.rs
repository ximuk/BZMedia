//! 进程外插件系统：manifest 校验、目录发现、安装卸载、JSON 行 RPC 与内置通知器。

pub mod builtin;
pub mod host;
pub mod manifest;
pub mod rpc;
pub mod state;
pub mod store;
