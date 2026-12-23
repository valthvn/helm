use std::path::PathBuf;

use zeron_rpc::{RpcError, RpcReply};

use super::EngineRpc;
use crate::device_stats::{self, Places};

impl EngineRpc {
    pub(super) async fn device_stats(&self) -> Result<RpcReply, RpcError> {
        RpcReply::value(&device_stats::current(self.places()).await)
    }

    fn places(&self) -> Places {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .filter(|h| !h.is_empty())
            .map(PathBuf::from);
        Places {
            data_dir: Some(self.uploads.dir().to_path_buf()),
            home,
            build: self.engine_info.build.clone(),
        }
    }
}
