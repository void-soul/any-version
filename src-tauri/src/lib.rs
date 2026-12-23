mod app_commands;
mod module_policy;
pub mod commands;
pub mod exit_log;
pub mod proxy;
pub mod runtime_tasks;
mod tray;

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, Listener, Manager};

/// 用户通过托盘「退出」主动请求退出。置位后，即便 Tauri 在窗口销毁流程中
/// 发出 code=None 的 ExitRequested，也不应拦截真正的退出意图。
pub static USER_QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Windows 防 FOUC：标记主页面首次 PageLoadEvent::Finished 是否已处理（仅触发一次 show）。
#[cfg(target_os = "windows")]
pub static STARTUP_PAGE_HANDLED: AtomicBool = AtomicBool::new(false);

/// Windows「应用执行别名」目录（`%LOCALAPPDATA%\Microsoft\WindowsApps`）。
///
/// 里面放的全是 **0 字节的别名占位 exe**（winget、Store 版 python、ubuntu…），真正的
/// 可执行文件由系统按已注册的 Store 包解析。AnyVersion 既无法接管也无法替代它们，
/// 所以把这个目录从 PATH 里剔掉**挡不住任何命令劫持**，只会让这些命令凭空消失。
///
/// 实测事故：用户在 AnyVersion 里托管了 winget，`projects/winget/find_rules.json`
/// 含 `path_contains { path_key: "WindowsApps", exe_name: "winget.exe" }`，
/// 下面的「防劫持」过滤因此把 WindowsApps 从进程 PATH 中移除 —— 应用内所有
/// `winget ...` 全部变成 cmd 的「'winget' 不是内部或外部命令」（退出码 1），
/// AI 工具面板安装 ChatGPT / Claude 桌面端时报「命令以 exit code: 1 退出」。
fn is_app_execution_alias_dir(path: &std::path::Path) -> bool {
    path.to_string_lossy()
        .to_lowercase()
        .contains("microsoft\\windowsapps")
}

#[cfg(test)]
mod tests {
    use super::is_app_execution_alias_dir;
    use std::path::PathBuf;

    /// 别名目录必须被认出来，否则会被「防劫持」过滤误删 —— 应用内 winget 直接失效。
    #[test]
    fn alias_dir_is_recognized() {
        assert!(is_app_execution_alias_dir(&PathBuf::from(
            r"C:\Users\Administrator\AppData\Local\Microsoft\WindowsApps"
        )));
    }

    /// 普通 SDK 目录不能被误判成别名目录，否则防劫持过滤会整体失效。
    #[test]
    fn normal_dir_is_not_alias_dir() {
        assert!(!is_app_execution_alias_dir(&PathBuf::from(
            r"D:\any-versions\sdk\winget"
        )));
        assert!(!is_app_execution_alias_dir(&PathBuf::from(
            r"D:\tool\go\bin"
        )));
    }
}

