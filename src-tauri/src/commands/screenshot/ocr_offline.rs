//! 离线 OCR（PP-OCRv6 small + ONNX Runtime）：识别 bin/ocr 下的模型。
//!
//! 运行时从 `<data_dir>/bin/ocr/onnxruntime.dll` 动态加载 ONNX Runtime，
//! 模型缺失或推理失败由调用方回退到系统 OCR（`ocr.rs`）。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ort::session::Session;
use ort::value::Tensor;

use super::ocr::join_ocr_words;
use super::ocr_pp::{
    build_det_tensor, cls_content_width, decode_ctc, det_size, extract_boxes, order_boxes,
    rec_widths, sample_line, BgrImage,
};

pub const REQUIRED_FILES: &[&str] = &[
    "onnxruntime.dll",
    "onnxruntime_providers_shared.dll",
    "PP-OCRv6_det_small.onnx",
    "PP-OCRv6_rec_small.onnx",
    "ch_ppocr_mobile_v2.0_cls_mobile.onnx",
];

const DET_MODEL: &str = "PP-OCRv6_det_small.onnx";
const CLS_MODEL: &str = "ch_ppocr_mobile_v2.0_cls_mobile.onnx";
const REC_MODEL: &str = "PP-OCRv6_rec_small.onnx";
const REC_HEIGHT: usize = 48;
const CLS_WIDTH: usize = 192;
const CLS_THRESHOLD: f32 = 0.9;

pub fn default_dir() -> PathBuf {
    crate::commands::utils::get_bin_dir().join("ocr")
}

/// 校验 OCR 环境所需文件是否齐全且非空。
pub fn assets_ready(dir: &Path) -> bool {
    REQUIRED_FILES.iter().all(|name| {
        dir.join(name)
            .metadata()
            .map(|m| m.is_file() && m.len() > 0)
            .unwrap_or(false)
    })
}

struct OfflineOcr {
    det: Session,
    cls: Session,
    rec: Session,
    alphabet: Vec<String>,
}

static ENV_READY: OnceLock<()> = OnceLock::new();
static ENGINE: Mutex<Option<(PathBuf, OfflineOcr)>> = Mutex::new(None);

/// 初始化 ONNX Runtime 动态库（失败不缓存，安装好文件后可在同一进程重试）。
/// 调用方需持有 `ENGINE` 锁串行化。
fn ensure_runtime(dir: &Path) -> Result<(), String> {
    if ENV_READY.get().is_some() {
        return Ok(());
    }
    let dll = dir.join("onnxruntime.dll");
    if !dll.is_file() {
        return Err("未找到 onnxruntime.dll".to_string());
    }
    // 让同目录的 onnxruntime_providers_shared.dll 可被加载。
    let mut paths = vec![dir.to_path_buf()];
    if let Some(old) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&old));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        std::env::set_var("PATH", joined);
    }
    let committed = ort::init_from(&dll)
        .map_err(|e| format!("加载 onnxruntime.dll 失败: {e}"))?
        .commit();
    if !committed {
        return Err("ONNX Runtime 已由其他路径初始化".to_string());
    }
    let _ = ENV_READY.set(());
    Ok(())
}

impl OfflineOcr {
    fn load(dir: &Path) -> Result<Self, String> {
        let missing: Vec<&str> = REQUIRED_FILES
            .iter()
            .copied()
            .filter(|name| !dir.join(name).is_file())
            .collect();
        if !missing.is_empty() {
            return Err(format!("OCR 环境缺少文件: {}", missing.join("、")));
        }
        ensure_runtime(dir)?;
        let load_session = |name: &str| -> Result<Session, String> {
            Session::builder()
                .map_err(|e| format!("创建 OCR 会话选项失败: {e}"))?
                .commit_from_file(dir.join(name))
                .map_err(|e| format!("加载 OCR 模型 {name} 失败: {e}"))
        };
        let det = load_session(DET_MODEL)?;
        let cls = load_session(CLS_MODEL)?;
        let rec = load_session(REC_MODEL)?;
        let raw = rec
            .metadata()
            .map_err(|e| format!("读取识别模型元数据失败: {e}"))?
            .custom("character")
            .ok_or_else(|| "识别模型缺少 character 字典".to_string())?;
        let mut alphabet = vec![String::new()];
        for line in raw.lines() {
            alphabet.push(line.trim_end_matches('\r').to_string());
        }
        alphabet.push(" ".to_string());
        Ok(Self {
            det,
            cls,
            rec,
            alphabet,
        })
    }

