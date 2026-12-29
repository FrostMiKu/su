use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use chrono::Datelike;

use crate::model::{
    Block, format_journal_day, format_time_hm, now_millis, today_journal_day,
};
use crate::parser::split_markdown_into_block_sources;
use crate::refactor::RefactorError;
use crate::storage::{SuStorage, row_to_block};

impl SuStorage {
    /// Export all pages as clean Markdown files (`journals/YYYY-MM-DD.md` and `pages/<name>.md`).
    pub fn export_markdown(&self, output_dir: &Path) -> Result<(usize, usize), RefactorError> {
        let journals_dir = output_dir.join("journals");
        let pages_dir = output_dir.join("pages");
        fs::create_dir_all(&journals_dir)?;
        fs::create_dir_all(&pages_dir)?;

        let mut stmt = self.conn.prepare(
            "SELECT b.id, b.page_id, p.name, p.journal_day, b.created_at, b.updated_at, b.content
             FROM blocks b
             INNER JOIN pages p ON p.id = b.page_id
             ORDER BY p.name ASC, b.sort_order ASC, b.created_at ASC, b.id ASC",
        )?;
        let blocks: Vec<Block> = stmt
            .query_map([], row_to_block)?
            .collect::<Result<Vec<_>, _>>()?;

        let mut by_page: BTreeMap<(Option<i32>, String), Vec<Block>> = BTreeMap::new();
        for blk in blocks {
            by_page
                .entry((blk.page_journal_day, blk.page_name.clone()))
                .or_default()
                .push(blk);
        }

        let mut all_journal_bases_lower: HashSet<String> = HashSet::new();
        let mut all_page_bases_lower: HashSet<String> = HashSet::new();
        for (journal_day, page_name) in by_page.keys() {
            let base_lower = encode_export_filename(page_name).to_lowercase();
            if journal_day.is_some() {
                all_journal_bases_lower.insert(base_lower);
            } else {
                all_page_bases_lower.insert(base_lower);
            }
        }

        let mut used_journal_stems: HashSet<String> = HashSet::new();
        let mut used_page_stems: HashSet<String> = HashSet::new();
        let mut file_count = 0usize;
        let mut block_count = 0usize;
        for ((journal_day, page_name), page_blocks) in by_page {
            let mut md = format!("# {page_name}\n\n");
            for blk in &page_blocks {
                block_count += 1;
                if journal_day.is_some() {
                    md.push_str(&format!("## {}\n\n", format_time_hm(blk.created_at)));
                }
                md.push_str(blk.content.trim_end());
                md.push_str("\n\n");
            }
            let base_name = encode_export_filename(&page_name);
            let path = if journal_day.is_some() {
                let stem = allocate_export_stem(
                    &base_name,
                    &mut used_journal_stems,
                    &all_journal_bases_lower,
                );
                journals_dir.join(format!("{stem}.md"))
            } else {
                let stem = allocate_export_stem(
                    &base_name,
                    &mut used_page_stems,
                    &all_page_bases_lower,
                );
                pages_dir.join(format!("{stem}.md"))
            };
            fs::write(path, md)?;
            file_count += 1;
        }

        Ok((file_count, block_count))
    }

