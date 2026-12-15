//! 实时流量监控服务：后台线程按固定间隔采样接口计数器，计算速率并维护滚动历史。
//!
//! 设计要点：
//! - 采样在独立线程中进行，UI 线程仅短暂加锁读取快照，不会被系统调用阻塞；
//! - 采样间隔与图表窗口使用原子变量热更新，无需重启线程；
//! - 采样线程持有 `egui::Context` 克隆，每次更新后主动请求重绘。

use crate::domain::{LiveInterface, RatePoint};
use crate::platform::traffic::{self, RawTrafficRow};
use chrono::{DateTime, Local};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tracing::{info, warn};

/// 共享的流量状态（由监控线程写入，UI 线程读取）。
#[derive(Debug)]
pub struct TrafficStore {
    /// 当前快照中的接口（含速率、累计字节与各自的历史序列）。
    pub interfaces: Vec<LiveInterface>,
    /// 所有已启用接口的聚合速率历史。
    pub aggregate: VecDeque<RatePoint>,
    pub down_bps: f64,
    pub up_bps: f64,
    pub updated_at: Option<DateTime<Local>>,
    /// 历史序列容量（采样点数量）。
    pub window: usize,
    pub error: Option<String>,
    pub samples_taken: u64,
    /// 聚合序列是否仅由物理网卡构成（存在已启用的物理网卡时为 true）。
    pub aggregate_uses_physical: bool,
}

impl TrafficStore {
    pub fn new(window: usize) -> Self {
        Self {
            interfaces: Vec::new(),
            aggregate: VecDeque::new(),
            down_bps: 0.0,
            up_bps: 0.0,
            updated_at: None,
            window: window.max(20),
            error: None,
            samples_taken: 0,
            aggregate_uses_physical: true,
        }
    }

    /// 读取指定接口（`None` 表示聚合）的速率历史；接口不存在时回退到聚合序列。
    pub fn series(&self, if_index: Option<u32>) -> Vec<RatePoint> {
        match if_index {
            None => self.aggregate.iter().copied().collect(),
            Some(idx) => self
                .interfaces
                .iter()
                .find(|i| i.if_index == idx)
                .map(|i| i.samples.iter().copied().collect())
                .unwrap_or_else(|| self.aggregate.iter().copied().collect()),
        }
    }

    /// 某个接口的当前速率；不存在时返回 `(0, 0)`。
    pub fn rates_for(&self, if_index: u32) -> RatePoint {
        self.interfaces
            .iter()
            .find(|i| i.if_index == if_index)
            .map(|i| RatePoint {
                down_bps: i.down_bps,
                up_bps: i.up_bps,
            })
            .unwrap_or_default()
    }

    /// 全部接口累计收发字节之和。
    pub fn totals(&self) -> (u64, u64) {
        self.interfaces.iter().fold((0u64, 0u64), |(rx, tx), i| {
            (rx.saturating_add(i.rx_total), tx.saturating_add(i.tx_total))
        })
    }

    pub fn series_peak(&self, if_index: Option<u32>) -> (f64, f64) {
        let series = self.series(if_index);
        let down = series.iter().map(|p| p.down_bps).fold(0.0, f64::max);
        let up = series.iter().map(|p| p.up_bps).fold(0.0, f64::max);
        (down, up)
    }

