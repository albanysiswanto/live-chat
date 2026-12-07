# The TikTok webcast protocol, as used by this app

> This is an **unofficial** protocol. TikTok does not document it and changes it
> without notice. Everything below was verified against the live service while
> building `0.1.0`; if the app stops working, start here.

## 1. Is the user live?

```
GET https://www.tiktok.com/api-live/user/room
    ?aid=1988&app_name=tiktok_web&device_platform=web_pc
    &app_language=en&browser_language=en-US&region=US
    &user_is_login=false&uniqueId=<username>&sourceType=54&staleTime=600000
```

* `data.user.status == 2` → live.
* `data.user.status == 4` → the account exists but is not broadcasting.
* `statusCode == 19881007` → no such user.
* `data.user.roomId` must be non-empty and not `"0"`.

## 2. Get an anonymous `ttwid`

The websocket requires a `ttwid` cookie. TikTok's own homepage no longer sets
it, so it is requested directly:

```
POST https://ttwid.bytedance.com/ttwid/union/register/
Content-Type: application/json

{"region":"cn","aid":1768,"needFid":false,"service":"www.ixigua.com",
 "migrate_info":{"ticket":"","source":"node"},"cbUrlProtocol":"https",
 "union":true}
```

Read the `set-cookie` header, take the value after `ttwid=` and before `;`.

## 3. Open the websocket

```
wss://webcast-ws.tiktok.com/webcast/im/ws_proxy/ws_reuse_supplement/?<params>
```

Required query parameters (URL-encoded):

| Parameter | Value |
|---|---|
| `version_code` | `180800` |
| `device_platform` | `web` |
| `cookie_enabled` | `true` |
| `screen_width` / `screen_height` | `1920` / `1080` |
| `browser_language` | `en-US` |
| `browser_platform` | `Linux x86_64` |
| `browser_name` | `Mozilla` |
| `browser_version` | `5.0 (X11)` |
| `browser_online` | `true` |
| `tz_name` | e.g. `Asia/Jakarta` |
| `app_name` | `tiktok_web` |
| `sup_ws_ds_opt` | `1` |
| `update_version_code` | `2.0.0` |
| `compress` | `gzip` |
| `webcast_language` | `en` |
| `ws_direct` | `1` |
| `aid` | `1988` |
| `live_id` | `12` |
| `app_language` | `en` |
| `client_enter` | `1` |
| `room_id` | from step 1 |
| `identity` | `audience` |
| `history_comment_count` | `6` |
| `last_rtt` | `150.0` |
| `heartbeat_duration` | `10000` |
| `resp_content_type` | `protobuf` |
| `did_rule` | `3` |

Handshake headers that matter:

```
Upgrade: websocket
Connection: Upgrade
Sec-WebSocket-Version: 13
Sec-WebSocket-Key: <16 random bytes, base64>   # must be set explicitly
User-Agent: <Chrome-like>
Referer: https://www.tiktok.com/
Origin: https://www.tiktok.com
Cookie: ttwid=<token>
```

`tokio-tungstenite` will reject the handshake with
`InvalidHeader("sec-websocket-key")` if the key is missing, so the request is
built by hand rather than with `connect_async(url)`.

## 4. Frames

Every websocket binary frame is a `WebcastPushFrame`:

| # | Field | Notes |
|---|---|---|
| 1 | `seq_id` | |
| 2 | `log_id` | echoed back in `ack` |
| 3 | `service` | |
| 4 | `method` | |
| 5 | `headers` | map |
| 6 | `payload_encoding` | `"pb"` |
| 7 | `payload_type` | `"msg"`, `"hb"`, `"ack"`, `"im_enter_room"` |
| 8 | `payload` | bytes |

Outgoing:

* `hb` — `Heartbeat { room_id }`, every 10 s.
* `im_enter_room` — `EnterRoom`, once after connecting.
* `ack` — `log_id` from the incoming frame, payload = `internal_ext` bytes.

Incoming `msg` payloads are gzip-compressed (magic `1f 8b`) and decode to a
`WebcastResponse`:

| # | Field |
|---|---|
| 1 | `messages` (repeated `ResponseMessage`) |
| 2 | `cursor` |
| 3 | `fetch_interval` |
| 4 | `now` |
| 5 | `internal_ext` |
| 6 | `fetch_type` |
| 7 | `route_params_map` |
| 8 | `heart_beat_duration` |
| 9 | `needs_ack` |
| 10 | `push_server` |
| 11 | `is_first` |
| 12 | `history_comment_cursor` |
| 13 | `history_no_more` |

`ResponseMessage`: `type`/`method` (1), `payload` (2), `msg_id` (3),
`msg_type` (4), `offset` (5), `is_history` (6).

## 5. Messages this app understands

| Method | Fields used |
|---|---|
| `WebcastChatMessage` | `common`(1), `user`(2), `comment`(3) |
| `WebcastGiftMessage` | `common`(1), `gift_id`(2), `repeat_count`(5), `user`(7), `repeat_end`(9), `group_id`(11), `gift_details`(15) |
| `WebcastLikeMessage` | `common`(1), `like_count`(2), `total_like_count`(3), `user`(5) |
| `WebcastRoomUserSeqMessage` | `viewer_count`(3), `total_user`(7) |

`GiftDetails`: `gift_name`(16), `diamond_count`(12), `gift_type`(11),
`combo`(10).

`User`: `id`(1), `nickname`(3), `avatar_thumb`(9), `unique_id`(38).

`Image`: `url_list`(1), `uri`(2).

### Quirks worth remembering

* **Viewer count** — real traffic sends `viewer_count = 0` and puts the actual
  number in `total_user`. The parser falls back to `total_user` when
  `viewer_count` is zero.
* **Gift streaks** — a gift is a combo when `gift_details.gift_type == 1` or
  `gift_details.combo` is set. The streak is over when it is not a combo, or
  when `repeat_end == 1`. Diamonds are `diamond_count × repeat` and are counted
  once, at the end of the streak.
* **Streak identity** — `group_id` when present, otherwise
  `"{msg_id}-{gift_id}"`.
* **Likes** — `total_like_count` is cumulative for the session; the app keeps
  the maximum it has seen so the counter never goes backwards.

## 6. Rate limiting

Reconnecting too eagerly gets the IP throttled. The adapter uses exponential
backoff with jitter, starting at 1 s and capped at 60 s, and treats "not live"
as a normal state rather than an error so it does not spin.

## 7. Testing the parser

`crates/tiktok/src/parse.rs` contains hex fixtures for every message type,
including two `WebcastRoomUserSeqMessage` payloads captured from a real stream
(anonymised). `crates/tiktok/tests/live.rs` holds the `#[ignore]`d network
tests.