    /// Seed rich Chinese demo data showcasing unified Pages, cross-date backlinks (e.g. linking
    /// to a future date page), standalone topic pages, multi-level tags, code blocks, and tasks.
    pub fn seed_demo_data(&mut self) -> Result<usize, RefactorError> {
        let today = today_journal_day();
        let yesterday = shift_journal_day(today, -1);
        let two_days_ago = shift_journal_day(today, -2);
        let two_days_later = shift_journal_day(today, 2);
        let last_year_today = today - 10000;
        let now = now_millis();

        let today_name = format_journal_day(today);
        let yesterday_name = format_journal_day(yesterday);
        let two_days_ago_name = format_journal_day(two_days_ago);
        let future_name = format_journal_day(two_days_later);
        let last_year_name = format_journal_day(last_year_today);

        let demo_blocks: Vec<(String, i64, String)> = vec![
            (
                today_name.clone(),
                now - 3 * 3600 * 1000,
                format!(
                    "早上沿着河边完成 5 公里 [[跑步]]，微风很舒服。#情绪/平静 #健康/运动\n\n- [ ] 记得在 [[{future_name}]] 之前把新架构方案发给 [[老王|王哥]]"
                ),
            ),
            (
                today_name.clone(),
                now - 2 * 3600 * 1000,
                "上午和 [[老王|王哥]] 过了一遍「溯」的统一页面与双向链接设计，确认所有日记与主题都是 **Page + Block**。#工作/架构\n\n```rust\n#[model]\nstruct PageView {}\n```\n参考文档：https://mirui.rs/#demos".to_string(),
            ),
            (
                today_name,
                now - 40 * 60 * 1000,
                "下午读完《瓦尔登湖》第三章，记下几句关于独处的摘录。#阅读/笔记\n\n另外提醒自己周末约老王一起吃顿饭，聊聊明年计划。".to_string(),
            ),
            (
                yesterday_name,
                now - 28 * 3600 * 1000,
                format!(
                    "昨晚梳理完统一页面模型，准备在 [[{today_name_ref}]] 落地验证双向链接效果。#工作/研发 #情绪/充实",
                    today_name_ref = format_journal_day(today)
                ),
            ),
            (
                two_days_ago_name,
                now - 52 * 3600 * 1000,
                "雨后公园空气特别好，和 [[林溪]] 聊了很久关于本地优先软件的长期主义。#朋友 #情绪/平静\n\n晚上早睡前又做了二十分钟拉伸 #跑步".to_string(),
            ),
            (
                last_year_name,
                now - 365 * 24 * 3600 * 1000,
                "去年今天也在年底复盘，当时写下愿望：做一个真正轻量、毫秒级启动、能陪伴自己十年的纯 Rust 笔记工具。[[老王]] 还说如果做出来他一定第一个用。#复盘 #情绪/期待".to_string(),
            ),
            (
                "老王".to_string(),
                now - 24 * 3600 * 1000,
                "大学室友兼技术搭子，常一起讨论 Rust 与本地优先产品设计。\n\n- [ ] 约一顿周末火锅 #朋友".to_string(),
            ),
        ];

        let mut total_blocks = 0usize;
        for (page_name, ts, doc) in &demo_blocks {
            let chunks = split_markdown_into_block_sources(doc);
            for (idx, chunk) in chunks.into_iter().enumerate() {
                self.create_block_with_ts(page_name, &chunk, *ts + idx as i64)?;
                total_blocks += 1;
            }
        }

        if let Some(page) = self.find_page_by_name("老王")? {
            self.update_page_meta(page.id, true, &["王哥".to_string()])?;
        }

        Ok(total_blocks)
    }
}

fn allocate_export_stem(
    base: &str,
    used_lower: &mut HashSet<String>,
    all_bases_lower: &HashSet<String>,
) -> String {
    let base_lower = base.to_lowercase();
    if used_lower.insert(base_lower) {
        return base.to_string();
    }
    let mut suffix = 2usize;
    loop {
        let candidate = format!("{base}-{suffix}");
        let cand_lower = candidate.to_lowercase();
        if !used_lower.contains(&cand_lower) && !all_bases_lower.contains(&cand_lower) {
            used_lower.insert(cand_lower);
            return candidate;
        }
        suffix += 1;
    }
}

fn encode_export_filename(page_name: &str) -> String {
    let mut encoded = String::with_capacity(page_name.len());
    for (idx, ch) in page_name.char_indices() {
        let needs_encode = matches!(
            ch,
            '%' | '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
        ) || ch.is_control()
            || (idx == 0 && ch == '.');
        if needs_encode {
            let mut buf = [0u8; 4];
            for byte in ch.encode_utf8(&mut buf).as_bytes() {
                encoded.push_str(&format!("%{byte:02X}"));
            }
        } else {
            encoded.push(ch);
        }
    }
    encoded
}

fn shift_journal_day(day: i32, delta_days: i64) -> i32 {
    let y = day / 10000;
    let m = ((day / 100) % 100) as u32;
    let d = (day % 100) as u32;
    if let Some(nd) = chrono::NaiveDate::from_ymd_opt(y, m, d) {
        if let Some(shifted) = nd.checked_add_signed(chrono::Duration::days(delta_days)) {
            return shifted.year() * 10000
                + (shifted.month() as i32) * 100
                + (shifted.day() as i32);
        }
    }
    day
}
