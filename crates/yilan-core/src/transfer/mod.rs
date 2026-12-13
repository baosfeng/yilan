//! 局域网互传纯逻辑层（M7）：协议、报文、命名、续传、放行、限速、状态机、子网、扫码、历史、设置。
//!
//! 红线：零 IO、零平台 API（不引入异步运行时 / HTTP 客户端 / 桌面壳依赖 / 平台条件编译）。
//! 协议字段与错误码冻结在 `docs/15-M7契约.md` §2，本层只做编解码与口径判定。

pub mod hex;
pub mod history;
pub mod limits;
pub mod liveness;
pub mod message;
pub mod model;
pub mod naming;
pub mod offset;
pub mod pairing;
pub mod policy;
pub mod protocol;
pub mod scan;
pub mod settings;
pub mod state;
pub mod subnet;

pub use history::{
    is_recordable, prune, recent, TransferRecord, HISTORY_LIMIT, HISTORY_RETENTION_DAYS,
};
pub use limits::{
    admit, admit_scan, admit_upload, RejectReason, MAX_FILE_BYTES, MAX_SESSION_FILES,
    SCAN_MAX_FILE_BYTES,
};
pub use liveness::{evaluate as evaluate_liveness, Liveness, OFFLINE_AFTER_MS, REMOVED_AFTER_MS};
pub use message::{
    decode as decode_discovery, reply_allowed, Cap, DiscoveryKind, DiscoveryMessage, MessageError,
};
pub use model::{RemoteDevice, TransferFile, TransferSession};
pub use naming::{sanitize, truncate_name, unique_name, MAX_NAME_BYTES, UNNAMED};
pub use offset::{finish_check, resumable_offset, retry_offset, validate_offset, OffsetError};
pub use pairing::{
    is_valid_pin, pairing_key_hex, parse_pairing_key, pin_from_seed, PairingKeyError, PinLimiter,
    PinVerdict, PAIRING_KEY_BYTES, PAIRING_KEY_HEX_LEN,
};
pub use policy::{
    decide as decide_acceptance, normalize_window_minutes, window_open, window_remaining_secs,
    within_threshold, AcceptReason, Acceptance, AUTO_WINDOW_MINUTES, DEFAULT_AUTO_WINDOW_MINUTES,
    DEFAULT_SIZE_THRESHOLD_MB,
};
pub use protocol::{
    parse_query, parse_request_line, percent_decode, Envelope, ErrorCode, InfoReply, Method,
    OfferFile, OfferReply, OfferRequest, OfferState, ProtocolError, RequestLine, Route, ScanQuery,
    ScanUploadQuery, UploadQuery, CHUNK_BYTES, CONFIRM_TIMEOUT_MS, DISCOVERY_PORT, HTTP_PORT_END,
    HTTP_PORT_START,
};
pub use scan::{
    admit_scan_request, is_valid_scan_token, scan_name, ScanToken, SCAN_TOKEN_HEX_LEN, SCAN_TTL_MS,
};
pub use settings::{
    validate_receive_dir, AutoAccept, SettingsError, TransferSettings, DEFAULT_HISTORY_LIMIT,
};
pub use state::{transition, Direction, TransferEvent, TransferState, TransitionError};
pub use subnet::{batches, candidates, candidates_from_str, parse_local, SCAN_BATCH_SIZE};
