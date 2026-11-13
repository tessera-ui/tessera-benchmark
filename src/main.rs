use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Parser)]
#[command(
    name = "tessera-benchmark",
    about = "Timed desktop UI callback and memory benchmark"
)]
struct Args {
    #[command(subcommand)]
    command: CommandKind,
}
#[derive(Subcommand)]
enum CommandKind {
    Run {
        #[arg(long)]
        framework: String,
        #[arg(long)]
        app: PathBuf,
        #[arg(long, value_enum)]
        scenario: Scenario,
        #[arg(long, default_value_t = 8)]
        duration_seconds: u64,
        #[arg(long, default_value_t = 2)]
        warmup_seconds: u64,
        #[arg(long, default_value = "results/current")]
        output_dir: PathBuf,
    },
    Suite {
        #[arg(long = "adapter", required = true)]
        adapters: Vec<String>,
        #[arg(long, default_value_t = 8)]
        duration_seconds: u64,
        #[arg(long, default_value_t = 2)]
        warmup_seconds: u64,
        #[arg(long, default_value = "results/current")]
        output_dir: PathBuf,
    },
    Summarize {
        #[arg(long)]
        input_dir: PathBuf,
        #[arg(long)]
        output_dir: PathBuf,
    },
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Scroll,
    Idle,
}
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AppMessage {
    Ready {
        framework: String,
        scenario: String,
    },
    Result {
        #[serde(default)]
        frames_ns: Vec<u64>,
        #[serde(default)]
        app_metrics: serde_json::Value,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Deserialize, Serialize)]
struct RunResult {
    schema_version: u32,
    framework: String,
    scenario: Scenario,
    window_physical_px: [u32; 2],
    #[serde(default)]
    monitor: Option<MonitorInfo>,
    duration_seconds: u64,
    warmup_seconds: u64,
    callback_fps: Option<f64>,
    frame_time_p95_ms: Option<f64>,
    frame_count: usize,
    average_process_tree_working_set_mib: f64,
    peak_process_tree_working_set_mib: f64,
    #[serde(default)]
    average_process_tree_private_commit_mib: Option<f64>,
    #[serde(default)]
    peak_process_tree_private_commit_mib: Option<f64>,
    memory_samples: usize,
    memory_sample_interval_ms: u64,
    #[serde(default)]
    memory_trace: Vec<MemorySample>,
    app_metrics: serde_json::Value,
    started_unix_ms: u128,
}

#[derive(Debug, Deserialize, Serialize)]
struct MemorySample {
    since_ready_ms: u64,
    working_set_bytes: u64,
    #[serde(default)]
    private_commit_bytes: u64,
}

#[derive(Debug, Deserialize, Serialize)]
struct MonitorInfo {
    device: String,
    monitor_rect_px: [i32; 4],
    dpi: u32,
    refresh_hz: Option<u32>,
}

