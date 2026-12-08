//! Protobuf definitions for the TikTok webcast protocol.
//!
//! Only the subset of the protocol the reader needs is modelled. Field numbers
//! were verified against live traffic; unknown fields are ignored by `prost`,
//! which keeps the adapter working when TikTok adds new data.

use std::collections::BTreeMap;

/// Envelope for every frame exchanged over the webcast websocket.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct WebcastPushFrame {
    /// Sequence number.
    #[prost(int64, tag = "1")]
    pub seq_id: i64,
    /// Log id, echoed back in `ack` frames.
    #[prost(int64, tag = "2")]
    pub log_id: i64,
    /// Service id.
    #[prost(int64, tag = "3")]
    pub service: i64,
    /// Method id.
    #[prost(int64, tag = "4")]
    pub method: i64,
    /// Frame headers.
    #[prost(btree_map = "string, string", tag = "5")]
    pub headers: BTreeMap<String, String>,
    /// Encoding of the payload (`pb` for protobuf).
    #[prost(string, tag = "6")]
    pub payload_encoding: String,
    /// Payload kind: `msg`, `hb`, `ack`, `im_enter_room`, ...
    #[prost(string, tag = "7")]
    pub payload_type: String,
    /// Raw payload bytes.
    #[prost(bytes = "vec", tag = "8")]
    pub payload: Vec<u8>,
}

/// Batch of messages returned for a `msg` frame.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct WebcastResponse {
    /// Individual messages.
    #[prost(message, repeated, tag = "1")]
    pub messages: Vec<ResponseMessage>,
    /// Cursor for history paging.
    #[prost(string, tag = "2")]
    pub cursor: String,
    /// Server suggested fetch interval.
    #[prost(int64, tag = "3")]
    pub fetch_interval: i64,
    /// Server time.
    #[prost(int64, tag = "4")]
    pub now: i64,
    /// Opaque ack payload.
    #[prost(string, tag = "5")]
    pub internal_ext: String,
    /// Fetch type.
    #[prost(int32, tag = "6")]
    pub fetch_type: i32,
    /// Websocket parameters the server wants the client to use.
    #[prost(btree_map = "string, string", tag = "7")]
    pub ws_params: BTreeMap<String, String>,
    /// Heartbeat interval in milliseconds.
    #[prost(int32, tag = "8")]
    pub heart_beat_duration: i32,
    /// Whether the client must send an `ack` frame.
    #[prost(bool, tag = "9")]
    pub needs_ack: bool,
    /// Push server identifier.
    #[prost(string, tag = "10")]
    pub push_server: String,
    /// `true` for the first batch of a connection.
    #[prost(bool, tag = "11")]
    pub is_first: bool,
    /// Cursor for the comment history.
    #[prost(string, tag = "12")]
    pub history_comment_cursor: String,
    /// `true` when no more history is available.
    #[prost(bool, tag = "13")]
    pub history_no_more: bool,
}

/// One decoded message inside a [`WebcastResponse`].
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct ResponseMessage {
    /// Message type, e.g. `WebcastChatMessage`.
    #[prost(string, tag = "1")]
    pub method: String,
    /// Protobuf encoded body.
    #[prost(bytes = "vec", tag = "2")]
    pub payload: Vec<u8>,
    /// Message id.
    #[prost(int64, tag = "3")]
    pub msg_id: i64,
    /// Numeric message type.
    #[prost(int32, tag = "4")]
    pub msg_type: i32,
    /// Offset used for history paging.
    #[prost(int64, tag = "5")]
    pub offset: i64,
    /// `true` when the message comes from the history backlog.
    #[prost(bool, tag = "6")]
    pub is_history: bool,
}

/// A picture with several CDN URLs.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct Image {
    /// Candidate URLs, best first.
    #[prost(string, repeated, tag = "1")]
    pub url_list: Vec<String>,
    /// CDN uri.
    #[prost(string, tag = "2")]
    pub uri: String,
    /// Height in pixels.
    #[prost(int32, tag = "3")]
    pub height: i32,
    /// Width in pixels.
    #[prost(int32, tag = "4")]
    pub width: i32,
}

/// Author of a message.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct User {
    /// Numeric user id.
    #[prost(int64, tag = "1")]
    pub id: i64,
    /// Display name.
    #[prost(string, tag = "3")]
    pub nickname: String,
    /// Small avatar.
    #[prost(message, optional, tag = "9")]
    pub avatar_thumb: Option<Image>,
    /// Medium avatar.
    #[prost(message, optional, tag = "10")]
    pub avatar_medium: Option<Image>,
    /// Large avatar.
    #[prost(message, optional, tag = "11")]
    pub avatar_large: Option<Image>,
    /// Handle without the leading `@`.
    #[prost(string, tag = "38")]
    pub unique_id: String,
}

/// Fields shared by every message.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct Common {
    /// Message type.
    #[prost(string, tag = "1")]
    pub method: String,
    /// Message id.
    #[prost(int64, tag = "2")]
    pub msg_id: i64,
    /// Room id.
    #[prost(int64, tag = "3")]
    pub room_id: i64,
    /// Creation timestamp in seconds.
    #[prost(int64, tag = "4")]
    pub create_time: i64,
}

