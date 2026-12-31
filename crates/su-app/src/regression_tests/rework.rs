use std::time::Duration;

use mirui::prelude::*;
use su_core::model::{CoreCmd, CoreEvent, RefactorAction};
use su_core::storage::SuStorage;

use crate::bridge::{apply_core_event, open_page};
use crate::models::Route;

use super::{HeadlessHarness, make_page_view};

/// Defect 9 (P1):
/// When page 甲 carries alias 乙 and 乙 also has its own canonical page, a late `PageLoaded`
/// for 甲 must NEVER overwrite the currently shown 乙 page (nor populate route 乙 before 乙 loads).
#[test]
fn late_page_loaded_for_page_with_colliding_alias_cannot_overwrite_canonical_page() {
    let mut h = HeadlessHarness::new(false);

    // Seed real SQLite pages: 甲 (with alias 乙) and 乙 (its own canonical page)
    {
        let mut storage = SuStorage::open(&h.db_path).expect("open db");
        storage.create_block("甲", "甲的正文").unwrap();
        storage.create_block("乙", "乙的正文").unwrap();
        let page_a = storage.find_page_by_name("甲").unwrap().unwrap();
        storage
            .update_page_meta(page_a.id, false, &["乙".to_string()])
            .unwrap();
    }

    let real_view_a = SuStorage::open(&h.db_path)
        .unwrap()
        .load_page_view("甲")
        .unwrap();
    assert!(
        real_view_a.shadowed_aliases.iter().any(|s| s == "乙"),
        "real load_page_view(甲) must mark 乙 as a shadowed alias"
    );

    // Case 1: Route is 乙, active_page is not loaded yet; late real PageLoaded(甲) must be rejected
    let _ = h.nav.push(Route::Page("乙".to_string()));
    apply_core_event(
        CoreEvent::PageLoaded(real_view_a.clone()),
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert!(
        h.state.active_page().is_none(),
        "late PageLoaded(甲) must not populate route 乙 when 乙 is a canonical page"
    );

    // Case 2: Load real 乙 via worker, then deliver a late PageLoaded(甲) (both real and synthetic)
    h.bus.send(CoreCmd::LoadPage {
        page_name: "乙".to_string(),
    });
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.active_page().is_some_and(|p| p.page.name == "乙")
        }),
        "canonical page 乙 must load"
    );

    apply_core_event(
        CoreEvent::PageLoaded(real_view_a),
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert_eq!(
        h.state.active_page().map(|p| p.page.name),
        Some("乙".to_string()),
        "late real PageLoaded(甲) must never overwrite canonical 乙"
    );

    // Even a synthetic PageViewData without shadowed_aliases must not overwrite canonical 乙
    apply_core_event(
        CoreEvent::PageLoaded(make_page_view("甲", vec!["乙"])),
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert_eq!(
        h.state.active_page().map(|p| p.page.name),
        Some("乙".to_string()),
        "alias-matched PageLoaded must never overwrite an already shown canonical page"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Defect 10 (P1):
/// Renaming a page with `keep_old_as_alias = false` redirects the active route to the new name,
/// and reloading the now-deleted old name never leaves a bogus active page with ID 0 — it clears
/// `active_page` and exposes a clean not-found/empty state instead.
#[test]
fn rename_without_alias_and_reloading_old_name_avoids_id_zero_page() {
    let mut h = HeadlessHarness::new(false);

    let page_id = {
        let mut storage = SuStorage::open(&h.db_path).expect("open db");
        storage.create_block("旧页面", "旧页面里的正文").unwrap();
        storage.find_page_by_name("旧页面").unwrap().unwrap().id
    };

    // Open 旧页面
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "旧页面".to_string());
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state
                .active_page()
                .is_some_and(|p| p.page.id == page_id && p.page.name == "旧页面")
        }),
        "旧页面 must load initially with valid id"
    );

    // Rename 旧页面 -> 新页面 with keep_old_as_alias = false
    h.bus.send(CoreCmd::ExecuteRefactor {
        action: RefactorAction::Rename {
            page_id,
            new_name: "新页面".to_string(),
            cascade_children: false,
            keep_old_as_alias: false,
        },
    });
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.nav.top() == Some(Route::Page("新页面".to_string()))
                && h.state
                    .active_page()
                    .is_some_and(|p| p.page.id == page_id && p.page.name == "新页面")
        }),
        "RefactorCompleted must move active route to 新页面 instead of leaving a dead ID 0 page"
    );

    // Explicitly reload the old name 旧页面 (which no longer exists and is not an alias)
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "旧页面".to_string());
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.missing_page_name().as_deref() == Some("旧页面")
        }),
        "reloading a removed page name must enter the missing-page empty state"
    );
    assert!(
        h.state.active_page().is_none(),
        "reloading a nonexistent page must not populate active_page with a bogus ID 0 page"
    );

    // Step and render to verify the empty/not-found UI renders cleanly
    h.app.try_step().expect("step missing page view");
    h.app.render().expect("render missing page view");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn unlinked_mentions_section_hides_when_empty_defaults_collapsed_with_count_and_converts_sequentially()
 {
    let mut h = HeadlessHarness::new(false);
    let (b1_id, b2_id) = {
        let mut storage = SuStorage::open(&h.db_path).expect("open db");
        storage
            .ensure_page("安静页面", true)
            .expect("create quiet page");
        let todo_id = storage.ensure_page("TODO", true).expect("create TODO");
        storage
            .update_page_meta(todo_id, true, &["待办".to_string()])
            .expect("set alias");
        let b1 = storage
            .create_block("2026-12-30", "第一条记录里提到待办事项")
            .expect("create b1");
        let b2 = storage
            .create_block("2026-12-29", "第二条记录里也有待办内容")
            .expect("create b2");
        (b1.id, b2.id)
    };

    let find_text_rect = |h: &HeadlessHarness, label: &str| {
        h.app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, t)| t.resolve(None).as_ref() == label)
            .filter_map(|(ent, _)| h.app.rect_of(ent))
            .next()
    };

    // 1. Page with zero unlinked mentions must never render an empty "未链接提及" section.
    h.open_detail("安静页面");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.unlinked_mentions_page().as_deref() == Some("安静页面")
        }),
        "background unlinked-mention scan must complete for 安静页面"
    );
    h.app.try_step().expect("layout quiet page");
    h.app.render().expect("render quiet page");
    assert!(h.state.unlinked_mentions().is_empty());
    assert!(
        h.app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, t)| t.resolve(None).starts_with("未链接提及"))
            .filter_map(|(ent, _)| h.app.rect_of(ent))
            .next()
            .is_none(),
        "empty unlinked-mentions section must stay completely hidden"
    );

    // 2. Page with alias mentions discovers count in background while staying collapsed by default.
    h.open_detail("TODO");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.unlinked_mentions_page().as_deref() == Some("TODO")
                && h.state.unlinked_mentions().len() == 2
        }),
        "background scan must discover both alias mentions for TODO"
    );
    assert!(
        !h.state.unlinked_mentions_open(),
        "unlinked mentions section must default to collapsed even after background discovery"
    );
    h.app.try_step().expect("layout collapsed mentions header");
    h.app.render().expect("render collapsed mentions header");
    assert!(
        find_text_rect(&h, "转为双链").is_none(),
        "convert buttons must stay hidden while unlinked mentions section is collapsed"
    );

    // Expand the collapsed "未链接提及 · 2" header -> shows both mentions immediately.
    let header_rect = find_text_rect(&h, "未链接提及 · 2").expect("collapsed count header visible");
    super::mouse_click(
        &mut h.app,
        header_rect.x + header_rect.w / 2,
        header_rect.y + header_rect.h / 2,
    );
    assert!(h.state.unlinked_mentions_open());
    h.app.try_step().expect("layout expanded mentions");
    h.app.render().expect("render expanded mentions");

    let find_first_convert_btn = |h: &HeadlessHarness| {
        let mut rects: Vec<Rect> = h
            .app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, t)| t.resolve(None).as_ref() == "转为双链")
            .filter_map(|(ent, _)| h.app.rect_of(ent))
            .collect();
        rects.sort_by_key(|r| r.y);
        rects.into_iter().next()
    };

    // Click the first "转为双链" button -> converts block 1 and refreshes count to 1.
    let first_btn = find_first_convert_btn(&h).expect("first convert button visible");
    super::mouse_click(
        &mut h.app,
        first_btn.x + first_btn.w / 2,
        first_btn.y + first_btn.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.unlinked_mentions().len() == 1
                && h.state
                    .active_page()
                    .is_some_and(|p| p.backlinks.len() == 1)
        }),
        "converting first alias mention must leave exactly 1 unlinked mention and add 1 backlink"
    );
    h.app.try_step().expect("layout remaining mention");
    h.app.render().expect("render remaining mention");

    // Click the remaining "转为双链" button -> converts block 2 and hides the section completely.
    let second_btn = find_first_convert_btn(&h).expect("second convert button visible");
    super::mouse_click(
        &mut h.app,
        second_btn.x + second_btn.w / 2,
        second_btn.y + second_btn.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.unlinked_mentions().is_empty()
                && !h.state.unlinked_mentions_open()
                && h.state
                    .active_page()
                    .is_some_and(|p| p.backlinks.len() == 2)
        }),
        "converting final mention must hide unlinked mentions section and show both backlinks"
    );
    assert!(
        !h.state.toast_visible(),
        "sequential conversions must succeed without stale-mention error toast"
    );

    // 3. Linked references (反向链接) are expanded by default, indent blocks under source page titles,
    //    and collapse via header click.
    h.app.try_step().expect("layout backlinks section");
    h.app.render().expect("render backlinks section");
    assert!(h.state.backlinks_open());
    let bl_header = find_text_rect(&h, "反向链接 · 2").expect("backlinks header visible");
    let source_page_rect =
        find_text_rect(&h, "2026-12-30").expect("backlink source page heading visible");
    let bl_block_rect = h
        .app
        .world
        .query::<crate::widgets::block_editor::PageEditor>()
        .iter()
        .filter_map(|(ent, _)| {
            h.app
                .rect_of(ent)
                .filter(|r| r.y > source_page_rect.y && r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        })
        .min_by_key(|r| r.y)
        .expect("backlink block rendered below source page heading");
    assert!(
        bl_block_rect.x >= source_page_rect.x + Fixed::from_int(14),
        "backlink block ({:?}) must be indented relative to its source page heading ({:?})",
        bl_block_rect.x,
        source_page_rect.x
    );
    super::mouse_click(
        &mut h.app,
        bl_header.x + bl_header.w / 2,
        bl_header.y + bl_header.h / 2,
    );
    assert!(!h.state.backlinks_open());

    let storage = SuStorage::open(&h.db_path).expect("reopen db");
    assert_eq!(
        storage.get_block(b1_id).unwrap().unwrap().content,
        "第一条记录里提到[[TODO|待办]]事项"
    );
    assert_eq!(
        storage.get_block(b2_id).unwrap().unwrap().content,
        "第二条记录里也有[[TODO|待办]]内容"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