    fn run_det(
        &mut self,
        image: &BgrImage,
        det_w: usize,
        det_h: usize,
    ) -> Result<(Vec<i64>, Vec<f32>), String> {
        let data = build_det_tensor(image, det_w, det_h);
        let input = Tensor::<f32>::from_array(([1usize, 3, det_h, det_w], data))
            .map_err(|e| format!("构建检测输入失败: {e}"))?;
        let outputs = self
            .det
            .run(ort::inputs![input])
            .map_err(|e| format!("检测模型推理失败: {e}"))?;
        let (shape, values) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("读取检测输出失败: {e}"))?;
        Ok((shape.iter().copied().collect(), values.to_vec()))
    }

    fn classify(&mut self, image: &BgrImage, patch: &super::ocr_pp::Patch) -> Result<bool, String> {
        let content = cls_content_width(patch);
        let data = sample_line(image, patch, REC_HEIGHT, CLS_WIDTH, content, false);
        let input = Tensor::<f32>::from_array(([1usize, 3, REC_HEIGHT, CLS_WIDTH], data))
            .map_err(|e| format!("构建方向分类输入失败: {e}"))?;
        let outputs = self
            .cls
            .run(ort::inputs![input])
            .map_err(|e| format!("方向分类推理失败: {e}"))?;
        let (shape, values) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("读取方向分类输出失败: {e}"))?;
        if shape.iter().product::<i64>() < 2 {
            return Err("方向分类输出维度异常".to_string());
        }
        let flipped = values[1] > values[0] && values[1] > CLS_THRESHOLD;
        Ok(flipped)
    }

    fn recognize_line(
        &mut self,
        image: &BgrImage,
        patch: &super::ocr_pp::Patch,
        flip: bool,
    ) -> Result<Option<String>, String> {
        let (width, content) = rec_widths(patch);
        let data = sample_line(image, patch, REC_HEIGHT, width, content, flip);
        let input = Tensor::<f32>::from_array(([1usize, 3, REC_HEIGHT, width], data))
            .map_err(|e| format!("构建识别输入失败: {e}"))?;
        let outputs = self
            .rec
            .run(ort::inputs![input])
            .map_err(|e| format!("识别模型推理失败: {e}"))?;
        let (shape, values) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("读取识别输出失败: {e}"))?;
        let shape: Vec<i64> = shape.iter().copied().collect();
        Ok(decode_ctc(values, &shape, &self.alphabet)?.map(|(text, _)| text))
    }

    fn recognize(&mut self, image: &BgrImage) -> Result<String, String> {
        let (det_w, det_h) = det_size(image.width, image.height);
        let (shape, prob) = self.run_det(image, det_w, det_h)?;
        if shape.len() != 4 || shape[0] != 1 || shape[1] != 1 {
            return Err(format!("检测输出形状异常: {shape:?}"));
        }
        let boxes = extract_boxes(&prob, det_w, det_h, image.width, image.height);
        let rows = order_boxes(boxes);
        let mut out_lines: Vec<String> = Vec::new();
        for row in rows {
            let mut texts: Vec<String> = Vec::new();
            for item in row {
                let flip = self.classify(image, &item.patch)?;
                if let Some(text) = self.recognize_line(image, &item.patch, flip)? {
                    texts.push(text);
                }
            }
            let line = join_ocr_words(&texts);
            if !line.is_empty() {
                out_lines.push(line);
            }
        }
        Ok(out_lines.join("\n"))
    }
}

/// 识别 PNG 图片字节（使用默认数据目录下的 bin/ocr 环境）。
pub fn recognize_png(png: &[u8]) -> Result<String, String> {
    recognize_png_with_dir(png, &default_dir())
}

/// 指定 OCR 环境目录识别 PNG 图片字节，返回按行拼接的文本。
pub fn recognize_png_with_dir(png: &[u8], dir: &Path) -> Result<String, String> {
    if !assets_ready(dir) {
        return Err(format!("OCR 环境未安装或文件不全: {}", dir.display()));
    }
    let img = image::load_from_memory(png)
        .map_err(|e| format!("解析图片失败: {e}"))?
        .to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let bgr = BgrImage::from_rgba(w, h, img.as_raw()).ok_or_else(|| "图片尺寸无效".to_string())?;
    let mut guard = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let reload = guard
        .as_ref()
        .map(|(loaded, _)| loaded != dir)
        .unwrap_or(true);
    if reload {
        *guard = Some((dir.to_path_buf(), OfflineOcr::load(dir)?));
    }
    match guard.as_mut() {
        Some((_, engine)) => engine.recognize(&bgr),
        None => Err("OCR 引擎未初始化".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_ready_requires_all_files() {
        let dir = std::env::temp_dir().join(format!("kira-ocr-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!assets_ready(&dir));
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        for (index, name) in REQUIRED_FILES.iter().enumerate() {
            std::fs::write(dir.join(name), b"x").unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(assets_ready(&dir), index + 1 == REQUIRED_FILES.len());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "需要本机安装 bin/ocr 与设置 KIRA_OCR_TEST_IMAGE"]
    fn recognizes_real_image_with_local_assets() {
        let image_path = std::env::var("KIRA_OCR_TEST_IMAGE").expect("KIRA_OCR_TEST_IMAGE");
        let dir = std::env::var("KIRA_OCR_TEST_DIR").expect("KIRA_OCR_TEST_DIR");
        let png = std::fs::read(image_path).expect("read image");
        let text = recognize_png_with_dir(&png, Path::new(&dir)).expect("ocr");
        eprintln!("[ocr] {text}");
        assert!(!text.trim().is_empty());
    }
}
