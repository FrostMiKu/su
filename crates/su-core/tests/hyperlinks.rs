use su_core::model::RichSpan;
use su_core::parser::{
    MarkdownDocument, find_unlinked_occurrences, markdown_destination, parse_inline_spans,
};
use su_core::storage::SuStorage;

fn hyperlinks(source: &str) -> Vec<(String, String)> {
    let doc = MarkdownDocument::parse(source);
    doc.lines
        .iter()
        .flat_map(|line| std::iter::once(&line.text).chain(&line.cells))
        .flat_map(|text| text.spans.iter())
        .filter_map(|span| match span {
            RichSpan::Hyperlink { display, url, .. } => Some((display.clone(), url.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn inline_autolink_and_reference_links_keep_labels_destinations_and_source_positions() {
    let source = "[**文档**](https://example.org/a(b)#intro \"标题\") 与 <https://example.org/> 和 [说明][docs]\n\n[docs]: https://example.net/start";
    assert_eq!(
        hyperlinks(source),
        vec![
            ("文档".into(), "https://example.org/a(b)#intro".into()),
            ("https://example.org/".into(), "https://example.org/".into()),
            ("说明".into(), "https://example.net/start".into()),
        ]
    );
    let doc = MarkdownDocument::parse(source);
    assert!(matches!(&doc.lines[0].text.spans[0], RichSpan::Hyperlink {style, ..} if style.bold));
    assert_eq!(&source[doc.lines[0].text.positions[0].clone()], "文");
}

#[test]
fn bare_addresses_stop_at_punctuation_and_preserve_balanced_brackets_and_fragments() {
    for (input, expected) in [
        (
            "参考 https://example.org/a_(b)。",
            "https://example.org/a_(b)",
        ),
        ("(http://example.org/one).", "http://example.org/one"),
        (
            "HTTPS://EXAMPLE.ORG/a?x=1&y=2#part，接着写",
            "HTTPS://EXAMPLE.ORG/a?x=1&y=2#part",
        ),
        ("https://example.org/#目录！", "https://example.org/#目录"),
        ("看 https://[::1]:8042/a。", "https://[::1]:8042/a"),
    ] {
        assert_eq!(
            hyperlinks(input),
            vec![(expected.into(), expected.into())],
            "{input}"
        );
        assert!(parse_inline_spans(input).is_empty());
    }
}

#[test]
fn hyperlinks_and_page_links_stay_distinct_in_the_index_and_preview() {
    let source = "[站点 #项目](https://example.org/#目录) 与 https://example.org/#链接 和 [[https://example.net/|网址页面]] #标签";
    let mut storage = SuStorage::open_in_memory().unwrap();
    storage.create_block("笔记", source).unwrap();
    let pages: Vec<_> = storage
        .list_all_pages()
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(pages.len(), 3, "{pages:?}");
    assert!(pages.contains(&"https://example.net/".into()));
    assert!(pages.contains(&"标签".into()));
    assert_eq!(hyperlinks(source).len(), 2);
    assert!(find_unlinked_occurrences(source, "example").is_empty());
}

#[test]
fn code_images_and_empty_destinations_have_no_open_action() {
    for text in [
        "`myapp://notes/42`",
        "```\nhttps://example.org/\n```",
        "![封面](file:///tmp/example.png)",
        "[待填]()",
        "https://",
        "不是链接 ://",
        "普通说明:文字",
        "1abc://bad",
    ] {
        assert!(hyperlinks(text).is_empty(), "{text}");
    }
}

#[test]
fn markdown_targets_round_trip_without_scheme_validation_or_normalization() {
    for target in [
        "My.Notes+test-v2://Open/笔记?key=a%2Fb&x=3#目录",
        "app:private-id",
        "mailto:team@example.org?subject=你好",
        "tel:+123456",
        "file:///tmp/a%20b",
        "ftp://user@example.org:21/a",
        "HTTPS://Example.ORG",
        "https://",
        "./本地文档/阅读 清单 (1).md",
        r"C:\Notes\Draft (2027).md",
        "custom://x/a>b<c|d&e=1&amp;v=2",
        "myapp:note)after",
        "#section",
        "任意目标",
    ] {
        let destination = markdown_destination(target).unwrap();
        let source = format!("[打开]({destination} \"标题\")");
        assert_eq!(
            hyperlinks(&source),
            vec![("打开".into(), target.into())],
            "{source}"
        );
        assert!(parse_inline_spans(&source).is_empty());
    }
    for empty in ["", " ", "\t", "one\ntwo", "\0"] {
        assert_eq!(markdown_destination(empty), None, "{empty:?}");
    }
}

#[test]
fn custom_protocols_work_in_prose_autolinks_and_references() {
    let source = "用 Notes+X://open/42#标题。发给 <team@example.org>，或 <app:123> 和 [附件][doc]\n\n[doc]: <./资料/报告 1.pdf>";
    let bare = "Notes+X://open/42#标题";
    assert_eq!(
        hyperlinks(source),
        vec![
            (bare.into(), bare.into()),
            ("team@example.org".into(), "mailto:team@example.org".into()),
            ("app:123".into(), "app:123".into()),
            ("附件".into(), "./资料/报告 1.pdf".into()),
        ]
    );
    assert!(parse_inline_spans(source).is_empty());
    assert!(find_unlinked_occurrences(source, "标题").is_empty());
}
