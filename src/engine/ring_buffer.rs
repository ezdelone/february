use std::collections::VecDeque;
use std::sync::Mutex;

/// One chunk of already-encoded video data (bytes straight from the
/// hardware encoder's output, e.g. an MPEG-TS segment from the FFmpeg
/// capture process). We buffer *compressed* bytes, never raw frames —
/// that's what keeps RAM usage low relative to naive implementations
/// that hold decoded frames in memory.
#[derive(Clone)]
pub struct EncodedChunk {
    pub pts_ms: u64,
    pub data: Vec<u8>,
    /// True if `data` starts at a keyframe/segment boundary and is
    /// therefore a safe point to start an export from.
    pub is_boundary: bool,
}

pub struct RingBuffer {
    inner: Mutex<VecDeque<EncodedChunk>>,
    max_duration_ms: u64,
}

impl RingBuffer {
    pub fn new(max_duration_ms: u64) -> Self {
        Self {
            inner: Mutex::new(VecDeque::new()),
            max_duration_ms,
        }
    }

    pub fn push(&self, chunk: EncodedChunk) {
        let mut buf = self.inner.lock().unwrap();
        buf.push_back(chunk);

        while let (Some(front), Some(back)) = (buf.front(), buf.back()) {
            if back.pts_ms.saturating_sub(front.pts_ms) > self.max_duration_ms {
                buf.pop_front();
            } else {
                break;
            }
        }
    }

    /// Returns chunks covering roughly the last `seconds`, starting at
    /// the nearest boundary at or before the cutoff so the exported
    /// file is independently decodable.
    pub fn snapshot_last(&self, seconds: u32) -> Vec<EncodedChunk> {
        let buf = self.inner.lock().unwrap();
        let Some(last) = buf.back() else {
            return Vec::new();
        };
        let cutoff = last.pts_ms.saturating_sub(seconds as u64 * 1000);

        let start_idx = buf
            .iter()
            .rposition(|c| c.pts_ms <= cutoff && c.is_boundary)
            .unwrap_or(0);

        buf.iter().skip(start_idx).cloned().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.lock().unwrap().is_empty()
    }
}
