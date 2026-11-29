use super::*;

fn named(id: &str, identifier: &str, title: &str) -> linear::Issue {
    let mut issue = issue(id, false);
    issue.identifier = identifier.into();
    issue.title = title.into();
    issue
}
fn type_query(app: &mut App, query: &str) {
    app.on_key(KeyCode::Char('/'));
    for c in query.chars() {
        app.on_key(KeyCode::Char(c));
    }
}
fn shown_ids(app: &App) -> Vec<String> {
    let list = &app.accounts[app.active].list;
    list.shown_issues().map(|i| i.id.clone()).collect()
}
fn two_issues(app: &mut App) {
    app.accounts[0].list.apply_snapshot(vec![
        named("a", "HL-12", "Fix the Tab bar"),
        named("b", "HL-34", "Search the list"),
    ]);
    app.poll_background();
}

#[test]
fn typing_narrows_the_list_by_identifier_or_title_ignoring_case() {
    let mut app = app();
    two_issues(&mut app);
    type_query(&mut app, "TAB");
    assert_eq!(shown_ids(&app), ["a"]);
    app.on_key(KeyCode::Backspace);
    app.on_key(KeyCode::Backspace);
    app.on_key(KeyCode::Backspace);
    assert_eq!(shown_ids(&app), ["a", "b"]);
    for c in "hl-34".chars() {
        app.on_key(KeyCode::Char(c));
    }
    assert_eq!(shown_ids(&app), ["b"]);
    assert_eq!(app.selected().unwrap().1.id, "b");
}

#[test]
fn letter_keys_type_into_the_query_instead_of_acting() {
    let mut app = app();
    two_issues(&mut app);
    type_query(&mut app, "qtas");
    assert!(!app.quit);
    assert_eq!(app.scope, IssueScope::Assigned);
    assert_eq!(app.active, 0);
    assert!(matches!(app.view, View::Issues));
    assert_eq!(app.search.as_ref().unwrap().query, "qtas");
}

#[test]
fn enter_keeps_the_search_and_esc_clears_it_instead_of_quitting() {
    let mut app = app();
    two_issues(&mut app);
    type_query(&mut app, "search");
    app.on_key(KeyCode::Enter);
    assert!(!app.search.as_ref().unwrap().editing);
    // Normal keys act on the filtered list again.
    app.on_key(KeyCode::Char('G'));
    // Rendering clamps the selection, as it does between key presses in the app.
    assert!(render(&mut app).contains("/search"));
    assert_eq!(app.selected().unwrap().1.id, "b");
    app.on_key(KeyCode::Esc);
    assert!(app.search.is_none() && !app.quit);
    assert_eq!(shown_ids(&app), ["a", "b"]);
    // The selected issue stays selected once the search is cleared.
    assert_eq!(app.selected().unwrap().1.id, "b");
    app.on_key(KeyCode::Esc);
    assert!(app.quit);
}

#[test]
fn esc_while_typing_clears_and_slash_edits_a_kept_search() {
    let mut app = app();
    two_issues(&mut app);
    type_query(&mut app, "tab");
    app.on_key(KeyCode::Esc);
    assert!(app.search.is_none());
    assert_eq!(shown_ids(&app), ["a", "b"]);
    type_query(&mut app, "ta");
    app.on_key(KeyCode::Enter);
    type_query(&mut app, "b");
    assert_eq!(app.search.as_ref().unwrap().query, "tab");
    assert!(app.search.as_ref().unwrap().editing);
    // Enter on an empty query ends the search.
    for _ in 0..3 {
        app.on_key(KeyCode::Backspace);
    }
    app.on_key(KeyCode::Enter);
    assert!(app.search.is_none());
}

#[test]
fn a_selected_issue_that_stops_matching_gives_way_to_the_first_match() {
    let mut app = app();
    app.accounts[0].list.apply_snapshot(vec![
        named("a", "HL-1", "alpha one"),
        named("b", "HL-2", "beta"),
        named("c", "HL-3", "alpha two"),
    ]);
    app.on_key(KeyCode::Char('j'));
    assert_eq!(app.selected().unwrap().1.id, "b");
    type_query(&mut app, "alpha");
    assert_eq!(app.selected().unwrap().1.id, "a");
    app.on_key(KeyCode::Enter);
    app.on_key(KeyCode::Char('j'));
    assert_eq!(app.selected().unwrap().1.id, "c");
    // Polling keeps both the search and the selection.
    let mut changed = named("b", "HL-2", "beta");
    changed.updated_at = "2026-01-02T00:00:00Z".into();
    app.accounts[0].list.apply_snapshot(vec![
        named("a", "HL-1", "alpha one"),
        changed,
        named("c", "HL-3", "alpha two"),
    ]);
    app.poll_background();
    assert_eq!(shown_ids(&app), ["a", "c"]);
    assert_eq!(app.selected().unwrap().1.id, "c");
}

#[test]
fn no_match_shows_a_message_and_selects_nothing() {
    let mut app = app();
    two_issues(&mut app);
    type_query(&mut app, "zzz");
    assert!(app.selected().is_none());
    let text = render(&mut app);
    assert!(text.contains("No issues match."), "{text}");
    assert!(text.contains("work (0/2)"), "{text}");
}

