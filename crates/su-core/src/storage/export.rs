use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use chrono::Datelike;

use crate::model::{
    Block, format_journal_day, format_time_hm, now_millis, today_journal_day,
};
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

    /// Seed a user-facing interactive tutorial workspace demonstrating `#TODO` project
    /// management, cross-date schedule reminders (past journal linking to today and today
    /// linking to a future date), aliases, sub-path pages, nested lists, and unlinked mentions.
    pub fn seed_demo_data(&mut self) -> Result<usize, RefactorError> {
        let today = today_journal_day();
        let yesterday = shift_journal_day(today, -1);
        let three_days_ago = shift_journal_day(today, -3);
        let three_days_later = shift_journal_day(today, 3);
        let now = now_millis();

        let today_name = format_journal_day(today);
        let yesterday_name = format_journal_day(yesterday);
        let three_days_ago_name = format_journal_day(three_days_ago);
        let future_name = format_journal_day(three_days_later);

        let tutorial_blocks: Vec<(String, i64, String)> = vec![
            // Today's journal: welcome + #TODO workflow + future schedule reminder
            (
                today_name.clone(),
                now - 3 * 3600 * 1000,
                "# 欢迎使用「溯」".to_string(),
            ),
            (
                today_name.clone(),
                now - 3 * 3600 * 1000 + 10,
                "在「溯」中，日记、主题与标签都是彼此相连的页面。点击 [[快速上手|使用指南]] 查看完整玩法，或点击任意段落直接编辑。".to_string(),
            ),
            (
                today_name.clone(),
                now - 2 * 3600 * 1000,
                "用 #TODO 随手记录待办，再通过左侧置顶的 [[TODO]] 统一查看分散在各天与各项目中的任务：".to_string(),
            ),
            (
                today_name.clone(),
                now - 2 * 3600 * 1000 + 10,
                "- [ ] 打开左侧置顶的 [[TODO]]，查看跨日期汇总的全部待办 #TODO\n- [ ] 推进 [[项目/产品发布|发布计划]] 的初稿评审，同步里程碑 #TODO #项目/产品发布\n- [x] 点击左侧方框可直接切换任务完成状态".to_string(),
            ),
            (
                today_name.clone(),
                now - 45 * 60 * 1000,
                format!(
                    "给未来的自己留一条日程提醒：记得在 [[{future_name}]] 复盘本周进度，并更新 [[阅读清单]]。到那天打开日记时，这条记录会自动汇总在当天的反向链接里。"
                ),
            ),
            (
                today_name.clone(),
                now - 30 * 60 * 1000,
                "> 试试看：点击下方「继续写作…」开始新的一行，输入 [[ 或 # 触发页面补全；在列表中按 Tab / Shift+Tab 调整层级。".to_string(),
            ),
            // Yesterday's journal: past journal linking to TODAY for schedule reminders + nested ordered list
            (
                yesterday_name.clone(),
                now - 28 * 3600 * 1000,
                format!(
                    "日程提醒：[[{today_name}]] 上午 10:00 评审 [[项目/产品发布]] 的阶段目标，提前核对关键待办。#TODO"
                ),
            ),
            (
                yesterday_name.clone(),
                now - 28 * 3600 * 1000 + 10,
                "梳理 [[项目/产品发布]] 的推进步骤（点击进入编辑后可体验 Tab / Shift+Tab 缩进与自动编号）：".to_string(),
            ),
            (
                yesterday_name.clone(),
                now - 28 * 3600 * 1000 + 20,
                "1. 明确版本范围与上线时间\n   1. 整理首批体验用户最关心的核心场景\n   2. 完成一页清晰的使用说明\n2. 收集反馈并规划下一轮优化 #TODO".to_string(),
            ),
            (
                yesterday_name,
                now - 27 * 3600 * 1000,
                format!(
                    "小技巧：点击今天（[[{today_name}]]）的日期标题进入详情页，上面这条来自昨天的提醒会自动出现在今天的反向链接中。"
                ),
            ),
            // Three days ago: additional #TODO + unlinked mention of 阅读清单
            (
                three_days_ago_name.clone(),
                now - 76 * 3600 * 1000,
                "- [ ] 整理一份本季度 [[阅读清单]]，挑出最值得精读的三本书 #TODO".to_string(),
            ),
            (
                three_days_ago_name,
                now - 75 * 3600 * 1000,
                "晚上翻了几页随笔，回头把摘录和书评补充到阅读清单里。".to_string(),
            ),
            // Standalone tutorial guide page (pinned)
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000,
                "欢迎来到「溯」的入门指南。你可以自由编辑、勾选任务或点击蓝色链接跳转；体验完成后，可在 **设置 → 数据与导出** 中点击「清空全部数据」，随时回到空白工作区正式开始记录。".to_string(),
            ),
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000 + 10,
                "## 1. 一切都是页面".to_string(),
            ),
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000 + 20,
                "- 每日日记、主题页面与标签完全互通，随时在日记里随手记录，再通过链接自然沉淀\n- `[[TODO]]` 与 `#TODO` 指向同一个页面，按习惯任选其一即可\n- 使用 `[[页面名|显示名]]` 可在正文中显示更自然的称呼，例如 [[项目/产品发布|发布计划]]".to_string(),
            ),
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000 + 30,
                "## 2. 用 #TODO 组织项目与待办".to_string(),
            ),
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000 + 40,
                "- 在任意日记或项目页里加上 #TODO，所有待办会自动汇总到 [[TODO]] 的反向链接中\n- 用斜杠命名子页面（如 [[项目/产品发布]]），它们会自动聚合到上级页面 [[项目]] 下".to_string(),
            ),
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000 + 50,
                "## 3. 跨日期日程提醒".to_string(),
            ),
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000 + 60,
                format!(
                    "- 在今天写下未来日期双链（如 [[{future_name}]]），到那天打开该日期页面即可看到提醒\n- 现在点击今天的日期标题进入 [[{today_name}]]，就能看到昨天留给今天的日程提醒"
                ),
            ),
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000 + 70,
                "## 4. 顺手的编辑与管理".to_string(),
            ),
            (
                "快速上手".to_string(),
                now - 24 * 3600 * 1000 + 80,
                "- 列表中按 **Tab** / **Shift+Tab** 调整缩进，有序列表会自动按层级重排编号\n- 在左侧边栏或「全部页面」中**右键**任意页面，可快速置顶、管理别名与重命名，或删除页面".to_string(),
            ),
            // Standalone TODO hub page (pinned)
            (
                "TODO".to_string(),
                now - 23 * 3600 * 1000,
                "所有标记了 #TODO 或 [[TODO]] 的记录都会自动汇聚到下方的「反向链接」中，跨日期与跨项目的待办一目了然。".to_string(),
            ),
            (
                "TODO".to_string(),
                now - 23 * 3600 * 1000 + 10,
                "建议保持本页置顶在左侧边栏，随时回来查看进度并直接勾选完成状态。".to_string(),
            ),
            // Parent & child project pages
            (
                "项目".to_string(),
                now - 22 * 3600 * 1000,
                "以「项目/名称」格式命名页面（例如 [[项目/产品发布]]），即可在这里集中浏览同一主题下的全部子层级页面。".to_string(),
            ),
            (
                "项目/产品发布".to_string(),
                now - 21 * 3600 * 1000,
                "把分散在每天日记里的会议结论、灵感与待办，通过 [[项目/产品发布]] 或 #项目/产品发布 自动汇总到同一处。".to_string(),
            ),
            (
                "项目/产品发布".to_string(),
                now - 21 * 3600 * 1000 + 10,
                format!(
                    "- [ ] 核对核心功能清单与交互细节 #TODO\n- [ ] 在 [[{future_name}]] 前完成发布前验收"
                ),
            ),
            // Reading list page (demonstrates linked backlinks + unlinked mention discovery)
            (
                "阅读清单".to_string(),
                now - 20 * 3600 * 1000,
                "这里记录想读的书目与书摘。页面下方会自动汇总已链接的笔记，并提示其他日记中直接提到「阅读清单」的段落，点击即可一键转为链接。".to_string(),
            ),
        ];

        let mut total_blocks = 0usize;
        for (page_name, ts, content) in &tutorial_blocks {
            self.create_block_with_ts(page_name, content, *ts)?;
            total_blocks += 1;
        }

        if let Some(page) = self.find_page_by_name("快速上手")? {
            self.update_page_meta(page.id, true, &["使用指南".to_string()])?;
        }
        if let Some(page) = self.find_page_by_name("TODO")? {
            self.update_page_meta(page.id, true, &["待办".to_string()])?;
        }
        if let Some(page) = self.find_page_by_name("项目/产品发布")? {
            self.update_page_meta(page.id, false, &["发布计划".to_string()])?;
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