fn main() -> Result<()> {
    match Args::parse().command {
        CommandKind::Run {
            framework,
            app,
            scenario,
            duration_seconds,
            warmup_seconds,
            output_dir,
        } => run(
            framework,
            app,
            scenario,
            duration_seconds,
            warmup_seconds,
            output_dir,
        ),
        CommandKind::Suite {
            adapters,
            duration_seconds,
            warmup_seconds,
            output_dir,
        } => {
            if output_dir.exists() && fs::read_dir(&output_dir)?.next().is_some() {
                bail!(
                    "refusing to mix new runs with existing files in {}",
                    output_dir.display()
                );
            }
            for entry in adapters {
                let (framework, path) =
                    entry.split_once('=').context("adapter must be NAME=APP")?;
                for scenario in [Scenario::Scroll, Scenario::Idle] {
                    run(
                        framework.to_owned(),
                        PathBuf::from(path),
                        scenario,
                        duration_seconds,
                        warmup_seconds,
                        output_dir.clone(),
                    )?;
                }
            }
            summarize(output_dir.clone(), output_dir)
        }
        CommandKind::Summarize {
            input_dir,
            output_dir,
        } => summarize(input_dir, output_dir),
    }
}
fn scenario_name(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Scroll => "scroll",
        Scenario::Idle => "idle",
    }
}
fn validate_workload(
    scenario: Scenario,
    metrics: &serde_json::Value,
    frames: &[u64],
) -> Result<()> {
    let rows = if scenario == Scenario::Scroll { 6000 } else { 0 };
    if metrics["list_items"].as_u64() != Some(rows) {
        bail!(
            "adapter reported the wrong visible workload for {}",
            scenario_name(scenario)
        );
    }
    if scenario == Scenario::Scroll && frames.is_empty() {
        bail!("scroll returned no callback intervals");
    }
    Ok(())
}
fn summarize(input_dir: PathBuf, output_dir: PathBuf) -> Result<()> {
    let mut runs = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in fs::read_dir(&input_dir)? {
        let path = entry?.path();
        if path.extension().is_none_or(|v| v != "json") {
            continue;
        }
        let Ok(run) = serde_json::from_slice::<RunResult>(&fs::read(&path)?) else {
            continue;
        };
        if !seen.insert(format!("{}/{}", run.framework, scenario_name(run.scenario))) {
            bail!("duplicate framework/scenario; repetitions are not part of this protocol");
        }
        runs.push(run);
    }
    if runs.is_empty() {
        bail!("no benchmark runs in {}", input_dir.display());
    }
    runs.sort_by_key(|run| (run.framework.clone(), scenario_name(run.scenario)));
    fs::create_dir_all(&output_dir)?;
    let mut csv = String::from(
        "framework,scenario,callback_fps,interval_p95_ms,avg_working_set_mib,avg_private_commit_mib,peak_working_set_mib,peak_private_commit_mib,frames,memory_samples\n",
    );
    let mut md = String::from(
        "# Timed desktop UI experiment\n\n| Framework | Scenario | Callback FPS | p95 interval (ms) | Avg working set (MiB) | Avg private commit (MiB) |\n|---|---|---:|---:|---:|---:|\n",
    );
    for run in runs {
        let fps = run
            .callback_fps
            .map_or(String::from("n/a"), |v| format!("{v:.2}"));
        let p95 = run
            .frame_time_p95_ms
            .map_or(String::from("n/a"), |v| format!("{v:.3}"));
        let private = run
            .average_process_tree_private_commit_mib
            .context("missing private commit")?;
        let peak_private = run
            .peak_process_tree_private_commit_mib
            .context("missing peak private commit")?;
        csv.push_str(&format!(
            "{},{},{},{},{:.3},{:.3},{:.3},{:.3},{},{}\n",
            run.framework,
            scenario_name(run.scenario),
            fps,
            p95,
            run.average_process_tree_working_set_mib,
            private,
            run.peak_process_tree_working_set_mib,
            peak_private,
            run.frame_count,
            run.memory_samples
        ));
        md.push_str(&format!(
            "| {} | {} | {} | {} | {:.1} | {:.1} |\n",
            run.framework,
            scenario_name(run.scenario),
            fps,
            p95,
            run.average_process_tree_working_set_mib,
            private
        ));
    }
    fs::write(output_dir.join("summary.csv"), csv)?;
    fs::write(output_dir.join("RESULTS.md"), md)?;
    Ok(())
}
fn run(
    framework: String,
    app: PathBuf,
    scenario: Scenario,
    duration_seconds: u64,
    warmup_seconds: u64,
    output_dir: PathBuf,
) -> Result<()> {
    if !app.is_file() {
        bail!("benchmark app does not exist: {}", app.display());
    }
    if duration_seconds == 0 {
        bail!("duration-seconds must be greater than zero");
    }

    fs::create_dir_all(&output_dir)?;
    let started_unix_ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let stem = format!(
        "{}-{}-{started_unix_ms}",
        framework,
        scenario_name(scenario)
    );
    let stdout_path = output_dir.join(format!("{stem}.stdout.jsonl"));
    let stderr_path = output_dir.join(format!("{stem}.stderr.log"));
    let mut child = Command::new(&app)
        .arg("--benchmark-scenario")
        .arg(scenario_name(scenario))
        .arg("--benchmark-duration-seconds")
        .arg(duration_seconds.to_string())
        .arg("--benchmark-warmup-seconds")
        .arg(warmup_seconds.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("failed to start {}", app.display()))?;
    let root_pid = Pid::from_u32(child.id());
    let stdout = child.stdout.take().context("app stdout was not piped")?;
    let stderr = child.stderr.take().context("app stderr was not piped")?;
    let (line_tx, line_rx) = mpsc::channel::<String>();
    let stdout_thread = thread::spawn(move || {
        let mut log = File::create(stdout_path)?;
        for line in BufReader::new(stdout).lines() {
            let line = line?;
            writeln!(log, "{line}")?;
            if line_tx.send(line).is_err() {
                break;
            }
        }
        Ok::<_, std::io::Error>(())
    });
    let stderr_thread = thread::spawn(move || {
        let mut log = File::create(stderr_path)?;
        std::io::copy(&mut BufReader::new(stderr), &mut log)
    });

    let sample_period = Duration::from_millis(50);
    let mut system = System::new();
    let mut memory_trace = Vec::new();
    let mut monitor = None;
    let mut ready_seen = false;
    let mut measured_start = None;
    let mut result_message = None;
    let mut idle_started = None;
    let mut idle_terminated = false;
    let started = Instant::now();

    while child.try_wait()?.is_none() {
        while let Ok(line) = line_rx.try_recv() {
            match serde_json::from_str::<AppMessage>(&line) {
                Ok(AppMessage::Ready {
                    framework: app_framework,
                    scenario: app_scenario,
                }) => {
                    if app_framework != framework {
                        bail!("app reported framework `{app_framework}`, expected `{framework}`");
                    }
                    if app_scenario != scenario_name(scenario) {
                        bail!(
                            "app reported scenario `{app_scenario}`, expected `{}`",
                            scenario_name(scenario)
                        );
                    }
                    ready_seen = true;
                    measured_start = Some(Instant::now());
                    if matches!(scenario, Scenario::Idle) {
                        idle_started = Some(Instant::now());
                    }
                }
                Ok(message @ AppMessage::Result { .. }) => result_message = Some(message),
                Ok(AppMessage::Error { message }) => bail!("benchmark app failed: {message}"),
                Err(_) => {}
            }
        }
        system.refresh_processes(ProcessesToUpdate::All, true);
        if let Some(start) = measured_start {
            let since_ready = start.elapsed();
            let bytes = process_tree_memory(&system, root_pid);
            let private = process_tree_private_commit(&system, root_pid);
            if bytes != 0
                && private.is_some_and(|value| value > 0)
                && since_ready <= Duration::from_secs(duration_seconds)
            {
                memory_trace.push(MemorySample {
                    since_ready_ms: since_ready.as_millis() as u64,
                    working_set_bytes: bytes,
                    private_commit_bytes: private.unwrap(),
                });
            }
        }
        if monitor.is_none() {
            monitor = enforce_physical_client_size(&system, root_pid);
        }
        if let Some(idle_started) = idle_started
            && idle_started.elapsed()
                >= Duration::from_secs(duration_seconds) + Duration::from_millis(500)
        {
            child.kill().context("failed to stop idle benchmark app")?;
            let _ = child.wait()?;
            idle_terminated = true;
            break;
        }
        thread::sleep(sample_period);
        if started.elapsed() > Duration::from_secs(duration_seconds + warmup_seconds + 60) {
            child.kill().context("timed out killing benchmark app")?;
            bail!("benchmark app exceeded its timeout");
        }
    }
    let exit = child.wait()?;
    stdout_thread
        .join()
        .map_err(|_| anyhow::anyhow!("stdout reader thread panicked"))??;
    stderr_thread
        .join()
        .map_err(|_| anyhow::anyhow!("stderr reader thread panicked"))??;
    while let Ok(line) = line_rx.try_recv() {
        if let Ok(message @ AppMessage::Result { .. }) = serde_json::from_str::<AppMessage>(&line) {
            result_message = Some(message);
        }
    }
    if !exit.success() && !idle_terminated {
        bail!("benchmark app exited with status {exit}");
    }
    if !ready_seen {
        bail!("benchmark app exited without a `ready` JSONL message");
    }
    if monitor.is_none() {
        bail!("could not verify the actual 1280×800 window client area on this machine");
    }
    let (mut frames_ns, app_metrics) = match result_message {
        Some(AppMessage::Result {
            frames_ns,
            app_metrics,
        }) => (frames_ns, app_metrics),
        None if matches!(scenario, Scenario::Idle) && idle_terminated => (
            Vec::new(),
            serde_json::json!({"adapter":framework,"window_physical_px":[1280,800],"list_items":0,"idle_stopped_by_harness":true}),
        ),
        _ => bail!("benchmark app exited without a `result` JSONL message"),
    };
    if matches!(scenario, Scenario::Idle) {
        frames_ns.clear();
    }
    let window_physical_px = reported_window_size(&app_metrics)?;
    if window_physical_px != [1280, 800] {
        bail!(
            "{} reported a {}×{} physical-pixel client area; expected 1280×800",
            framework,
            window_physical_px[0],
            window_physical_px[1]
        );
    }
    validate_workload(scenario, &app_metrics, &frames_ns)?;
    let measured_ms = duration_seconds * 1000;

    let (fps, p95_ms) = summarize_frames(&frames_ns);
    if memory_trace.is_empty() {
        bail!("no positive application-process memory samples were captured");
    }
    let avg_memory = time_weighted_memory_mib(&memory_trace, measured_ms);
    let avg_private =
        time_weighted_memory_mib_by(&memory_trace, measured_ms, |s| s.private_commit_bytes);
    let peak_memory = memory_trace
        .iter()
        .map(|sample| sample.working_set_bytes)
        .max()
        .unwrap_or(0) as f64
        / (1024 * 1024) as f64;
    let peak_private = memory_trace
        .iter()
        .map(|sample| sample.private_commit_bytes)
        .max()
        .unwrap_or(0) as f64
        / (1024 * 1024) as f64;
    let result = RunResult {
        schema_version: 4,
        framework,
        scenario,
        window_physical_px,
        monitor,
        duration_seconds,
        warmup_seconds,
        callback_fps: fps,
        frame_time_p95_ms: p95_ms,
        frame_count: frames_ns.len(),
        average_process_tree_working_set_mib: avg_memory,
        peak_process_tree_working_set_mib: peak_memory,
        average_process_tree_private_commit_mib: Some(avg_private),
        peak_process_tree_private_commit_mib: Some(peak_private),
        memory_samples: memory_trace.len(),
        memory_sample_interval_ms: sample_period.as_millis() as u64,
        memory_trace,
        app_metrics,
        started_unix_ms,
    };
    let result_path = output_dir.join(format!("{stem}.json"));
    fs::write(&result_path, serde_json::to_vec_pretty(&result)?)?;
    println!(
        "Saved {}: fps={:?}, p95_ms={:?}, working_set_mib={:.2}, private_commit_mib={:.2}, samples={}",
        result_path.display(),
        result.callback_fps,
        result.frame_time_p95_ms,
        result.average_process_tree_working_set_mib,
        avg_private,
        result.memory_samples
    );
    Ok(())
}