    fn apply(&mut self, rows: Vec<RawTrafficRow>, rates: &HashMap<u32, RatePoint>, window: usize) {
        let cap = window.max(20);
        self.window = cap;

        let mut live = Vec::with_capacity(rows.len());
        let mut aggregate = RatePoint::default();
        // 存在已启用的物理网卡时只聚合物理网卡，避免把 VPN 隧道 / 虚拟网卡的流量重复累加
        let physical_only = rows.iter().any(|r| r.oper_up && r.is_hardware);

        for row in rows {
            let mut rate = rates.get(&row.if_index).copied().unwrap_or_default();
            if !row.oper_up {
                rate = RatePoint::default();
            }
            if row.oper_up && (!physical_only || row.is_hardware) {
                aggregate.down_bps += rate.down_bps;
                aggregate.up_bps += rate.up_bps;
            }

            let mut samples = self
                .interfaces
                .iter()
                .find(|i| i.if_index == row.if_index)
                .map(|i| i.samples.clone())
                .unwrap_or_default();
            push_history(&mut samples, rate, cap);

            live.push(LiveInterface {
                if_index: row.if_index,
                name: row.alias,
                description: row.description,
                kind: row.kind,
                oper_up: row.oper_up,
                down_bps: rate.down_bps,
                up_bps: rate.up_bps,
                rx_total: row.rx_bytes,
                tx_total: row.tx_bytes,
                link_speed_bps: row.link_speed_bps,
                is_hardware: row.is_hardware,
                samples,
            });
        }

        // 展示顺序：已启用的物理网卡优先，其次其他已启用接口，最后按名称稳定排序
        live.sort_by(|a, b| {
            let rank = |i: &LiveInterface| -> u8 {
                match (i.oper_up, i.is_hardware) {
                    (true, true) => 0,
                    (true, false) => 1,
                    (false, _) => 2,
                }
            };
            rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
        });

        push_history(&mut self.aggregate, aggregate, cap);
        self.down_bps = aggregate.down_bps;
        self.up_bps = aggregate.up_bps;
        self.interfaces = live;
        self.aggregate_uses_physical = physical_only;
        self.updated_at = Some(Local::now());
        self.error = None;
        self.samples_taken = self.samples_taken.saturating_add(1);
    }
}

fn push_history(history: &mut VecDeque<RatePoint>, point: RatePoint, cap: usize) {
    if history.len() >= cap {
        let overflow = history.len() + 1 - cap;
        for _ in 0..overflow {
            history.pop_front();
        }
    }
    history.push_back(point);
}

fn lock_store(store: &Mutex<TrafficStore>) -> MutexGuard<'_, TrafficStore> {
    // 即使采样线程 panic 导致锁中毒，也继续使用内部数据，避免整个 UI 崩溃
    store.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 监控线程句柄：负责启动、热更新参数、优雅停止。
pub struct MonitorHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    pub store: Arc<Mutex<TrafficStore>>,
    interval_ms: Arc<AtomicU64>,
    window: Arc<AtomicUsize>,
}

impl MonitorHandle {
    /// 启动后台采样线程。
    pub fn spawn(ctx: egui::Context, interval_ms: u64, window: usize) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let interval = Arc::new(AtomicU64::new(interval_ms.max(250)));
        let window_atomic = Arc::new(AtomicUsize::new(window.max(20)));
        let store = Arc::new(Mutex::new(TrafficStore::new(window)));

        let thread_stop = Arc::clone(&stop);
        let thread_interval = Arc::clone(&interval);
        let thread_window = Arc::clone(&window_atomic);
        let thread_store = Arc::clone(&store);

