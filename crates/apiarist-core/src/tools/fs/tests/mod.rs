//! fs 工具测试子模块。

use crate::permission::{Approval, Broker, Decision};
use crate::state::WriteIntentClaim;
use crate::tools::auth::Authz;
use crate::tools::{execute, Sandbox, ToolEnv};
use serde_json::{json, Value};
use tokio::sync::{mpsc, watch};

mod archive;
mod common;
mod edit_tool;
mod edit_tool_write;
mod gate;
mod read_image;
mod read_text;
mod write;
mod write_scope;
