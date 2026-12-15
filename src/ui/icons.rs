//! Material Symbols Rounded 图标常量。
//!
//! 字体已内置在可执行文件中；每个常量对应字体的私有使用区码点，
//! 以普通文本方式渲染，无需运行时下载或依赖系统图标字体。

#![allow(dead_code)]

macro_rules! icon {
    ($name:ident, $code:expr) => {
        pub const $name: &str = $code;
    };
}

icon!(DASHBOARD, "\u{e871}");
icon!(LAN, "\u{eb2f}");
icon!(MONITOR_HEART, "\u{eaa2}");
icon!(SETTINGS_ETHERNET, "\u{e8be}");
icon!(DNS, "\u{e875}");
icon!(NETWORK_CHECK, "\u{e640}");
icon!(SETTINGS, "\u{e8b8}");
icon!(PUBLIC, "\u{e80b}");
icon!(ROUTE, "\u{eacd}");
icon!(REFRESH, "\u{e5d5}");
icon!(SEARCH, "\u{ef7a}");
icon!(ADMIN, "\u{ef3d}");
icon!(DARK_MODE, "\u{e51c}");
icon!(LIGHT_MODE, "\u{e518}");
icon!(DOWNLOAD, "\u{f090}");
icon!(UPLOAD, "\u{f09b}");
icon!(ARROW_DOWN, "\u{e5db}");
icon!(ARROW_UP, "\u{e5d8}");
icon!(WIFI, "\u{e63e}");
icon!(CABLE, "\u{efe6}");
icon!(ROUTER, "\u{e328}");
icon!(SYNC, "\u{e627}");
icon!(POWER, "\u{f8c7}");
icon!(BLOCK, "\u{f08c}");
icon!(CHECK_CIRCLE, "\u{f0be}");
icon!(ERROR, "\u{f8b6}");
icon!(WARNING, "\u{f083}");
icon!(INFO, "\u{e88e}");
icon!(CLOSE, "\u{e5cd}");
icon!(CHECK, "\u{e668}");
icon!(COPY, "\u{e14d}");
icon!(PLAY, "\u{e037}");
icon!(STOP, "\u{e047}");
icon!(DELETE_SWEEP, "\u{e16c}");
icon!(CLEANING, "\u{f0ff}");
icon!(LOCK, "\u{e899}");
icon!(LOCK_OPEN, "\u{e898}");
icon!(OPEN_IN_NEW, "\u{e89e}");
icon!(CHEVRON_RIGHT, "\u{e5cc}");
icon!(EXPAND_MORE, "\u{e5cf}");
icon!(FILTER, "\u{e152}");
icon!(SORT, "\u{e164}");
icon!(BOLT, "\u{ea0b}");
icon!(SCHEDULE, "\u{efd6}");
icon!(RADAR, "\u{f04e}");
icon!(TUNE, "\u{e429}");
icon!(CYCLONE, "\u{ebd5}");
icon!(HUB, "\u{e9f4}");
icon!(MAP, "\u{e55b}");
icon!(MY_LOCATION, "\u{e55c}");
icon!(TIMER, "\u{e425}");
icon!(RESTART, "\u{f053}");
icon!(UNFOLD_MORE, "\u{e5d7}");
icon!(DEVICES, "\u{e326}");
icon!(DATA_USAGE, "\u{eff2}");
icon!(INSIGHTS, "\u{f092}");
icon!(QUERY_STATS, "\u{e4fc}");
icon!(HISTORY, "\u{e8b3}");
icon!(SCIENCE, "\u{ea4b}");
icon!(TERMINAL, "\u{eb8e}");
icon!(ARROW_FORWARD, "\u{e5c8}");
icon!(MORE_VERT, "\u{e5d4}");
icon!(ADD_CIRCLE, "\u{e990}");
icon!(REMOVE_CIRCLE, "\u{f08f}");
icon!(CANCEL, "\u{e888}");
icon!(STAR, "\u{f09a}");
icon!(SYNC_ALT, "\u{ea18}");
icon!(VPN_KEY, "\u{e0da}");
icon!(LINK, "\u{e250}");
icon!(OFFLINE_BOLT, "\u{e932}");
icon!(CELL_TOWER, "\u{ebba}");
icon!(WAVES, "\u{e176}");
icon!(SHOW_CHART, "\u{e6e1}");
icon!(LEADERBOARD, "\u{f20c}");
icon!(SOUTH, "\u{f1e3}");
icon!(NOTIFICATIONS, "\u{e7f5}");
icon!(ACCOUNT_CIRCLE, "\u{f20b}");

/// 应用 Logo 使用的图标。
pub const LOGO: &str = CYCLONE;