        let join = thread::Builder::new()
            .name("netpilot-traffic".to_string())
            .spawn(move || {
                info!(
                    interval_ms = interval_ms,
                    window, "流量监控线程已启动"
                );

                // 上一次采样的时间戳与各接口原始字节计数
                let mut previous: Option<(Instant, HashMap<u32, (u64, u64)>)> = None;

                while !thread_stop.load(Ordering::Relaxed) {
                    let tick_start = Instant::now();
                    let current_window = thread_window.load(Ordering::Relaxed).max(20);

                    match traffic::snapshot() {
                        Ok(rows) => {
                            let now = Instant::now();
                            let mut rates: HashMap<u32, RatePoint> = HashMap::new();
                            if let Some((last_time, prev_map)) = &previous {
                                let dt = now.duration_since(*last_time).as_secs_f64().max(0.05);
                                for row in &rows {
                                    let (prev_rx, prev_tx) = prev_map
                                        .get(&row.if_index)
                                        .copied()
                                        .unwrap_or((row.rx_bytes, row.tx_bytes));
                                    let down_bps =
                                        row.rx_bytes.saturating_sub(prev_rx) as f64 * 8.0 / dt;
                                    let up_bps =
                                        row.tx_bytes.saturating_sub(prev_tx) as f64 * 8.0 / dt;
                                    rates.insert(
                                        row.if_index,
                                        RatePoint {
                                            down_bps,
                                            up_bps,
                                        },
                                    );
                                }
                            }

                            // 下一次采样前保存当前原始计数
                            let snapshot_map: HashMap<u32, (u64, u64)> = rows
                                .iter()
                                .map(|r| (r.if_index, (r.rx_bytes, r.tx_bytes)))
                                .collect();

                            {
                                let mut guard = lock_store(&thread_store);
                                guard.apply(rows, &rates, current_window);
                            }
                            previous = Some((now, snapshot_map));
                            ctx.request_repaint();
                        }
                        Err(err) => {
                            let mut guard = lock_store(&thread_store);
                            if guard.error.is_none() {
                                warn!(error = %err, "读取接口流量失败");
                            }
                            guard.error = Some(err.user_message());
                            drop(guard);
                            ctx.request_repaint();
                        }
                    }

                    // 分片休眠，保证停止信号与间隔调整能快速生效
                    loop {
                        if thread_stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let elapsed = tick_start.elapsed().as_millis() as u64;
                        let interval_now = thread_interval.load(Ordering::Relaxed).max(250);
                        if elapsed >= interval_now {
                            break;
                        }
                        let remain = interval_now - elapsed;
                        thread::sleep(Duration::from_millis(remain.min(25)));
                    }
                }
                info!("流量监控线程已停止");
            })
            .ok();

        Self {
            stop,
            join,
            store,
            interval_ms: interval,
            window: window_atomic,
        }
    }

    /// 热更新采样间隔（毫秒）。
    pub fn set_interval(&self, ms: u64) {
        self.interval_ms.store(ms.max(250), Ordering::Relaxed);
    }

    /// 热更新图表窗口（采样点数量）。
    pub fn set_window(&self, points: usize) {
        self.window.store(points.max(20), Ordering::Relaxed);
        lock_store(&self.store).window = points.max(20);
    }

    pub fn store(&self) -> MutexGuard<'_, TrafficStore> {
        lock_store(&self.store)
    }
}

impl Drop for MonitorHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::IfaceKind;

    fn row(idx: u32, rx: u64, tx: u64) -> RawTrafficRow {
        RawTrafficRow {
            if_index: idx,
            alias: format!("网卡{idx}"),
            description: String::new(),
            kind: IfaceKind::Ethernet,
            admin_up: true,
            oper_up: true,
            rx_bytes: rx,
            tx_bytes: tx,
            link_speed_bps: 1_000_000_000,
            mtu: 1500,
            is_hardware: true,
        }
    }

    #[test]
    fn store_keeps_window_and_aggregates() {
        let mut store = TrafficStore::new(20);
        let mut rates = HashMap::new();
        rates.insert(1, RatePoint { down_bps: 800.0, up_bps: 80.0 });
        rates.insert(2, RatePoint { down_bps: 400.0, up_bps: 40.0 });

        for step in 0..25u64 {
            store.apply(
                vec![row(1, step * 100, step * 10), row(2, step * 50, step * 5)],
                &rates,
                20,
            );
        }
        assert_eq!(store.aggregate.len(), 20);
        assert_eq!(store.down_bps, 1200.0);
        assert_eq!(store.up_bps, 120.0);
        assert_eq!(store.interfaces.len(), 2);
        assert_eq!(store.interfaces[0].samples.len(), 20);
        assert_eq!(store.totals(), (2400 + 1200, 240 + 120));
        assert_eq!(store.series(Some(999)).len(), 20);
    }
}