fn process_tree_pids(system: &System, root: Pid) -> Vec<Pid> {
    // Windows retains a parent PID after its parent has exited. If that PID
    // is reused for a benchmark app, an old unrelated process (e.g. a VS Code
    // Java server) is NOT its child. Reject processes born before this root.
    let Some(root_process) = system.process(root) else {
        return vec![root];
    };
    let root_started = root_process.start_time();
    let mut included = vec![root];
    loop {
        let before = included.len();
        for (pid, process) in system.processes() {
            if process
                .parent()
                .is_some_and(|parent| included.contains(&parent))
                && process.start_time() >= root_started
                && !included.contains(pid)
            {
                included.push(*pid);
            }
        }
        if included.len() == before {
            break;
        }
    }
    included
}

fn process_tree_memory(system: &System, root: Pid) -> u64 {
    process_tree_pids(system, root)
        .iter()
        .filter_map(|pid| system.process(*pid))
        .map(|process| process.memory())
        .sum()
}

#[cfg(windows)]
fn process_tree_private_commit(system: &System, root: Pid) -> Option<u64> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            ProcessStatus::{
                GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
            },
            Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ},
        },
    };
    let mut bytes = 0u64;
    for pid in process_tree_pids(system, root) {
        system.process(pid)?;
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
                false,
                pid.as_u32(),
            )
        }
        .ok()?;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let result = unsafe {
            GetProcessMemoryInfo(
                handle,
                &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
                counters.cb,
            )
        };
        let _ = unsafe { CloseHandle(handle) };
        result.ok()?;
        bytes = bytes.checked_add(counters.PrivateUsage as u64)?;
    }
    Some(bytes)
}