#[test]
fn one_search_applies_to_every_account_tab_and_the_all_accounts_queue() {
    let mut app = app();
    two_issues(&mut app);
    app.accounts[1].list.apply_snapshot(vec![
        named("c", "HL-56", "Search the queue"),
        named("d", "HL-78", "Other"),
    ]);
    app.poll_background();
    type_query(&mut app, "search");
    app.on_key(KeyCode::Enter);
    app.on_key(KeyCode::Char('2'));
    assert_eq!(shown_ids(&app), ["c"]);
    app.on_key(KeyCode::Char('a'));
    app.poll_background();
    let ids: Vec<_> = app
        .queue
        .iter()
        .map(|&(a, i)| app.accounts[a].list.issues[i].id.clone())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&"b".to_string()) && ids.contains(&"c".to_string()));
    assert!(app.selected().is_some());
}

#[test]
fn toggling_the_issue_scope_keeps_the_search() {
    let mut app = app();
    two_issues(&mut app);
    type_query(&mut app, "tab");
    app.on_key(KeyCode::Enter);
    app.on_key(KeyCode::Char('t'));
    app.accounts[0].list.apply_snapshot(vec![
        named("x", "HL-90", "Team Tab work"),
        named("y", "HL-91", "Unrelated"),
    ]);
    assert_eq!(shown_ids(&app), ["x"]);
    app.on_key(KeyCode::Char('t'));
    assert_eq!(shown_ids(&app), ["a"]);
}

#[test]
fn the_search_query_is_shown_safely() {
    let mut app = app();
    two_issues(&mut app);
    type_query(&mut app, "a\u{202e}b");
    let text = render(&mut app);
    assert!(text.contains("/a<U+202E>b"), "{text}");
}

#[test]
fn enter_and_o_act_on_the_selected_issue_of_the_filtered_list() {
    let mut app = app();
    let mut a = named("a", "HL-12", "Fix the Tab bar");
    a.url = "https://linear.app/t/issue/HL-12".into();
    let mut b = named("b", "HL-34", "Search the list");
    b.url = "https://linear.app/t/issue/HL-34".into();
    app.accounts[0].list.apply_snapshot(vec![a, b]);
    app.poll_background();
    // "b" is second in the full list but first in the filtered one.
    type_query(&mut app, "search");
    app.on_key(KeyCode::Enter);
    app.on_key(KeyCode::Enter);
    assert_eq!(
        app.status.as_deref(),
        Some("HL-34 has no linked pull request")
    );
    let mut opened = None;
    app.open_in_linear_with(|url| {
        opened = Some(url);
        Err("not opened in tests".into())
    });
    assert_eq!(opened.as_deref(), Some("https://linear.app/t/issue/HL-34"));
}

#[test]
fn j_k_and_g_move_within_the_filtered_all_accounts_queue() {
    let mut app = app();
    two_issues(&mut app);
    app.accounts[1].list.apply_snapshot(vec![
        named("c", "HL-56", "Search the queue"),
        named("d", "HL-78", "Other"),
    ]);
    app.on_key(KeyCode::Char('a'));
    app.poll_background();
    type_query(&mut app, "search");
    app.on_key(KeyCode::Enter);
    let selected = |app: &mut App| {
        render(app);
        app.selected().unwrap().1.id.clone()
    };
    let first = selected(&mut app);
    app.on_key(KeyCode::Char('j'));
    let second = selected(&mut app);
    assert_ne!(first, second);
    assert!(["b", "c"].contains(&first.as_str()) && ["b", "c"].contains(&second.as_str()));
    // Past the end stays on the last match instead of reaching a hidden issue.
    app.on_key(KeyCode::Char('j'));
    assert_eq!(selected(&mut app), second);
    app.on_key(KeyCode::Char('g'));
    assert_eq!(selected(&mut app), first);
    app.on_key(KeyCode::Char('k'));
    assert_eq!(selected(&mut app), first);
}

#[test]
fn ctrl_c_quits_while_typing() {
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
    let mut app = app();
    type_query(&mut app, "x");
    app.on_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
    assert!(!app.quit);
    assert_eq!(app.search.as_ref().unwrap().query, "xc");
    app.on_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(app.quit);
}

#[test]
fn esc_in_a_picker_closes_the_picker_and_keeps_the_search() {
    let mut app = app();
    two_issues(&mut app);
    type_query(&mut app, "tab");
    app.on_key(KeyCode::Enter);
    picker(&mut app);
    app.on_key(KeyCode::Esc);
    assert!(matches!(app.view, View::Issues));
    assert_eq!(app.search.as_ref().unwrap().query, "tab");
    assert!(!app.quit);
}

#[test]
fn an_empty_search_over_no_issues_shows_the_scope_message() {
    let mut app = app();
    app.on_key(KeyCode::Char('/'));
    let text = render(&mut app);
    assert!(!text.contains("No issues match."), "{text}");
    assert!(text.contains("No open issues assigned to you"), "{text}");
}
