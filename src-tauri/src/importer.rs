//! 自由导入：只把文件转换成文本，语义判断统一交给后端智能体。
//!
//! 成绩表支持 xlsx / xls / ods / csv，输出二维网格；普通文档支持
//! pdf / docx / txt / md，输出纯文本。这里不创建档案，也不保存附件。

use calamine::{open_workbook_auto_from_rs, Data, Reader};
use quick_xml::{events::Event, Reader as XmlReader};
use std::io::Cursor;

/// 单个导入文件的大小上限，避免 JSON 字节数组占用过多内存。
pub const DOCUMENT_MAX_BYTES: usize = 16 * 1024 * 1024;
/// 发给模型的文本上限；按字符截断，不切断 UTF-8 编码。
pub const DOCUMENT_MAX_CHARS: usize = 40_000;

/// 解析 PDF、DOCX 或 UTF-8 文本，供 AI 提取成果与证明信息。
pub fn parse_document(file_name: &str, data: &[u8]) -> Result<String, String> {
    if data.len() > DOCUMENT_MAX_BYTES {
        return Err("文件超过 16MB，请压缩或拆分后再试".into());
    }
    if data.is_empty() {
        return Err("文件为空，没有可提取的内容".into());
    }
    let extension = std::path::Path::new(file_name)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_lowercase)
        .ok_or_else(|| "无法识别文件类型，请上传 PDF、DOCX、TXT 或 MD".to_string())?;

    let text = match extension.as_str() {
        "pdf" => {
            let text = pdf_extract::extract_text_from_mem(data)
                .map_err(|error| format!("读取 PDF 失败：{error}"))?;
            if text.trim().is_empty() {
                return Err("PDF 中没有可提取的文字，可能是扫描件；请先做 OCR 后重试".into());
            }
            text
        }
        "docx" => parse_docx(data)?,
        "txt" | "md" => String::from_utf8(data.to_vec())
            .map_err(|_| "文本文件不是 UTF-8 编码，请另存为 UTF-8 后重试".to_string())?,
        "doc" => return Err("暂不支持旧版 .doc，请另存为 .docx 后重试".into()),
        _ => return Err("文档格式不支持；可上传 PDF、DOCX、TXT 或 MD".into()),
    };
    let text = text.trim();
    if text.is_empty() {
        return Err("文档中没有可提取的文字".into());
    }
    Ok(text.chars().take(DOCUMENT_MAX_CHARS).collect())
}

/// 从 DOCX 主文档中提取 `<w:t>` 文本，段落之间补换行。
fn parse_docx(data: &[u8]) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data))
        .map_err(|error| format!("DOCX 文件损坏或格式无效：{error}"))?;
    let mut document = archive
        .by_name("word/document.xml")
        .map_err(|_| "DOCX 中缺少 word/document.xml，无法读取正文".to_string())?;
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut document, &mut xml)
        .map_err(|error| format!("读取 DOCX 正文失败：{error}"))?;
    let mut reader = XmlReader::from_str(&xml);
    reader.config_mut().trim_text(false);
    let mut output = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) if event.local_name().as_ref() == "p" => {
                if !output.is_empty() && !output.ends_with('\n') {
                    output.push('\n');
                }
            }
            Ok(Event::Text(event)) => output.push_str(event.as_ref()),
            // quick-xml 0.42 将实体引用拆成独立事件；保留正文中的预定义字符。
            Ok(Event::GeneralRef(event)) => match event.as_ref() {
                "amp" => output.push('&'),
                "lt" => output.push('<'),
                "gt" => output.push('>'),
                "quot" => output.push('"'),
                "apos" => output.push('\''),
                other => {
                    output.push('&');
                    output.push_str(other);
                    output.push(';');
                }
            },
            Ok(Event::Eof) => break,
            Err(error) => return Err(format!("解析 DOCX 正文失败：{error}")),
            _ => {}
        }
    }
    Ok(output)
}

/// 解析 Excel 文件字节流，返回第一张工作表的二维字符串网格。
pub fn parse_excel(data: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let cursor = Cursor::new(data);
    match open_workbook_auto_from_rs(cursor) {
        Ok(mut workbook) => {
            let range = workbook
                .worksheet_range_at(0)
                .ok_or_else(|| "表格里没有工作表".to_string())?
                .map_err(|error| format!("读取工作表失败：{error}"))?;
            let grid: Vec<Vec<String>> = range
                .rows()
                .map(|row| row.iter().map(cell_to_string).collect())
                .collect();
            if grid.is_empty() {
                return Err("工作表为空，没有可导入的数据".to_string());
            }
            Ok(grid)
        }
        Err(_) => parse_csv(data),
    }
}

/// CSV 回退解析：UTF-8 文本按行 / 逗号切分（处理 BOM 与简单引号）。
fn parse_csv(data: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let text = String::from_utf8_lossy(data);
    let text = text.trim_start_matches('\u{feff}');
    let grid: Vec<Vec<String>> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| split_csv_line(line))
        .collect();
    if grid.is_empty() {
        return Err("无法解析表格文件（支持 xlsx / xls / ods / csv）".to_string());
    }
    Ok(grid)
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in line.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                cells.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    cells.push(current.trim().to_string());
    cells
}

/// 数字、日期等单元格统一转成 AI 可阅读的文本。
fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(value) => value.trim().to_string(),
        Data::Float(value) if value.fract() == 0.0 => format!("{}", *value as i64),
        Data::Float(value) => format!("{value}"),
        Data::Int(value) => value.to_string(),
        Data::Bool(value) => value.to_string(),
        Data::DateTime(value) => value.to_string(),
        Data::DateTimeIso(value) | Data::DurationIso(value) => value.clone(),
        Data::Error(error) => format!("#{error:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn docx_with_text(text: &str) -> Vec<u8> {
        let cursor = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(cursor);
        writer
            .start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        write!(
            writer,
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="urn:test"><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:body></w:document>"#
        )
        .unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn parses_utf8_text_and_docx() {
        assert_eq!(
            parse_document("通知.txt", "CET-6：532 分".as_bytes()).unwrap(),
            "CET-6：532 分"
        );
        let docx = docx_with_text("数学建模省一 &amp; 优秀论文");
        assert_eq!(
            parse_document("获奖证明.docx", &docx).unwrap(),
            "数学建模省一 & 优秀论文"
        );
    }

    #[test]
    fn rejects_unsupported_and_empty_documents() {
        assert!(parse_document("旧材料.doc", b"legacy")
            .unwrap_err()
            .contains(".docx"));
        assert!(parse_document("空文本.txt", b"").is_err());
        assert!(parse_document("无扩展名", b"text").is_err());
    }

    #[test]
    fn truncates_without_splitting_utf8() {
        let input = "奖".repeat(DOCUMENT_MAX_CHARS + 10);
        let output = parse_document("长文本.md", input.as_bytes()).unwrap();
        assert_eq!(output.chars().count(), DOCUMENT_MAX_CHARS);
        assert!(std::str::from_utf8(output.as_bytes()).is_ok());
    }
}