#[cfg(not(windows))]
fn process_tree_private_commit(_: &System, _: Pid) -> Option<u64> {
    None
}

fn time_weighted_memory_mib(samples: &[MemorySample], duration_ms: u64) -> f64 {
    time_weighted_memory_mib_by(samples, duration_ms, |sample| sample.working_set_bytes)
}

fn time_weighted_memory_mib_by(
    samples: &[MemorySample],
    duration_ms: u64,
    bytes: impl Fn(&MemorySample) -> u64,
) -> f64 {
    if samples.is_empty() || duration_ms == 0 {
        return 0.0;
    }
    let mut prev_ms = 0;
    let mut weighted_bytes_ms = 0.0;
    let mut prev_bytes = bytes(&samples[0]);
    for sample in samples {
        let at_ms = sample.since_ready_ms.min(duration_ms).max(prev_ms);
        weighted_bytes_ms += prev_bytes as f64 * (at_ms - prev_ms) as f64;
        prev_ms = at_ms;
        prev_bytes = bytes(sample);
    }
    weighted_bytes_ms += prev_bytes as f64 * (duration_ms - prev_ms) as f64;
    weighted_bytes_ms / duration_ms as f64 / (1024.0 * 1024.0)
}

#[cfg(windows)]
fn enforce_physical_client_size(system: &System, process_id: Pid) -> Option<MonitorInfo> {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            ClientToScreen, DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW,
            MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow,
        },
        UI::HiDpi::{
            DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
            SetThreadDpiAwarenessContext,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetClientRect, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
            HWND_TOPMOST, IsChild, IsIconic, IsWindowVisible, SW_RESTORE, SWP_NOACTIVATE,
            SWP_NOMOVE, SetWindowPos, ShowWindow, WindowFromPoint,
        },
    };
    use windows::core::BOOL;

    // Win32 virtualizes window geometry to the calling thread's DPI context.
    // The runner is otherwise DPI-unaware, while GUI backends can be per-monitor aware.
    struct RestoreDpi(DPI_AWARENESS_CONTEXT);
    impl Drop for RestoreDpi {
        fn drop(&mut self) {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
    let previous_dpi =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if previous_dpi.0.is_null() {
        return None;
    }
    let _restore_dpi = RestoreDpi(previous_dpi);

    struct WindowSearch {
        process_ids: Vec<u32>,
        hwnd: HWND,
    }

    unsafe extern "system" fn find_window(hwnd: HWND, parameter: LPARAM) -> BOOL {
        let search = unsafe { &mut *(parameter.0 as *mut WindowSearch) };
        let mut owner_process = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner_process)) };
        if search.process_ids.contains(&owner_process) && unsafe { IsWindowVisible(hwnd).as_bool() }
        {
            // Backends may also own visible, zero-sized helper windows.
            let mut title = [0u16; 256];
            let length = unsafe { GetWindowTextW(hwnd, &mut title) } as usize;
            let mut client = RECT::default();
            if !String::from_utf16_lossy(&title[..length]).starts_with("UI Framework Benchmark")
                || unsafe { GetClientRect(hwnd, &mut client) }.is_err()
                || client.right <= client.left
                || client.bottom <= client.top
            {
                return BOOL(1);
            }
            search.hwnd = hwnd;
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut search = WindowSearch {
        process_ids: process_tree_pids(system, process_id)
            .into_iter()
            .map(Pid::as_u32)
            .collect(),
        hwnd: HWND(std::ptr::null_mut()),
    };
    let _ = unsafe { EnumWindows(Some(find_window), LPARAM(&mut search as *mut _ as isize)) };
    if search.hwnd.0.is_null() {
        return None;
    }
    if unsafe { IsIconic(search.hwnd) }.as_bool() {
        let _ = unsafe { ShowWindow(search.hwnd, SW_RESTORE) };
    }
    let mut client = RECT::default();
    let mut window = RECT::default();
    if unsafe { GetClientRect(search.hwnd, &mut client) }.is_err()
        || unsafe { GetWindowRect(search.hwnd, &mut window) }.is_err()
    {
        return None;
    }
    let client_width = client.right - client.left;
    let client_height = client.bottom - client.top;
    let frame_width = (window.right - window.left) - client_width;
    let frame_height = (window.bottom - window.top) - client_height;
    if unsafe {
        SetWindowPos(
            search.hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            1280 + frame_width,
            800 + frame_height,
            SWP_NOMOVE | SWP_NOACTIVATE,
        )
    }
    .is_err()
    {
        return None;
    }
    let mut resized_client = RECT::default();
    if unsafe { GetClientRect(search.hwnd, &mut resized_client) }.is_err()
        || resized_client.right - resized_client.left != 1280
        || resized_client.bottom - resized_client.top != 800
    {
        return None;
    }
    let mut center = POINT { x: 640, y: 400 };
    if !unsafe { ClientToScreen(search.hwnd, &mut center) }.as_bool() {
        return None;
    }
    let visible = unsafe { WindowFromPoint(center) };
    if visible != search.hwnd && !unsafe { IsChild(search.hwnd, visible) }.as_bool() {
        return None;
    }
    let display = unsafe { MonitorFromWindow(search.hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if !unsafe { GetMonitorInfoW(display, &mut info.monitorInfo) }.as_bool() {
        return None;
    }
    let mut mode = DEVMODEW::default();
    mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
    let refresh = unsafe {
        EnumDisplaySettingsW(
            windows::core::PCWSTR(info.szDevice.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
    }
    .as_bool()
    .then_some(mode.dmDisplayFrequency);
    let end = info
        .szDevice
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(info.szDevice.len());
    let rect = info.monitorInfo.rcMonitor;
    Some(MonitorInfo {
        device: String::from_utf16_lossy(&info.szDevice[..end]),
        monitor_rect_px: [rect.left, rect.top, rect.right, rect.bottom],
        dpi: unsafe { GetDpiForWindow(search.hwnd) },
        refresh_hz: refresh,
    })
}

#[cfg(not(windows))]
fn enforce_physical_client_size(_: &System, _: Pid) -> Option<MonitorInfo> {
    Some(MonitorInfo {
        device: String::from("unknown"),
        monitor_rect_px: [0; 4],
        dpi: 0,
        refresh_hz: None,
    })
}

fn reported_window_size(metrics: &serde_json::Value) -> Result<[u32; 2]> {
    let size = metrics
        .get("window_physical_px")
        .and_then(serde_json::Value::as_array)
        .context("adapter result is missing `app_metrics.window_physical_px`")?;
    if size.len() != 2 {
        bail!("adapter `window_physical_px` must have exactly two dimensions");
    }
    let width = size[0]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .context("adapter reported an invalid physical window width")?;
    let height = size[1]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .context("adapter reported an invalid physical window height")?;
    Ok([width, height])
}

fn summarize_frames(frames_ns: &[u64]) -> (Option<f64>, Option<f64>) {
    if frames_ns.is_empty() {
        return (None, None);
    }
    let mut sorted = frames_ns.to_vec();
    sorted.sort_unstable();
    let total_ns = frames_ns.iter().map(|value| *value as u128).sum::<u128>();
    let fps = if total_ns == 0 {
        None
    } else {
        Some(frames_ns.len() as f64 * 1_000_000_000.0 / total_ns as f64)
    };
    let p95_index = (((sorted.len() as f64) * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    (fps, Some(sorted[p95_index] as f64 / 1_000_000.0))
}
