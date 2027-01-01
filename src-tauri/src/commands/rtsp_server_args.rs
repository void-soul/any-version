//! ffmpeg 推流参数拼装（纯函数，便于单测）。
//!
//! 抽成独立文件的原因：`rtsp_server.rs` 在 `scripts/large-file-baseline.json` 的
//! 存量白名单里（只许收缩），而参数拼装规则最容易回归，必须能单独单测（AUDIT-049）。
use super::{testsrc_audio_source, RtspConfig};
use std::path::Path;

/// 推流音频统一降混为立体声。
///
/// ffmpeg 的原生 `aac` 编码器只支持单声道/立体声：5.1/6 声道源若不带 `-ac`，
/// 会报 `Unsupported channel layout "6 channels"` →
/// `Error while opening encoder` → `Nothing was written into output file`，
/// 整个 RTSP 服务起不来。RTSP 客户端本身也只按立体声消费，这里固定降混。
const AUDIO_CHANNELS: &str = "2";

/// 拼装 ffmpeg 命令行参数。
///
/// `has_mediamtx` 决定推流目标写法：走 MediaMTX 时由 MediaMTX 监听端口，
/// 否则 ffmpeg 自己 `-rtsp_flags listen` 当服务端。
pub fn build_ffmpeg_args(
    config: &RtspConfig,
    has_mediamtx: bool,
    path_clean: &str,
) -> Result<Vec<String>, String> {
    let mut args: Vec<String> = Vec::new();
    // 测试画幅的音频滤镜（由所选音源类型决定），供第 4 节音频编码使用
    let mut testsrc_audio_af: Option<String> = None;

    // 1. 输入源定义与选项
    if config.source_type == "testsrc" {
        let res = config.resolution.as_deref().unwrap_or("");
        let size = if !res.is_empty() && res != "default" {
            res.to_string()
        } else {
            "1280x720".to_string()
        };
        let rate = config.fps.unwrap_or(30).max(1);
        args.extend(vec![
            "-re".to_string(),
            "-f".to_string(),
            "lavfi".to_string(),
            "-i".to_string(),
            format!("testsrc=size={}:rate={}", size, rate),
        ]);
        // 测试画幅没有音频输入设备，用 lavfi 合成测试音作为第二个输入，
        // 便于在没有麦克风的情况下验证音频链路（开启「包含音频」时生效）。
        if config.include_audio {
            let kind = config.test_audio_type.as_deref().unwrap_or("tone1000");
            let (audio_input, af) = testsrc_audio_source(kind);
            args.extend(audio_input);
            testsrc_audio_af = af;
        }
    } else if config.source_type == "camera" {
        let cam = config.camera_name.as_deref().unwrap_or("");
        if cam.is_empty() {
            return Err("请选择或输入摄像头设备名称".to_string());
        }

        args.extend(vec![
            "-f".to_string(),
            "dshow".to_string(),
            "-rtbufsize".to_string(),
            "100M".to_string(),
            "-i".to_string(),
            format!("video={}", cam),
        ]);

        let use_audio = config.include_audio
            && config
                .audio_device
                .as_ref()
                .map_or(false, |a| !a.trim().is_empty());

        if use_audio {
            let aud = config.audio_device.as_ref().unwrap().trim();
            args.extend(vec![
                "-f".to_string(),
                "dshow".to_string(),
                "-i".to_string(),
                format!("audio={}", aud),
            ]);
        }
    } else {
        // 文件源
        let file = config.file_path.as_deref().unwrap_or("");
        if file.is_empty() || !Path::new(file).exists() {
            return Err("视频文件不存在，请检查路径".to_string());
        }

        args.push("-re".to_string());

        if config.loop_file {
            args.extend(vec!["-stream_loop".to_string(), "-1".to_string()]);
        }

        args.extend(vec!["-i".to_string(), file.to_string()]);
    }

    // 2. 滤镜与帧率输出参数
    // 注意：流复制（gpu=copy）模式下 -vf 与 -c:v copy 冲突（ffmpeg 直接报错
    // "Filtering and streamcopy cannot be used together"），因此 copy 模式跳过缩放，
    // 分辨率由源流本身决定；其余模式（CPU/硬件编码）正常应用 scale。
    let gpu = config.gpu_accel.as_deref().unwrap_or("cpu");
    if gpu != "copy" {
        if let Some(ref res) = config.resolution {
            if !res.is_empty() && res != "default" {
                args.extend(vec![
                    "-vf".to_string(),
                    format!("scale={}", res.replace('x', ":")),
                ]);
            }
        }
    }

    if let Some(fps) = config.fps {
        if fps > 0 {
            args.extend(vec!["-r".to_string(), fps.to_string()]);
        }
    }

    // 3. 视频编码器与显卡/硬件加速
    let codec = config.video_codec.as_deref().unwrap_or("h264");
    let gop = config.gop.unwrap_or(15).max(1).to_string();

    if gpu == "copy" {
        args.extend(vec!["-c:v".to_string(), "copy".to_string()]);
    } else if gpu == "nvenc" {
        let v_encoder = if codec == "h265" {
            "hevc_nvenc"
        } else {
            "h264_nvenc"
        };
        args.extend(vec![
            "-c:v".to_string(),
            v_encoder.to_string(),
            "-preset".to_string(),
            "p1".to_string(),
            "-tune".to_string(),
            "ll".to_string(),
            "-g".to_string(),
            gop.clone(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
        ]);
    } else if gpu == "qsv" {
        let v_encoder = if codec == "h265" {
            "hevc_qsv"
        } else {
            "h264_qsv"
        };
        args.extend(vec![
            "-c:v".to_string(),
            v_encoder.to_string(),
            "-g".to_string(),
            gop.clone(),
            "-pix_fmt".to_string(),
            "nv12".to_string(),
        ]);
    } else if gpu == "amf" {
        let v_encoder = if codec == "h265" {
            "hevc_amf"
        } else {
            "h264_amf"
        };
        args.extend(vec![
            "-c:v".to_string(),
            v_encoder.to_string(),
            "-g".to_string(),
            gop.clone(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
        ]);
    } else {
        let v_encoder = if codec == "h265" {
            "libx265"
        } else {
            "libx264"
        };
        args.extend(vec![
            "-c:v".to_string(),
            v_encoder.to_string(),
            "-preset".to_string(),
            "ultrafast".to_string(),
            "-tune".to_string(),
            "zerolatency".to_string(),
            "-g".to_string(),
            gop.clone(),
            "-keyint_min".to_string(),
            gop.clone(),
            "-bf".to_string(),
            "0".to_string(),
            "-flags".to_string(),
            "+global_header".to_string(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
        ]);
    }

    // 码率控制（所有编码器通用，stream copy 除外）
    if gpu != "copy" {
        if let Some(mbps) = config.bitrate_mbps {
            if mbps > 0.0 {
                let kbps = (mbps * 1000.0) as u32;
                args.extend(vec!["-b:v".to_string(), format!("{}k", kbps)]);
            }
        }
    }

    // 4. 音频编码
    if config.include_audio {
        args.extend(vec![
            "-c:a".to_string(),
            "aac".to_string(),
            "-ar".to_string(),
            "44100".to_string(),
            // 固定降混为立体声：多声道源（如 5.1）不加 -ac 会让 aac 编码器打开失败
            "-ac".to_string(),
            AUDIO_CHANNELS.to_string(),
        ]);
        // 测试画幅：按所选音源类型应用音量衰减 / 滴声门控滤镜
        if let Some(af) = testsrc_audio_af {
            args.extend(vec!["-af".to_string(), af]);
        }
    } else {
        args.push("-an".to_string());
    }

    // 5. RTSP 目标推流地址
    let transport = config.transport.as_deref().unwrap_or("tcp");

    if has_mediamtx {
        let rtsp_target = format!("rtsp://127.0.0.1:{}/{}", config.port, path_clean);
        args.extend(vec![
            "-f".to_string(),
            "rtsp".to_string(),
            "-rtsp_transport".to_string(),
            transport.to_string(),
            rtsp_target,
        ]);
    } else {
        let bind_host = if config.allow_lan {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        };
        let rtsp_target = format!("rtsp://{}:{}/{}", bind_host, config.port, path_clean);
        args.extend(vec![
            "-f".to_string(),
            "rtsp".to_string(),
            "-rtsp_transport".to_string(),
            transport.to_string(),
            "-rtsp_flags".to_string(),
            "listen".to_string(),
            rtsp_target,
        ]);
    }

    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用测试二进制自身路径当「存在的视频文件」：只校验路径存在性，不解析内容。
    fn existing_file() -> String {
        std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "Cargo.toml".to_string())
    }

    fn base_config() -> RtspConfig {
        RtspConfig {
            id: None,
            source_type: "file".to_string(),
            camera_name: None,
            file_path: Some(existing_file()),
            port: 8554,
            path_name: "live".to_string(),
            allow_lan: false,
            loop_file: true,
            include_audio: false,
            audio_device: None,
            test_audio_type: None,
            resolution: Some("default".to_string()),
            fps: Some(30),
            bitrate_mbps: Some(0.0),
            gop: Some(15),
            transport: Some("tcp".to_string()),
            video_codec: Some("h264".to_string()),
            gpu_accel: Some("cpu".to_string()),
        }
    }

    fn has(args: &[String], flag: &str) -> bool {
        args.iter().any(|a| a == flag)
    }

    fn value_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(|s| s.as_str())
    }

    #[test]
    fn audio_encoding_downmixes_to_stereo_for_multichannel_sources() {
        let mut config = base_config();
        config.include_audio = true;
        let args = build_ffmpeg_args(&config, true, "live").expect("参数拼装应成功");
        assert_eq!(value_after(&args, "-c:a"), Some("aac"));
        // 缺 -ac 时 5.1 源会报 Unsupported channel layout 并让推流整体失败
        assert_eq!(value_after(&args, "-ac"), Some("2"));
    }

    #[test]
    fn disabled_audio_drops_the_audio_stream_entirely() {
        let config = base_config();
        let args = build_ffmpeg_args(&config, true, "live").expect("参数拼装应成功");
        assert!(has(&args, "-an"));
        assert!(!has(&args, "-c:a"));
        assert!(!has(&args, "-ac"));
    }

    #[test]
    fn cpu_encoder_keeps_yuv420p_and_default_resolution_adds_no_scale() {
        let config = base_config();
        let args = build_ffmpeg_args(&config, true, "live").expect("参数拼装应成功");
        assert_eq!(value_after(&args, "-c:v"), Some("libx264"));
        assert_eq!(value_after(&args, "-pix_fmt"), Some("yuv420p"));
        assert!(!has(&args, "-vf"));
        assert!(!has(&args, "-b:v"));
    }

    #[test]
    fn stream_copy_skips_filters_and_pixel_format() {
        let mut config = base_config();
        config.gpu_accel = Some("copy".to_string());
        config.resolution = Some("1280x720".to_string());
        let args = build_ffmpeg_args(&config, true, "live").expect("参数拼装应成功");
        assert_eq!(value_after(&args, "-c:v"), Some("copy"));
        assert!(!has(&args, "-vf"));
        assert!(!has(&args, "-pix_fmt"));
    }

    #[test]
    fn mediamtx_mode_pushes_to_the_broker_while_plain_mode_listens() {
        let config = base_config();
        let with_mtx = build_ffmpeg_args(&config, true, "live").expect("参数拼装应成功");
        assert!(!has(&with_mtx, "-rtsp_flags"));
        assert!(with_mtx
            .last()
            .map(|target| target.starts_with("rtsp://127.0.0.1:8554/"))
            .unwrap_or(false));

        let without_mtx = build_ffmpeg_args(&config, false, "live").expect("参数拼装应成功");
        assert_eq!(value_after(&without_mtx, "-rtsp_flags"), Some("listen"));
    }

    #[test]
    fn missing_file_or_camera_is_rejected_before_spawning_ffmpeg() {
        let mut missing_file = base_config();
        missing_file.file_path = Some("D:\\definitely-missing-video.mp4".to_string());
        assert!(build_ffmpeg_args(&missing_file, true, "live").is_err());

        let mut camera = base_config();
        camera.source_type = "camera".to_string();
        camera.file_path = None;
        camera.camera_name = None;
        assert!(build_ffmpeg_args(&camera, true, "live").is_err());
    }
}