/// 同步注册表中的完整 PATH 到当前进程，并确保 AnyVersion 托管路径具有最高优先级。
/// 解决 windows_subsystem="windows" 模式下进程 PATH 不包含用户 PATH 的问题。
pub fn sync_process_path() {
    use commands::config::load_config;
    use commands::env::{get_registry_env, get_system_registry_env};

    let config = load_config();
    let links_dir_lower = config.links_dir.to_lowercase();

    let mut all_parts = Vec::new();
    if let Some(sys) = get_system_registry_env("PATH") {
        all_parts.extend(std::env::split_paths(&sys));
    }
    if let Some(user) = get_registry_env("PATH") {
        all_parts.extend(std::env::split_paths(&user));
    }
    if let Ok(current) = std::env::var("PATH") {
        all_parts.extend(std::env::split_paths(&current));
    }

    let mut av_paths = Vec::new();
    let mut other_paths = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for p in all_parts {
        if p.as_os_str().is_empty() {
            continue;
        }
        let p_str = p.to_string_lossy().to_string();
        let p_lower = p_str.to_lowercase();
        if seen.insert(p_lower.clone()) {
            if p_lower.contains(&links_dir_lower) {
                av_paths.push(p);
            } else if is_app_execution_alias_dir(&p) {
                // 系统别名目录：原样保留，不参与下面的「防劫持」过滤（见函数注释）
                other_paths.push(p);
            } else {
                // 检查是否匹配任何已托管项目的查找规则，若匹配则将其过滤掉以防进程命令劫持（例如过滤掉旧版 D:\tool\go\bin\go.exe）
                let mut matches_managed_rule = false;
                for (managed_id, del) in &config.project_delegations {
                    if del.path_vars.is_empty() {
                        continue;
                    }
                    if let Some(def) = commands::project::registry::find_by_id(managed_id) {
                        for rule in &def.find_rules {
                            match &rule.pattern {
                                commands::project::types::ResolvePattern::PathContains {
                                    path_key,
                                    exe_name,
                                } => {
                                    if p_lower.contains(&path_key.to_lowercase()) {
                                        let mut check_names = vec![exe_name.clone()];
                                        #[cfg(windows)]
                                        {
                                            let exe_lower = exe_name.to_lowercase();
                                            if !exe_lower.ends_with(".exe")
                                                && !exe_lower.ends_with(".cmd")
                                                && !exe_lower.ends_with(".bat")
                                            {
                                                check_names.push(format!("{}.exe", exe_name));
                                                check_names.push(format!("{}.cmd", exe_name));
                                                check_names.push(format!("{}.bat", exe_name));
                                            }
                                        }
                                        for name in &check_names {
                                            if p.join(name).exists() {
                                                matches_managed_rule = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                                commands::project::types::ResolvePattern::FixedPath {
                                    path: fixed_path,
                                    exe_name,
                                } if p_lower.contains(&fixed_path.to_lowercase()) => {
                                    let mut check_names = vec![exe_name.clone()];
                                    #[cfg(windows)]
                                    {
                                        let exe_lower = exe_name.to_lowercase();
                                        if !exe_lower.ends_with(".exe")
                                            && !exe_lower.ends_with(".cmd")
                                            && !exe_lower.ends_with(".bat")
                                        {
                                            check_names.push(format!("{}.exe", exe_name));
                                            check_names.push(format!("{}.cmd", exe_name));
                                            check_names.push(format!("{}.bat", exe_name));
                                        }
                                    }
                                    for name in &check_names {
                                        if p.join(name).exists() {
                                            matches_managed_rule = true;
                                            break;
                                        }
                                    }
                                }
                                _ => {}
                            }
                            if matches_managed_rule {
                                break;
                            }
                        }
                    }
                    if matches_managed_rule {
                        break;
                    }
                }

                if !matches_managed_rule {
                    other_paths.push(p);
                }
            }
        }
    }

    let mut final_paths = av_paths;
    final_paths.extend(other_paths);

    if let Ok(full_path) = std::env::join_paths(final_paths) {
        std::env::set_var("PATH", &full_path);
    }
}

/// 启动时清理历史遗留的环境变量。
/// 如果某个项目的环境变量在注册表或当前进程中指向 AnyVersion 的链接目录，
/// 且该项目目前未被托管，或者该变量的级别是 Compat 级别（本不应该被托管设置），则主动将其清理掉。
/// 这能极大避免如全局 PYTHONHOME 导致的 Python 全局崩溃问题。
fn cleanup_legacy_env_vars() {
    use commands::config::load_config;
    use commands::env::{get_registry_env, set_registry_env};
    use commands::project::registry;
    use commands::project::types::EnvVarTier;

    let config = load_config();
    let links_dir_lower = config.links_dir.to_lowercase();
    let defs = registry::registry();

    for def in &defs {
        let delegation = config.project_delegations.get(&def.id);
        for var_def in &def.env_vars {
            let env_managed = delegation.is_some_and(|d| d.env_vars.contains(&var_def.name));
            let should_not_exist = !env_managed
                || var_def
                    .tier
                    .as_ref()
                    .is_some_and(|t| *t == EnvVarTier::Compat);
            if should_not_exist {
                if let Some(val) = get_registry_env(&var_def.name) {
                    if val.to_lowercase().contains(&links_dir_lower) {
                        let _ = set_registry_env(&var_def.name, "");
                    }
                }
                if let Ok(val) = std::env::var(&var_def.name) {
                    if val.to_lowercase().contains(&links_dir_lower) {
                        std::env::remove_var(&var_def.name);
                    }
                }
            }
        }
    }
}

/// 初始化 tracing 日志（滚动文件 + stderr）与全局 panic hook。
/// 此前 tracing 未挂载 subscriber（见 exit_log.rs 注释），全仓 76 处 log 宏全部空操作；
/// 且无 panic hook，worker 线程 panic 会静默崩溃导致命令永远不返回。
fn init_tracing_and_panic_hook() {
    // panic hook：记录位置与消息，避免线程静默崩溃无从排查
    std::panic::set_hook(Box::new(|info| {
        let msg = info.to_string();
        let location = info.location().map(|l| l.to_string()).unwrap_or_default();
        eprintln!("[panic] {msg} @ {location}");
        crate::exit_log::exit_log(&format!("[panic] {msg} @ {location}"));
    }));

    let log_dir = crate::commands::config::get_data_dir().join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let file_appender = tracing_appender::rolling::daily(&log_dir, "any-version.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    // guard 必须存活整个进程生命周期，否则日志写入会被丢弃
    std::mem::forget(guard);

    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(non_blocking)
        .with_ansi(false)
        .try_init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    exit_log::exit_log("=== app 启动 run() ===");
    init_tracing_and_panic_hook();
    let _ = proxy::hooks::install(std::sync::Arc::new(
        commands::ai::proxy_hooks::AppProxyHooks,
    ));
    // Pending restore/migration must finish before any configuration-derived path
    // or database connection is opened. Failure keeps the plan for retry.
    if let Err(error) = commands::storage_maintenance::apply_pending_operations() {
        tracing::error!("启动前存储维护失败: {error}");
        exit_log::exit_log(&format!("startup storage maintenance failed: {error}"));
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
            let text: Vec<u16> = "存储维护未完成，应用没有启动。请检查数据目录权限和日志后重试。\0"
                .encode_utf16()
                .collect();
            let title: Vec<u16> = "Kira 存储维护\0".encode_utf16().collect();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    text.as_ptr(),
                    title.as_ptr(),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        std::process::exit(1);
    }
    // 对既有主密钥文件收紧 ACL（旧版本创建时未限权）
    {
        let key_path = crate::commands::config::get_data_dir()
            .join("certs")
            .join(".master_key");
        if key_path.exists() {
            crate::commands::secrets::restrict_master_key_acl(&key_path);
        }
    }
    cleanup_legacy_env_vars();
    sync_process_path();
    commands::module_lifecycle::initialize();

    let builder = tauri::Builder::default();

    // Windows 防 FOUC：原生窗口层先暗（tauri.conf backgroundColor），
    // 主窗口在 tauri.conf 中 visible:false，待主页面 PageLoadEvent::Finished
    // 后再 show，避免 WebView2 白底先绘制导致的白黑闪屏（移植自 cc-switch #6252）。
    #[cfg(target_os = "windows")]
    let builder = builder.on_page_load(move |webview, payload| {
        if webview.label() == "main"
            && payload.event() == tauri::webview::PageLoadEvent::Finished
            && payload.url().scheme() != "about"
            && !STARTUP_PAGE_HANDLED.swap(true, Ordering::Relaxed)
            && !std::env::args().any(|a| a == "--minimized")
        {
            let app = webview.app_handle();
            if let Some(window) = app.get_webview_window("main") {
                crate::tray::focus_main_window(&window);
                exit_log::exit_log("主页面加载完成，主窗口已显示（防 FOUC）");
            }
        }
    });

    // 单一实例约束：仅在非开发环境生效，便于开发时并行启动多个实例调试。
    // debug_assertions 在 `tauri dev`（debug 构建）下为真，release 构建为假。
    // 注意：使用影子绑定（shadowing）而非 `let mut` + 重复赋值，
    // 否则 debug 构建下单一实例插件分支被排除后 builder 未初始化，
    // 会导致 `builder.plugin(...)` 接收未初始化值而被推断为 `()`，编译失败。
    #[cfg(not(debug_assertions))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        // 第二个实例被系统用「打开方式」拉起时，把 .md 文件转交给主实例打开。
        crate::commands::file_io::queue_markdown_args(app, &args);
        // 主窗口可能被销毁（见 on_window_event 的 CloseRequested 处理），
        // 因此优先复用，缺失时经 tray::show_main_window 重建。
        if app.get_webview_window("main").is_some() {
            if let Some(window) = app.get_webview_window("main") {
                crate::tray::focus_main_window(&window);
            }
        } else {
            crate::tray::show_main_window(app);
        }
    }));
    #[cfg(debug_assertions)]
    let builder = builder;

    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // 开机自启：注册时带 `--minimized`，开机自启时静默启动到托盘。
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(commands::http_server::HttpServerState::default())
        .manage(commands::cert::CertScheduler::default())
        .manage(commands::rtsp_server::RtspServerState::default())
        .manage(commands::serialtool::SerialState::default())
        .manage(commands::serialtool::SimState::default())
        .manage(commands::wstool::WsState::default())
        // 音乐播放器（本地曲库 + rodio 播放 + 均衡器）
        .manage(commands::music::MusicPlayerState::default())
        .setup(|app| {
            commands::desktop::mark_main_thread();
            if let Ok(res_dir) = app.path().resource_dir() {
                crate::commands::utils::set_resource_dir(res_dir);
            }
            // 启动期最小断言：项目配置缺失时发事件 + 写 exit_log，让 SDK 页
            // 显示可操作提示，而不是静默呈现空白列表（AUDIT-042）。
            if let Err(error) = commands::project::registry::assert_registry_loaded() {
                exit_log::exit_log(&format!("项目配置加载失败: {error}"));
                let _ = app.emit("registry-load-failed", serde_json::json!({ "message": error }));
            }
            tray::build_tray(app.handle())?;
            // 系统「打开方式」/ 命令行带 .md 启动：先入队，前端 Markdown 模块挂载后取走
            {
                let args: Vec<String> = std::env::args().collect();
                commands::file_io::queue_markdown_args(app.handle(), &args);
            }
            // 接收前端在切换顶级模块时上报的当前页面，供模块专属热键做「显示/隐藏」切换判定
            {
                let h = app.handle().clone();
                h.listen("launcher-active-page", move |event| {
                    if let Ok(page) = serde_json::from_str::<String>(event.payload()) {
                        crate::commands::launcher::windows::set_current_page(&page);
                    }
                });
            }
            // 启动时兜底重建 SDK 锚点 junction（修复迁移后遗留的普通空目录）
            {
                let config = crate::commands::config::load_config();
                let rebuilt = crate::commands::storage_migration::rebuild_sdk_junctions(&config);
                if !rebuilt.is_empty() {
                    exit_log::exit_log(&format!("[startup] 重建 SDK 锚点 junction: {:?}", rebuilt));
                }
            }
            commands::cert::start_scheduler(app.handle().clone());
            // 内嵌证书接收端：注入 AppHandle（事件推送需要）+ 按配置自启
            commands::cert_receiver::init(app.handle().clone());
            if runtime_tasks::is_enabled("cert") {
                commands::cert_receiver::start_on_boot();
            }
            let mihomo_state = commands::mihomo::init_state();
            app.manage(mihomo_state.clone());
            commands::mihomo::start_scheduler(app.handle().clone(), mihomo_state.clone());

            // 统一服务自启编排 (Mihomo 代理 / RTSP 流媒体 / SDK 数据库与中间件服务)
            let h = app.handle().clone();
            let s_mihomo = mihomo_state.clone();
            let config_clone = crate::commands::config::load_config();
            // 一次性清理：RTSP 媒体服务不再支持开机自启，移除历史配置中可能残留的 "rtsp"
            if config_clone.auto_start_services.contains("rtsp") {
                // 写回失败必须留痕：静默忽略会让历史 rtsp 配置每启动重试一次且无人知晓
                // （AUDIT-019）。
                if let Err(e) = crate::commands::config::mutate_config(|c| {
                    c.auto_start_services.remove("rtsp");
                    Ok(())
                }) {
                    exit_log::exit_log(&format!("清理历史 RTSP 自启配置失败: {e}"));
                }
            }
            tauri::async_runtime::spawn(async move {
                let auto_start_services = config_clone.auto_start_services.clone();

                // 1. Mihomo 代理自启 (兼顾 auto_start_core 与 auto_start_services.contains("mihomo"))
                let mihomo_enabled = runtime_tasks::is_enabled("mihomo")
                    && (auto_start_services.contains("mihomo")
                        || s_mihomo
                            .app_config
                            .lock()
                            .map(|c| c.auto_start_core)
                            .unwrap_or(false));
                if mihomo_enabled {
                    exit_log::exit_log("[autostart] 正在自启 Mihomo 代理服务...");
                    let _ = commands::mihomo::launch_core(&h, s_mihomo).await;
                }

                // 1.4 2API 自启（Buddy → 2API 面板里勾选「随 Kira 启动」后生效）
                // 与其它服务同一待遇：失败只记日志，不影响其余服务自启。
                if runtime_tasks::is_enabled("buddy") && auto_start_services.contains("buddy2api") {
                    exit_log::exit_log("[autostart] 正在自启 2API 服务...");
                    match crate::commands::buddy::twoapi::buddy2api_start(None).await {
                        Ok(_) => exit_log::exit_log("[autostart] 2API 自启成功"),
                        Err(e) => exit_log::exit_log(&format!("[autostart] 2API 自启失败: {e}")),
                    }
                }

                // 1.5 聚合服务自启（AI「聚合」页可勾选）
                if runtime_tasks::is_enabled("ai") && auto_start_services.contains("aggregate") {
                    exit_log::exit_log("[autostart] 正在自启聚合服务...");
                    match crate::commands::ai::aggregate::start_aggregate_service(h.clone()).await {
                        Ok(st) => {
                            exit_log::exit_log(&format!(
                                "[autostart] 聚合服务自启成功（端口 {}，{} 个候选）",
                                st.port, st.candidate_count
                            ));
                            let _ = h.emit("service-status-changed", "aggregate");
                        }
                        Err(e) => {
                            exit_log::exit_log(&format!("[autostart] 聚合服务自启失败: {}", e))
                        }
                    }
                }

                // 1.6 node 服务自启（id 形如 node:<project_id>，来自服务面板的「随应用启动」勾选）
                let node_autostart: Vec<String> = auto_start_services
                    .iter()
                    .filter(|s| s.starts_with("node:"))
                    .cloned()
                    .collect();
                for node_id in node_autostart {
                    if !runtime_tasks::is_enabled("node") {
                        continue;
                    }
                    let project_id = node_id.trim_start_matches("node:").to_string();
                    match crate::commands::node_manager::find_project(&project_id) {
                        Some(def) if def.installed() => {
                            exit_log::exit_log(&format!(
                                "[autostart] 正在自启 node 服务: {}",
                                project_id
                            ));
                            if let Err(e) = crate::commands::node_manager::npm_start(
                                h.clone(),
                                project_id.clone(),
                            )
                            .await
                            {
                                exit_log::exit_log(&format!(
                                    "[autostart] 自启 node 服务 {} 失败: {}",
                                    project_id, e
                                ));
                            } else {
                                exit_log::exit_log(&format!(
                                    "[autostart] 自启 node 服务 {} 成功",
                                    project_id
                                ));
                                let _ = h.emit("service-status-changed", node_id.clone());
                            }
                        }
                        Some(_) => {
                            exit_log::exit_log(&format!(
                                "[autostart] node 服务 {} 未安装，跳过自启",
                                project_id
                            ));
                        }
                        None => {
                            exit_log::exit_log(&format!(
                                "[autostart] node 服务 {} 不存在，跳过自启",
                                project_id
                            ));
                        }
                    }
                }

                // 2. SDK 后台服务自启 (MySQL / Redis / MongoDB / PostgreSQL / Nginx / FRPC / FRPS 等)
                //    注：RTSP 媒体服务已不再提供开机自启（设置入口与自启分支均已移除）。
                for svc_id in &auto_start_services {
                    if !runtime_tasks::is_enabled("sdk") {
                        continue;
                    }
                    // mihomo 已在上方单独处理；rtsp 保留跳过以防御历史残留配置；
                    // aggregate 与 node:<id> 也在上方单独处理，避免落入 SDK 服务的查找逻辑报「未找到」。
                    if svc_id == "mihomo"
                        || svc_id == "rtsp"
                        || svc_id == "aggregate"
                        || svc_id.starts_with("node:")
                    {
                        continue;
                    }
                    // 自动启动前先判断服务是否已开启：已在运行，或端口已被占用（无论是否本实例
                    // 进程），都视为"服务已开启/在跑"，跳过自启，避免"启动时才报错"。
                    let already_running = crate::commands::project::registry::find_by_id(svc_id)
                        .map(|def| {
                            let st = crate::commands::service::service_status_for_def(&def);
                            st.running || st.status.as_deref() == Some("port_conflict")
                        })
                        .unwrap_or(false);
                    if already_running {
                        exit_log::exit_log(&format!(
                            "[autostart] 服务 {} 已在运行/端口被占用，跳过自启",
                            svc_id
                        ));
                        continue;
                    }
                    exit_log::exit_log(&format!("[autostart] 正在自启 SDK 服务: {}", svc_id));
                    if let Err(e) = commands::service::start_service_inner(svc_id.clone(), None) {
                        exit_log::exit_log(&format!("[autostart] 自启服务 {} 失败: {}", svc_id, e));
                    } else {
                        exit_log::exit_log(&format!("[autostart] 自启服务 {} 成功", svc_id));
                        let _ = h.emit("service-status-changed", svc_id);
                    }
                }

                // 刷新托盘菜单：先使状态缓存失效，确保 rebuild 重新检测真实状态，
                // 避免命中 TTL 内的旧快照（如"跳过自启"前首屏的 stopped）导致托盘状态不更新。
                crate::commands::service::invalidate_service_status_cache();
                let _ = crate::tray::rebuild_tray_menu(&h);
            });

            // 初始化启动器数据库，并注册「唤起/隐藏主窗口」全局快捷键。
            // 注意：该快捷键只负责切换窗口显示状态，不拦截普通输入框按键。
            let _ = commands::launcher::db::init_db();
            // 剪贴板监控（启动器热键注册之后，便于复用其热键线程记录前台窗口）
            if let Err(error) = commands::clipboard::init_clipboard_state(app.handle()) {
                tracing::error!("剪贴板初始化失败: {error}");
            }
            // picky 启动同步：延迟数秒（等自启服务就绪、界面加载完成）后拉取云端一次，
            // 仅当已配置并启用云同步时执行，未配置则静默跳过。
            runtime_tasks::spawn_task("picky", "startup-sync", async move {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                commands::picky::picky_sync_if_enabled().await;
            });
            // Buddy 自动签到调度器（WorkBuddy / CodeBuddy CN 后台签到）
            commands::buddy::start_auto_checkin_scheduler(app.handle().clone());
            // 两平台同邮箱账号的倒计时一次性互相补齐（幂等，无缺失时不写文件）
            if runtime_tasks::is_enabled("buddy") {
                commands::buddy::backfill_expiry_times();
            }
            // Buddy 自动派旅行调度器（WorkBuddy 专属活动，随机时间派出 + 领积分）
            commands::buddy::start_auto_travel_scheduler(app.handle().clone());
            // 音乐播放器：后台巡查线程（播完自动切下一首）。
            // 必须放后端：窗口隐藏到托盘后前端定时器会被 WebView2 节流。
            commands::music::start_queue_watcher(app.handle().clone());
            // 统一注册：模块热键 + 独立热键 + 启动项/分类的全局快捷键。
            commands::launcher::commands::refresh_global_hotkeys(app.handle().clone());

            // 窗口在 tauri.conf.json 中设为 visible:false。
            // 带 `--minimized`（开机自启）时保持隐藏在托盘。
            // 普通启动：Windows 下交给 on_page_load（页面 Finished 后）再显示主窗口，
            // 以消除 WebView2 白底先绘制导致的闪屏（防 FOUC）；其余平台此处直接显示。
            let start_minimized = std::env::args().any(|a| a == "--minimized");
            #[cfg(not(target_os = "windows"))]
            if !start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    crate::tray::focus_main_window(&win);
                }
            }
            #[cfg(target_os = "windows")]
            if start_minimized {
                exit_log::exit_log("防 FOUC：--minimized 自启，主窗口保持隐藏");
            } else {
                exit_log::exit_log("防 FOUC：Windows 普通启动，等待主页面加载完成后显示主窗口");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    // 关闭主窗口时「隐藏」而非「销毁」。
                    // 历史（1.0.9 dc94e6d）曾改为 destroy() 以规避 WebView2 高负载
                    // 长时运行后白屏/无法退出的问题，但实测 destroy() 会破坏 Windows
                    // 托盘原生菜单的事件投递：主窗口销毁后 on_menu_event 不再触发，
                    // 表现为托盘菜单能弹出、点击却无响应（且重建窗口后仍不恢复）。
                    // 因此回退为 hide()，保留窗口对象，确保托盘菜单事件正常。
                    // 白屏问题的兜底：show_main_window 在检测到 WebView2 挂起时会
                    // 尝试 reload；如需彻底规避可后续引入「定期重建窗口」机制。
                    api.prevent_close();
                    exit_log::exit_log(
                        "CloseRequested: hide 主窗口（保留窗口对象，保证托盘菜单事件正常）",
                    );
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(app_commands::handler())
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { code, api, .. } = event {
                let quit = USER_QUIT_REQUESTED.load(Ordering::SeqCst);
                exit_log::exit_log(&format!(
                    "ExitRequested fired: code={:?} user_quit_requested={} prevent_exit={}",
                    code,
                    quit,
                    code.is_none() && !quit
                ));
                // 用户通过托盘「退出」主动请求时（已带退出码），放行并执行清理。
                // 仅当「无退出码且用户未主动请求退出」时拦截（即：仅关闭主窗口，
                // 意图是保留托盘常驻，而非退出整个应用）。
                if code.is_none() && !quit {
                    api.prevent_exit();
                    exit_log::exit_log("ExitRequested: 拦截退出（仅关主窗口，保留托盘）");
                } else {
                    // 关键修复：清理逻辑（停常驻代理、kill Mihomo 内核、清系统代理）
                    // 放到后台线程执行，绝不阻塞主退出路径。否则 set_sys_proxy 等
                    // 同步 shell 调用偶发卡死会导致进程永远走不到真正退出，表现为
                    // 「点了托盘退出但程序仍在」。后台线程跑清理，主线程直接强制退出。
                    // 退出清理：只关闭「需随应用退出」的服务（RTSP、mihomo，以及应用内
                    // Http server 随进程自然终止）。Launcher「启动」模块与 SDK 模块启动的
                    // 独立进程因使用 CREATE_BREAKAWAY_FROM_JOB 已与 AnyVersion 解耦，不会
                    // 被清理，退出后保持运行。
                    exit_log::exit_log("ExitRequested: 进入退出分支，启动清理线程 + 兜底强杀");
                    // 原生桌面图标在退出回调内同步恢复，避免事件循环返回或兜底强杀抢先导致未恢复。
                    commands::desktop::restore_native_icons_on_exit();
                    let app_handle = app.clone();
                    std::thread::spawn(move || {
                        exit_log::exit_log(
                            "cleanup thread: start (kill_on_exit / stop_all_rtsp / picky-sync)",
                        );
                        // 关键顺序：先关 mihomo 与 RTSP（同步快速操作，不依赖网络）。
                        // 原先放在最后的 mihomo 关闭会被托盘退出的 500ms 兜底强杀打断——
                        // 一旦前面的 picky 云同步卡在 S3 网络请求（block_on 内 timeout
                        // 对同步阻塞无法及时取消），cleanup 线程走不到 kill_on_exit，
                        // 进程就被 process::exit(0) 强杀，导致 mihomo 退出时未被关闭。
                        // 因此把「关 mihomo / 关 RTSP」提前，保证在兜底强杀前完成。
                        commands::mihomo::kill_on_exit(
                            &**app_handle.state::<commands::mihomo::MihomoState>(),
                        );
                        exit_log::exit_log("cleanup thread: kill_on_exit done");
                        // 先关 RTSP（内存 kill ffmpeg/mediamtx 子进程），再结束。
                        commands::rtsp_server::stop_all_rtsp_servers_inner(
                            &app_handle.state::<commands::rtsp_server::RtspServerState>(),
                        );
                        exit_log::exit_log("cleanup thread: stop_all_rtsp_servers done");
                        // 最后做 picky 云同步（可能慢/卡，超时 8 秒兜底；未配置/失败静默跳过）。
                        exit_log::exit_log("cleanup thread: picky exit sync...");
                        let _ = tauri::async_runtime::block_on(async {
                            if !runtime_tasks::is_enabled("picky") {
                                return;
                            }
                            let _ = tokio::time::timeout(
                                std::time::Duration::from_secs(8),
                                commands::picky::picky_sync_if_enabled(),
                            )
                            .await;
                        });
                        exit_log::exit_log("cleanup thread: picky exit sync done");
                        // 清理完成后再真正退出进程（比主线程 4s 兜底更早，保证不卡住用户）。
                        exit_log::exit_log("cleanup thread: all done, process::exit(0)");
                        std::process::exit(0);
                    });
                    // 兜底：清理线程若卡死（如 set_sys_proxy 同步 shell 卡顿），主线程在
                    // 足够宽限后强制退出，避免「点了退出但程序仍在」。
                    std::thread::spawn(|| {
                        std::thread::sleep(std::time::Duration::from_millis(4000));
                        exit_log::exit_log("force exit fallback: std::process::exit(0) now");
                        std::process::exit(0);
                    });
                }
            } else if let tauri::RunEvent::Exit = event {
                commands::desktop::restore_native_icons_on_exit();
            }
        });
}