/// A chat line.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct ChatMessage {
    /// Shared fields.
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    /// Author.
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    /// Message body.
    #[prost(string, tag = "3")]
    pub comment: String,
}

/// Metadata of a gift.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct GiftDetails {
    /// Gift picture.
    #[prost(message, optional, tag = "1")]
    pub gift_image: Option<Image>,
    /// Description shown in the gift panel.
    #[prost(string, tag = "2")]
    pub describe: String,
    /// Gift id.
    #[prost(int64, tag = "5")]
    pub id: i64,
    /// `true` when the gift can be sent as a combo.
    #[prost(bool, tag = "10")]
    pub combo: bool,
    /// Gift type; `1` marks a combo gift.
    #[prost(int32, tag = "11")]
    pub gift_type: i32,
    /// Diamonds a single copy costs.
    #[prost(int32, tag = "12")]
    pub diamond_count: i32,
    /// Display name.
    #[prost(string, tag = "16")]
    pub gift_name: String,
}

/// A gift, possibly an update of an ongoing streak.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct GiftMessage {
    /// Shared fields.
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    /// Gift id.
    #[prost(int32, tag = "2")]
    pub gift_id: i32,
    /// Number of copies sent in this streak.
    #[prost(int32, tag = "5")]
    pub repeat_count: i32,
    /// Combo counter.
    #[prost(int32, tag = "6")]
    pub combo_count: i32,
    /// Sender.
    #[prost(message, optional, tag = "7")]
    pub user: Option<User>,
    /// `1` when the streak is over.
    #[prost(int32, tag = "9")]
    pub repeat_end: i32,
    /// Identifier shared by every update of one streak.
    #[prost(uint64, tag = "11")]
    pub group_id: u64,
    /// Gift metadata.
    #[prost(message, optional, tag = "15")]
    pub gift_details: Option<GiftDetails>,
}

/// A like event.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct LikeMessage {
    /// Shared fields.
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    /// Likes added by this event.
    #[prost(int32, tag = "2")]
    pub like_count: i32,
    /// Total likes of the room.
    #[prost(int64, tag = "3")]
    pub total_like_count: i64,
    /// Who liked.
    #[prost(message, optional, tag = "5")]
    pub user: Option<User>,
}

/// A viewer entering the room.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct MemberMessage {
    /// Shared fields.
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    /// The viewer that entered.
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    /// Viewers in the room after the join.
    #[prost(int64, tag = "3")]
    pub member_count: i64,
    /// `1` for a normal join, `2` for a subscribe, ...
    #[prost(int32, tag = "10")]
    pub action_id: i32,
    /// Human readable description of the action.
    #[prost(string, tag = "11")]
    pub action_description: String,
}

/// A share or follow event.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct SocialMessage {
    /// Shared fields.
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    /// The viewer that shared or followed.
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    /// Share channel.
    #[prost(int64, tag = "3")]
    pub share_type: i64,
    /// Action code; `3` marks a share, `1` a follow.
    #[prost(int64, tag = "4")]
    pub action: i64,
    /// Number of follows accumulated by the room.
    #[prost(int64, tag = "6")]
    pub follow_count: i64,
}

/// Periodic viewer statistics.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct RoomUserSeqMessage {
    /// Shared fields.
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    /// Viewers currently watching.
    #[prost(int64, tag = "3")]
    pub viewer_count: i64,
    /// Room popularity score.
    #[prost(int64, tag = "6")]
    pub popularity: i64,
    /// Cumulative number of unique viewers.
    #[prost(int64, tag = "7")]
    pub total_user: i64,
}

/// Heartbeat payload.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct Heartbeat {
    /// Room id.
    #[prost(uint64, tag = "1")]
    pub room_id: u64,
}

/// Payload of the `im_enter_room` frame.
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct EnterRoom {
    /// Room id.
    #[prost(int64, tag = "1")]
    pub room_id: i64,
    /// Room tag.
    #[prost(string, tag = "2")]
    pub room_tag: String,
    /// Region of the stream.
    #[prost(string, tag = "3")]
    pub live_region: String,
    /// Live id.
    #[prost(int64, tag = "4")]
    pub live_id: i64,
    /// Client identity, `audience` for a reader.
    #[prost(string, tag = "5")]
    pub identity: String,
    /// History cursor.
    #[prost(string, tag = "6")]
    pub cursor: String,
    /// Account type.
    #[prost(int64, tag = "7")]
    pub account_type: i64,
    /// Unique id of the entering user.
    #[prost(int64, tag = "8")]
    pub enter_unique_id: i64,
    /// Welcome message filter.
    #[prost(string, tag = "9")]
    pub filter_welcome_msg: String,
    /// Keep the anchor message.
    #[prost(bool, tag = "10")]
    pub is_anchor_continue_keep_msg: bool,
}
